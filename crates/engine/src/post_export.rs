//! KDN-15 (c), D-18: a user-defined command that runs after a successful export.
//!
//! The rules (execution plan 1.6, 8B, D-18; R5.12):
//! * no shell: an absolute program path plus a list of separate arguments; `{output}` and `{name}`
//!   in an argument are replaced by the finished file and the sequence name, each staying one argument;
//! * only the GUI's own gesture path may set it (`export.postCommand.set` is `human_only`);
//!   it lives in `<data dir>/post-export.json`, never in a project file, so a project cannot bring a command;
//! * off by default; runs only after a successful export, with an empty environment but `PATH`,
//!   a 60 second limit, the exit code and the first 8 KiB of output in the log; a failure never
//!   changes the export's result, it is reported in a toast.
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use web_time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad};
use crate::{EngineError, Event, Result, Session};

const FILE: &str = "post-export.json";
/// The longest the command may run.
pub const TIMEOUT: Duration = Duration::from_secs(60);
/// How much of the output is kept.
pub const OUTPUT_LIMIT: usize = 8 * 1024;
const MAX_ARGS: usize = 32;
const MAX_ARG_LEN: usize = 4096;

/// The stored command.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PostCommand {
    pub enabled: bool,
    /// Absolute path of the program (never looked up in `PATH`).
    pub program: String,
    pub args: Vec<String>,
}

/// What a run came to.
#[derive(Clone, Debug, PartialEq)]
pub struct RunOutcome {
    pub exit: Option<i32>,
    pub timed_out: bool,
    pub error: Option<String>,
    /// The first [`OUTPUT_LIMIT`] bytes of stdout and stderr.
    pub output: String,
}

impl RunOutcome {
    pub fn ok(&self) -> bool {
        self.exit == Some(0) && !self.timed_out && self.error.is_none()
    }
}

fn path_of(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// The command stored in `dir` (nothing when the file is missing or unreadable).
pub fn load(dir: &Path) -> PostCommand {
    std::fs::read(path_of(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save(dir: &Path, c: &PostCommand) -> std::result::Result<(), String> {
    let _ = std::fs::create_dir_all(dir);
    let bytes = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
    cfa4_format::atomic_write(&path_of(dir), &bytes).map_err(|e| e.to_string())
}

/// Check a command before it is stored.
pub fn validate(c: &PostCommand) -> std::result::Result<(), String> {
    if c.args.len() > MAX_ARGS {
        return Err(format!("at most {MAX_ARGS} arguments"));
    }
    if c.args.iter().any(|a| a.len() > MAX_ARG_LEN || a.contains('\0')) {
        return Err("an argument is too long or contains a NUL".into());
    }
    if c.program.is_empty() {
        return if c.enabled { Err("`program` is needed to enable the command".into()) } else { Ok(()) };
    }
    let p = Path::new(&c.program);
    if !p.is_absolute() || c.program.contains('\0') {
        return Err("`program` must be an absolute path (no shell, no PATH lookup)".into());
    }
    Ok(())
}

/// An argument with `{output}` and `{name}` replaced; the result is still one argument.
pub fn substitute(arg: &str, output: &str, name: &str) -> String {
    arg.replace("{output}", output).replace("{name}", name)
}

/// Run `c` for the finished file `output` of the sequence `name`. Blocks up to `timeout`.
pub fn run(c: &PostCommand, output: &str, name: &str, timeout: Duration) -> RunOutcome {
    let fail = |e: String| RunOutcome { exit: None, timed_out: false, error: Some(e), output: String::new() };
    if validate(c).is_err() || c.program.is_empty() {
        return fail("no valid command is set".into());
    }
    let mut cmd = Command::new(&c.program);
    cmd.args(c.args.iter().map(|a| substitute(a, output, name)));
    cmd.env_clear();
    if let Some(path) = std::env::var_os("PATH") {
        cmd.env("PATH", path);
    }
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return fail(format!("cannot start {}: {e}", c.program)),
    };
    let readers: Vec<_> = [child.stdout.take().map(|r| Box::new(r) as Box<dyn Read + Send>), child.stderr.take().map(|r| Box::new(r) as Box<dyn Read + Send>)]
        .into_iter()
        .flatten()
        .map(|mut r| {
            std::thread::spawn(move || {
                let mut kept = Vec::new();
                let mut buf = [0u8; 4096];
                // read everything (so the child never blocks on a full pipe) but keep the start
                while let Ok(n) = r.read(&mut buf) {
                    if n == 0 {
                        break;
                    }
                    let room = OUTPUT_LIMIT.saturating_sub(kept.len());
                    kept.extend_from_slice(&buf[..n.min(room)]);
                }
                kept
            })
        })
        .collect();
    let started = Instant::now();
    let (exit, timed_out) = loop {
        match child.try_wait() {
            Ok(Some(status)) => break (status.code(), false),
            Ok(None) if started.elapsed() >= timeout => {
                let _ = child.kill();
                let _ = child.wait();
                break (None, true);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return fail(format!("waiting for {}: {e}", c.program)),
        }
    };
    let mut output_bytes = Vec::new();
    for r in readers {
        output_bytes.extend(r.join().unwrap_or_default());
    }
    output_bytes.truncate(OUTPUT_LIMIT);
    RunOutcome { exit, timed_out, error: None, output: String::from_utf8_lossy(&output_bytes).into_owned() }
}

/// Finished runs of background threads, `(file name, outcome)`, waiting to be shown.
fn finished() -> &'static Mutex<Vec<(String, RunOutcome)>> {
    static F: OnceLock<Mutex<Vec<(String, RunOutcome)>>> = OnceLock::new();
    F.get_or_init(Default::default)
}

/// Toast the runs that finished since the last call.
pub fn report(s: &mut Session) {
    let done: Vec<_> = std::mem::take(&mut *finished().lock().unwrap_or_else(|e| e.into_inner()));
    for (file, o) in done {
        let message = if o.ok() {
            format!("Post-export command finished for {file}")
        } else if o.timed_out {
            format!("Post-export command for {file} was stopped after {} s", TIMEOUT.as_secs())
        } else {
            format!("Post-export command for {file} failed ({})", o.error.clone().or(o.exit.map(|c| format!("exit code {c}"))).unwrap_or_default())
        };
        s.events.push(Event::Toast { message, error: !o.ok() });
    }
}

/// The stored command when it is on and valid (read when an export starts, so a later change
/// does not touch a running export).
pub fn command_for(s: &Session) -> Option<PostCommand> {
    let c = load(s.export_presets.dir()?);
    (c.enabled && !c.program.is_empty() && validate(&c).is_ok()).then_some(c)
}

/// Run `c` for the finished `output` of the sequence `name` (on the export's own thread), log the
/// result and queue it for [`report`]. Nothing here can fail the export.
pub fn run_logged(c: &PostCommand, output: &str, name: &str) {
    let file = Path::new(output).file_name().map_or_else(|| output.to_owned(), |n| n.to_string_lossy().into_owned());
    let o = std::panic::catch_unwind(|| run(c, output, name, TIMEOUT)).unwrap_or_else(|_| RunOutcome {
        exit: None,
        timed_out: false,
        error: Some("the command runner failed".into()),
        output: String::new(),
    });
    log::info!("post-export command for {file}: exit {:?}, timed out {}, error {:?}, output: {}", o.exit, o.timed_out, o.error, o.output);
    finished().lock().unwrap_or_else(|e| e.into_inner()).push((file, o));
}

fn get(s: &mut Session, _: &Value) -> Result<Value> {
    let c = s.export_presets.dir().map(load).unwrap_or_default();
    Ok(json!({"enabled": c.enabled, "program": c.program, "args": c.args, "timeoutSeconds": TIMEOUT.as_secs(), "outputLimitBytes": OUTPUT_LIMIT}))
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "export.postCommand.set";
    let c: PostCommand = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, format!("expected {{enabled, program, args}}: {e}")))?;
    validate(&c).map_err(|e| bad(cmd, e))?;
    let dir = s.export_presets.dir().map(Path::to_path_buf).ok_or_else(|| bad(cmd, "there is no data folder to keep it in"))?;
    save(&dir, &c).map_err(|e| EngineError::Other(format!("saving the post-export command: {e}")))?;
    get(s, &Value::Null)
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        spec("export.postCommand.get", "Post-Export Command", "{}", get, false),
        spec("export.postCommand.set", "Set Post-Export Command", r#"{"enabled":bool,"program":str,"args":[str]}"#, set, false),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cmd(program: &str, args: &[&str]) -> PostCommand {
        PostCommand { enabled: true, program: program.into(), args: args.iter().map(|a| (*a).to_string()).collect() }
    }

    #[test]
    fn a_command_needs_an_absolute_program_and_bounded_arguments() {
        assert!(validate(&cmd("/bin/true", &[])).is_ok());
        assert!(validate(&cmd("true", &[])).is_err(), "no PATH lookup");
        assert!(validate(&cmd("", &[])).is_err(), "enabled without a program");
        assert!(validate(&PostCommand::default()).is_ok(), "off by default");
        assert!(validate(&cmd("/bin/true", &vec!["x"; MAX_ARGS + 1])).is_err());
        assert!(validate(&cmd("/bin/true", &["a\0b"])).is_err());
    }

    #[test]
    fn substitution_never_splits_an_argument() {
        assert_eq!(substitute("--in={output}", "/a b/c;d.mp4", "x"), "--in=/a b/c;d.mp4");
        assert_eq!(substitute("{name}", "o", "My Seq $(id)"), "My Seq $(id)");
    }

    #[test]
    fn it_runs_without_a_shell_and_keeps_the_output() {
        let o = run(&cmd("/bin/echo", &["{output}", "{name}"]), "/tmp/a b;c.mp4", "Seq", Duration::from_secs(10));
        assert!(o.ok(), "{o:?}");
        assert_eq!(o.output.trim(), "/tmp/a b;c.mp4 Seq", "the metacharacters stay plain text");
    }

    #[test]
    fn the_environment_is_cleared_and_the_output_is_cut() {
        let o = run(&cmd("/usr/bin/env", &[]), "o", "n", Duration::from_secs(10));
        assert!(o.ok(), "{o:?}");
        assert!(o.output.lines().all(|l| l.starts_with("PATH=")), "only PATH is passed on: {}", o.output);
        let o = run(&cmd("/usr/bin/head", &["-c", "100000", "/dev/zero"]), "o", "n", Duration::from_secs(10));
        assert_eq!(o.output.len(), OUTPUT_LIMIT);
    }

    #[test]
    fn failures_time_outs_and_missing_programs_are_reported_not_fatal() {
        assert_eq!(run(&cmd("/bin/false", &[]), "o", "n", Duration::from_secs(10)).exit, Some(1));
        let t = run(&cmd("/bin/sleep", &["5"]), "o", "n", Duration::from_millis(200));
        assert!(t.timed_out && !t.ok(), "{t:?}");
        let m = run(&cmd("/no/such/program", &[]), "o", "n", Duration::from_secs(1));
        assert!(m.error.is_some() && !m.ok());
        assert!(!run(&PostCommand::default(), "o", "n", Duration::from_secs(1)).ok());
    }
}
