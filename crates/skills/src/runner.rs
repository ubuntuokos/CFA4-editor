//! The supervised child process for the Python `skillqa` entry point (plan, sections 2.1 and 3).
//!
//! No shell: the program and its arguments are an array. The environment is scrubbed to a short
//! allow-list. stdout and stderr are bounded, the run has a deadline, and the child gets its own
//! process group so a terminal signal to CFA4 does not reach it. A crash, a timeout, bad UTF-8 or
//! bad JSON is a [`SkillError`], never a panic.
//! Known limit: on timeout only the child is killed, not its descendants (killing a group needs
//! `unsafe`, which is forbidden here; the sandbox profile of P7 covers it).

use std::io::Read;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use crate::model::Envelope;
use crate::{Result, SkillError};

/// Environment variables the child may see.
const ENV_ALLOW: &[&str] = &["PATH", "HOME", "LANG", "LC_ALL", "XDG_DATA_HOME", "XDG_CONFIG_HOME", "XDG_CACHE_HOME", "TMPDIR", "CFA4_SKILLSPECTOR_HOME"];

#[derive(Debug, Clone)]
pub struct Runner {
    program: PathBuf,
    /// Arguments in front of the verb, e.g. `-m cfa4_devtools.skillqa`.
    prefix: Vec<String>,
    timeout: Duration,
    max_output: usize,
}

impl Runner {
    pub fn new(program: impl Into<PathBuf>, prefix: Vec<String>) -> Runner {
        Runner { program: program.into(), prefix, timeout: Duration::from_secs(120), max_output: 4 * 1024 * 1024 }
    }

    /// The default entry point: `python3 -m cfa4_devtools.skillqa`.
    pub fn default_entry() -> Runner {
        Runner::new("python3", vec!["-m".into(), "cfa4_devtools.skillqa".into()])
    }

    pub fn with_timeout(mut self, t: Duration) -> Runner {
        self.timeout = t;
        self
    }

    pub fn with_max_output(mut self, n: usize) -> Runner {
        self.max_output = n;
        self
    }

    /// Run one verb (`import`, `scan`, …) with its arguments and `--json`.
    pub fn run(&self, verb: &str, args: &[String]) -> Result<Envelope> {
        let mut cmd = Command::new(&self.program);
        cmd.args(&self.prefix).arg(verb).args(args).arg("--json");
        cmd.env_clear();
        for k in ENV_ALLOW {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).process_group(0);
        let mut child = cmd.spawn().map_err(|e| SkillError::Unavailable(format!("{}: {e}", self.program.display())))?;

        let overflow = Arc::new(AtomicBool::new(false));
        let cap = self.max_output;
        let drain = |mut s: Box<dyn Read + Send>, flag: Arc<AtomicBool>| -> Receiver<Vec<u8>> {
            let (tx, rx) = mpsc::channel();
            thread::spawn(move || {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 8192];
                loop {
                    match s.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let room = cap.saturating_sub(buf.len());
                            buf.extend_from_slice(&chunk[..n.min(room)]);
                            if n > room {
                                flag.store(true, Ordering::Relaxed);
                                break;
                            }
                        }
                    }
                }
                let _ = tx.send(buf);
            });
            rx
        };
        let out_h = child.stdout.take().map(|s| drain(Box::new(s), overflow.clone()));
        let err_h = child.stderr.take().map(|s| drain(Box::new(s), Arc::new(AtomicBool::new(false))));

        let deadline = Instant::now() + self.timeout;
        let mut timed_out = false;
        let status = loop {
            match child.try_wait() {
                Ok(Some(st)) => break Some(st),
                Ok(None) => {}
                Err(e) => return Err(SkillError::Crashed(format!("wait: {e}"))),
            }
            if overflow.load(Ordering::Relaxed) || Instant::now() >= deadline {
                timed_out = !overflow.load(Ordering::Relaxed);
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
            thread::sleep(Duration::from_millis(5));
        };
        if timed_out {
            return Err(SkillError::Timeout);
        }
        if overflow.load(Ordering::Relaxed) {
            return Err(SkillError::OutputInvalid("output is too large".into()));
        }
        // A descendant may still hold a pipe open after the child exited; never wait for it for long.
        let grace = Duration::from_secs(1);
        let stdout = out_h.and_then(|rx| rx.recv_timeout(grace).ok()).unwrap_or_default();
        let stderr = err_h.and_then(|rx| rx.recv_timeout(grace).ok()).unwrap_or_default();
        let ok = status.is_some_and(|s| s.success());
        if !ok {
            let tail = String::from_utf8_lossy(&stderr[stderr.len().saturating_sub(512)..]).replace(|c: char| c.is_control(), " ");
            return Err(SkillError::Crashed(format!("exit {:?}: {}", status.and_then(|s| s.code()), tail.trim())));
        }
        Envelope::parse(&stdout)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `sh -c <script> fake <verb> … --json`: the script sees the verb as `$1`.
    fn sh(script: &str) -> Runner {
        Runner::new("sh", vec!["-c".into(), script.into(), "fake".into()])
    }

    const OK: &str = r#"{"schema":"cfa4.skillqa.result/1","ok":true,"data":{"verb":"V"}}"#;

    #[test]
    fn runs_a_verb() {
        let s = format!("printf '%s' '{OK}'");
        let e = sh(&s).run("list", &[]).expect("envelope");
        assert!(e.ok);
    }

    #[test]
    fn verb_and_args_are_passed_without_a_shell() {
        let e = sh(r#"printf '{"schema":"cfa4.skillqa.result/1","ok":true,"data":{"args":"%s|%s"}}' "$1" "$2""#)
            .run("scan", &["a; rm -rf /".into()])
            .expect("envelope");
        assert_eq!(e.data["args"], "scan|a; rm -rf /");
    }

    #[test]
    fn environment_is_scrubbed() {
        let e = sh(r#"printf '{"schema":"cfa4.skillqa.result/1","ok":true,"data":{"k":"%s"}}' "${ANTHROPIC_API_KEY:-none}""#).run("x", &[]).expect("envelope");
        assert_eq!(e.data["k"], "none");
    }

    #[test]
    fn failures_are_errors_not_panics() {
        assert_eq!(sh("exit 3").run("x", &[]).unwrap_err().code(), "SKILLQA_CRASHED");
        assert_eq!(sh("echo oops >&2; exit 1").run("x", &[]).unwrap_err().code(), "SKILLQA_CRASHED");
        assert_eq!(sh("echo not json").run("x", &[]).unwrap_err().code(), "SKILLQA_OUTPUT_INVALID");
        assert_eq!(sh("printf '\\377\\376'").run("x", &[]).unwrap_err().code(), "SKILLQA_OUTPUT_INVALID");
        assert_eq!(Runner::new("/nonexistent/cfa4-skillqa", vec![]).run("x", &[]).unwrap_err().code(), "SKILLQA_UNAVAILABLE");
    }

    #[test]
    fn timeout_kills_the_child() {
        let t = Instant::now();
        let r = sh("sleep 30").with_timeout(Duration::from_millis(200)).run("x", &[]);
        assert_eq!(r.unwrap_err().code(), "SKILLQA_TIMEOUT");
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn oversized_output_is_refused() {
        let r = sh("yes | head -c 5000000").with_max_output(1024).run("x", &[]);
        assert_eq!(r.unwrap_err().code(), "SKILLQA_OUTPUT_INVALID");
    }
}
