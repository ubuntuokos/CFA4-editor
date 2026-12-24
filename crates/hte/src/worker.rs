//! The supervised external worker (HTE-001 P2, plan §4.3 and the P0 closing report, decision A).
//!
//! The CTranslate2 runtime is C++ and runs in its own process, behind this Rust interface. The
//! protocol is one JSON object per line over the worker's stdin and stdout, strictly one request
//! and one response at a time:
//!
//! ```text
//! -> {"v":1,"id":7,"op":"translate","engine":"opus-mt-hu-en","source":"hu","target":"en","text":"Szia"}
//! <- {"v":1,"id":7,"ok":true,"text":"Hello"}
//! <- {"v":1,"id":7,"ok":false,"code":"model_missing","message":"the model is not installed"}
//! -> {"v":1,"id":8,"op":"ping"}        <- {"v":1,"id":8,"ok":true}
//! ```
//!
//! A worker that dies, hangs, answers garbage or answers too much is an error, never a CFA4
//! crash (AGENTS R2.5, AC-25): it is killed, the request fails with the source text intact, and
//! the next request starts a fresh process, up to a bounded number of consecutive failures.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::{LangPair, TranslateError, TranslateRequest, TranslationEngine};

/// The protocol version both sides must speak.
pub const PROTOCOL_VERSION: u32 = 1;
/// The longest line read from the worker (a translation can be longer than its source).
pub const MAX_LINE_BYTES: usize = 256 * 1024;

/// One request line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkerRequest<'a> {
    /// The protocol version.
    pub v: u32,
    /// The request id, echoed by the response.
    pub id: u64,
    /// `translate` or `ping`.
    pub op: &'a str,
    /// The engine (model) id, for `translate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub engine: Option<&'a str>,
    /// The source language, for `translate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source: Option<&'a str>,
    /// The target language, for `translate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<&'a str>,
    /// The text, for `translate`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text: Option<&'a str>,
}

/// One response line.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct WorkerResponse {
    /// The protocol version.
    pub v: u32,
    /// The id of the request it answers.
    pub id: u64,
    /// Whether the request succeeded.
    pub ok: bool,
    /// The translation, when `ok`.
    #[serde(default)]
    pub text: Option<String>,
    /// A short machine code, when not `ok`.
    #[serde(default)]
    pub code: Option<String>,
    /// A short user-facing reason, when not `ok`.
    #[serde(default)]
    pub message: Option<String>,
}

/// How to start and supervise one worker engine.
#[derive(Debug, Clone)]
pub struct WorkerSpec {
    /// The engine id this worker serves (`[A-Za-z0-9._-]`).
    pub engine: String,
    /// The worker program.
    pub program: PathBuf,
    /// Its arguments (no shell is involved).
    pub args: Vec<String>,
    /// The language pairs the model supports.
    pub pairs: Vec<LangPair>,
    /// How long one request may take before the worker is killed.
    pub timeout: Duration,
    /// How many consecutive failures disable the engine until [`WorkerEngine::reset`].
    pub max_failures: u32,
}

enum Line {
    Text(String),
    Eof,
    TooLong,
    Io,
}

struct Conn {
    child: Child,
    stdin: ChildStdin,
    lines: Receiver<Line>,
}

impl Conn {
    fn kill(mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

#[derive(Default)]
struct State {
    conn: Option<Conn>,
    failures: u32,
    next_id: u64,
}

/// A [`TranslationEngine`] backed by a supervised worker process.
pub struct WorkerEngine {
    spec: WorkerSpec,
    state: Mutex<State>,
}

fn fail(engine: &str, message: &str) -> TranslateError {
    TranslateError::Engine { engine: engine.to_owned(), message: message.to_owned() }
}

/// Reads bounded lines from the worker and forwards them; a panic here ends the reader, which the
/// requester sees as the worker having gone away.
fn read_lines(stdout: impl std::io::Read, tx: mpsc::Sender<Line>) {
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut reader = BufReader::new(stdout);
        loop {
            let mut buf = Vec::new();
            let mut total = 0usize;
            let msg = loop {
                let chunk = match reader.fill_buf() {
                    Ok(c) => c,
                    Err(_) => break Line::Io,
                };
                if chunk.is_empty() {
                    break Line::Eof;
                }
                let (used, done) = match chunk.iter().position(|&b| b == b'\n') {
                    Some(i) => (i + 1, true),
                    None => (chunk.len(), false),
                };
                total = total.saturating_add(used);
                if total > MAX_LINE_BYTES {
                    break Line::TooLong;
                }
                buf.extend_from_slice(&chunk[..used]);
                reader.consume(used);
                if done {
                    break match String::from_utf8(buf) {
                        Ok(s) => Line::Text(s),
                        Err(_) => Line::Io,
                    };
                }
            };
            let stop = !matches!(msg, Line::Text(_));
            if tx.send(msg).is_err() || stop {
                return;
            }
        }
    }));
}

impl WorkerEngine {
    /// A worker engine; nothing is started until the first request.
    pub fn new(spec: WorkerSpec) -> Self {
        Self { spec, state: Mutex::new(State::default()) }
    }

    /// Clears the failure count so a disabled engine may start its worker again.
    pub fn reset(&self) {
        self.state.lock().unwrap_or_else(PoisonError::into_inner).failures = 0;
    }

    fn spawn(&self) -> Result<Conn, TranslateError> {
        let mut child = Command::new(&self.spec.program)
            .args(&self.spec.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| fail(&self.spec.engine, "the worker could not be started"))?;
        let (Some(stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            let _ = child.kill();
            let _ = child.wait();
            return Err(fail(&self.spec.engine, "the worker has no pipes"));
        };
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || read_lines(stdout, tx));
        Ok(Conn { child, stdin, lines })
    }

    /// Sends one request on the (possibly new) connection and reads its response.
    fn exchange(&self, state: &mut State, build: impl FnOnce(u64) -> String) -> Result<WorkerResponse, TranslateError> {
        let engine = &self.spec.engine;
        if state.conn.is_none() {
            state.conn = Some(self.spawn()?);
        }
        let Some(conn) = state.conn.as_mut() else {
            return Err(fail(engine, "the worker is not running"));
        };
        state.next_id = state.next_id.wrapping_add(1);
        let id = state.next_id;
        let mut line = build(id);
        line.push('\n');
        if conn.stdin.write_all(line.as_bytes()).and_then(|()| conn.stdin.flush()).is_err() {
            return Err(fail(engine, "the worker stopped answering"));
        }
        match conn.lines.recv_timeout(self.spec.timeout) {
            Ok(Line::Text(text)) => {
                let resp: WorkerResponse = serde_json::from_str(text.trim_end()).map_err(|_| fail(engine, "the worker sent an unreadable answer"))?;
                if resp.v != PROTOCOL_VERSION {
                    return Err(fail(engine, "the worker speaks another protocol version"));
                }
                if resp.id != id {
                    return Err(fail(engine, "the worker answered another request"));
                }
                Ok(resp)
            }
            Ok(Line::TooLong) => Err(fail(engine, "the worker's answer is too long")),
            Ok(Line::Eof | Line::Io) | Err(RecvTimeoutError::Disconnected) => Err(fail(engine, "the worker stopped answering")),
            Err(RecvTimeoutError::Timeout) => Err(fail(engine, "the worker timed out")),
        }
    }

    /// Runs one exchange with the failure bookkeeping: a broken worker is killed and counted.
    fn call(&self, build: impl FnOnce(u64) -> String) -> Result<WorkerResponse, TranslateError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.failures >= self.spec.max_failures {
            return Err(fail(&self.spec.engine, "the worker is disabled after repeated failures"));
        }
        match self.exchange(&mut state, build) {
            Ok(resp) => {
                state.failures = 0;
                Ok(resp)
            }
            Err(e) => {
                state.failures = state.failures.saturating_add(1);
                if let Some(conn) = state.conn.take() {
                    conn.kill();
                }
                Err(e)
            }
        }
    }

    /// Checks that a worker starts and answers.
    pub fn ping(&self) -> Result<(), TranslateError> {
        let engine = &self.spec.engine;
        let resp = self.call(|id| {
            serde_json::to_string(&WorkerRequest { v: PROTOCOL_VERSION, id, op: "ping", engine: None, source: None, target: None, text: None })
                .unwrap_or_default()
        })?;
        if resp.ok { Ok(()) } else { Err(fail(engine, "the worker is not ready")) }
    }
}

impl TranslationEngine for WorkerEngine {
    fn id(&self) -> &str {
        &self.spec.engine
    }

    fn pairs(&self) -> Vec<LangPair> {
        self.spec.pairs.clone()
    }

    fn translate(&self, req: &TranslateRequest) -> Result<String, TranslateError> {
        let engine = &self.spec.engine;
        let resp = self.call(|id| {
            let r = WorkerRequest {
                v: PROTOCOL_VERSION,
                id,
                op: "translate",
                engine: Some(engine),
                source: Some(req.source.as_str()),
                target: Some(req.target.as_str()),
                text: Some(&req.text),
            };
            serde_json::to_string(&r).unwrap_or_default()
        })?;
        if resp.ok {
            match resp.text {
                Some(t) if !t.trim().is_empty() => Ok(t),
                _ => Err(fail(engine, "the worker returned no text")),
            }
        } else {
            // a reported failure (missing model, bad pair) leaves the worker running; the message is
            // cut so a misbehaving worker cannot flood the UI
            let msg: String = resp.message.unwrap_or_else(|| "the worker reported a failure".to_owned()).chars().take(200).collect();
            Err(fail(engine, &msg))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::LangCode;
    use std::sync::atomic::{AtomicU32, Ordering};

    const SCRIPT: &str = r#"
mode="$1"
while IFS= read -r line; do
  id=$(printf '%s' "$line" | sed -n 's/.*"id":\([0-9]*\).*/\1/p')
  case "$mode" in
    ok) printf '{"v":1,"id":%s,"ok":true,"text":"Hello"}\n' "$id" ;;
    ping) printf '{"v":1,"id":%s,"ok":true}\n' "$id" ;;
    reported) printf '{"v":1,"id":%s,"ok":false,"code":"model_missing","message":"the model is not installed"}\n' "$id" ;;
    die) exit 3 ;;
    hang) sleep 30 ;;
    garbage) printf 'not json\n' ;;
    wrongid) printf '{"v":1,"id":999,"ok":true,"text":"Hello"}\n' ;;
    version) printf '{"v":2,"id":%s,"ok":true,"text":"Hello"}\n' "$id" ;;
    empty) printf '{"v":1,"id":%s,"ok":true,"text":"  "}\n' "$id" ;;
    huge) head -c 300000 /dev/zero | tr '\0' 'a'; printf '\n' ;;
  esac
done
"#;

    fn script_path() -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let dir = std::env::temp_dir().join(format!("cfa4-hte-worker-test-{}-{}", std::process::id(), N.fetch_add(1, Ordering::SeqCst)));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let p = dir.join("worker.sh");
        std::fs::write(&p, SCRIPT).expect("script");
        p
    }

    fn engine(mode: &str, timeout_ms: u64, max_failures: u32) -> WorkerEngine {
        WorkerEngine::new(WorkerSpec {
            engine: "opus-mt-hu-en".to_owned(),
            program: PathBuf::from("sh"),
            args: vec![script_path().display().to_string(), mode.to_owned()],
            pairs: vec![LangPair { source: LangCode::parse("hu").expect("hu"), target: LangCode::parse("en").expect("en") }],
            timeout: Duration::from_millis(timeout_ms),
            max_failures,
        })
    }

    fn request(text: &str) -> TranslateRequest {
        TranslateRequest { source: LangCode::parse("hu").expect("hu"), target: LangCode::parse("en").expect("en"), text: text.to_owned(), engine: None }
    }

    fn message(e: &TranslateError) -> &str {
        match e {
            TranslateError::Engine { message, .. } => message,
            _ => "",
        }
    }

    #[test]
    fn a_working_worker_translates_and_is_reused() {
        let e = engine("ok", 5000, 3);
        assert_eq!(e.translate(&request("Szia")).expect("first"), "Hello");
        assert_eq!(e.translate(&request("Viszlát")).expect("second"), "Hello");
    }

    #[test]
    fn ping_works_with_a_ready_worker() {
        engine("ping", 5000, 3).ping().expect("ping");
    }

    #[test]
    fn the_request_line_carries_the_text_and_languages() {
        let r = WorkerRequest {
            v: 1,
            id: 7,
            op: "translate",
            engine: Some("opus-mt-hu-en"),
            source: Some("hu"),
            target: Some("en"),
            text: Some("a \"quoted\"\nline"),
        };
        let line = serde_json::to_string(&r).expect("json");
        assert!(!line.contains('\n'), "one request is one line");
        let back: serde_json::Value = serde_json::from_str(&line).expect("parses");
        assert_eq!(back["text"], "a \"quoted\"\nline");
        assert_eq!(back["op"], "translate");
        let ping = serde_json::to_string(&WorkerRequest { v: 1, id: 8, op: "ping", engine: None, source: None, target: None, text: None }).expect("json");
        assert_eq!(ping, r#"{"v":1,"id":8,"op":"ping"}"#);
    }

    #[test]
    fn a_reported_failure_keeps_the_worker_and_shows_its_reason() {
        let e = engine("reported", 5000, 3);
        let err = e.translate(&request("Szia")).expect_err("reported");
        assert_eq!(message(&err), "the model is not installed");
        assert_eq!(e.state.lock().expect("lock").failures, 0, "a reported failure is not a process failure");
        assert!(e.state.lock().expect("lock").conn.is_some());
    }

    #[test]
    fn a_dying_worker_is_an_error_not_a_crash() {
        let e = engine("die", 5000, 3);
        let err = e.translate(&request("Szia")).expect_err("died");
        assert_eq!(message(&err), "the worker stopped answering");
    }

    #[test]
    fn a_hanging_worker_times_out_and_is_killed() {
        let e = engine("hang", 300, 3);
        let err = e.translate(&request("Szia")).expect_err("timeout");
        assert_eq!(message(&err), "the worker timed out");
        assert!(e.state.lock().expect("lock").conn.is_none(), "the hung worker is gone");
    }

    #[test]
    fn garbage_wrong_id_wrong_version_and_empty_answers_are_errors() {
        for (mode, want) in [
            ("garbage", "the worker sent an unreadable answer"),
            ("wrongid", "the worker answered another request"),
            ("version", "the worker speaks another protocol version"),
            ("empty", "the worker returned no text"),
        ] {
            let err = engine(mode, 5000, 3).translate(&request("Szia")).expect_err(mode);
            assert_eq!(message(&err), want, "{mode}");
        }
    }

    #[test]
    fn an_oversized_answer_is_refused() {
        let err = engine("huge", 5000, 3).translate(&request("Szia")).expect_err("huge");
        assert_eq!(message(&err), "the worker's answer is too long");
    }

    #[test]
    fn repeated_failures_disable_the_engine_until_reset() {
        let e = engine("die", 5000, 2);
        for _ in 0..2 {
            let _ = e.translate(&request("Szia"));
        }
        let err = e.translate(&request("Szia")).expect_err("disabled");
        assert_eq!(message(&err), "the worker is disabled after repeated failures");
        e.reset();
        let err = e.translate(&request("Szia")).expect_err("tries again");
        assert_eq!(message(&err), "the worker stopped answering");
    }

    #[test]
    fn a_missing_program_is_an_error() {
        let e = WorkerEngine::new(WorkerSpec {
            engine: "x".to_owned(),
            program: PathBuf::from("/nonexistent/cfa4-hte-worker"),
            args: Vec::new(),
            pairs: Vec::new(),
            timeout: Duration::from_millis(500),
            max_failures: 3,
        });
        let err = e.translate(&request("Szia")).expect_err("no program");
        assert_eq!(message(&err), "the worker could not be started");
    }

    #[test]
    fn it_registers_with_the_orchestrator() {
        let mut o = crate::Orchestrator::default();
        o.register(Box::new(engine("ok", 5000, 3))).expect("registered");
        let t = o.translate(&request("Szia")).expect("translated");
        assert_eq!(t.text, "Hello");
        assert_eq!(t.engine, "opus-mt-hu-en");
    }
}
