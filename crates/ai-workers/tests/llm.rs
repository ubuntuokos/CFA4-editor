//! The text-generation client against an in-process fake worker (no model, no process).

use std::io::{BufReader, BufWriter, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use cfa4_ai_protocol::{
    Caps, ErrorCode, ErrorMessage, Feature, Limits, Loaded, Message, MessageReader, Partial, PartialChannel, RunResult, WorkerInfo, validate, write_message,
};
use cfa4_ai_workers::{ChatMessage, GenerateOptions, LLM_IMPL, LlmError, LlmEvent, LlmSession, Role};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Good,
    ModelMissing,
    /// Never finishes a run by itself; answers a cancel.
    Endless,
    Crash,
}

fn send(w: &mut BufWriter<UnixStream>, m: &Message) {
    validate(m).unwrap();
    write_message(w, m).unwrap();
    w.flush().unwrap();
}

fn error(id: u64, reply_to: u64, job: Option<String>, code: ErrorCode) -> Message {
    Message::Error(ErrorMessage { id, reply_to: Some(reply_to), job, code, message: "m".into(), retryable: None, subcode: None })
}

fn fake_worker(stream: UnixStream, shm: &Path, mode: Mode) {
    let mut r = MessageReader::new(BufReader::new(stream.try_clone().unwrap()));
    let mut w = BufWriter::new(stream);
    let mut id = 100;
    let mut running: Option<(u64, String)> = None;
    while let Ok(Some(msg)) = r.next_message() {
        validate(&msg).unwrap();
        id += 1;
        match msg {
            Message::Hello(h) => send(
                &mut w,
                &Message::Caps(Caps {
                    id,
                    reply_to: h.id,
                    protocol: 5,
                    worker: WorkerInfo { name: "fake".into(), version: "0".into(), license: None },
                    impls: vec![LLM_IMPL.into()],
                    limits: Limits { max_jobs: 1, max_buffer_bytes: None },
                    devices: None,
                    features: Some(vec![Feature::Cancel, Feature::Stream]),
                }),
            ),
            Message::Load(l) if mode == Mode::ModelMissing => send(&mut w, &error(id, l.id, None, ErrorCode::ModelMissing)),
            Message::Load(l) => send(&mut w, &Message::Loaded(Loaded { id, reply_to: l.id, implementation: l.implementation, vram_mb: 0 })),
            Message::Run(run) => {
                if mode == Mode::Crash {
                    return;
                }
                for (seq, (text, channel)) in [("gondolom", Some(PartialChannel::Reasoning)), ("Szia, ", None), ("világ", None)].into_iter().enumerate() {
                    id += 1;
                    send(&mut w, &Message::Partial(Partial { id, reply_to: run.id, job: run.job.clone(), seq: seq as u64, text: text.into(), channel }));
                }
                if mode == Mode::Endless {
                    running = Some((run.id, run.job));
                    continue;
                }
                let prompt = &run.inputs["prompt"];
                let sent = std::fs::read(shm.join(prompt.shm.trim_start_matches('/'))).unwrap();
                assert!(String::from_utf8(sent).unwrap().contains("árvíztűrő"));
                let mut out = run.outputs["text"].clone();
                let body = serde_json::json!({"text": "Szia, világ", "reasoning": "gondolom", "finish_reason": "stop",
                    "usage": {"prompt_tokens": 4, "completion_tokens": 3}})
                .to_string();
                let path = shm.join(out.shm.trim_start_matches('/'));
                let mut file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
                file.write_all(body.as_bytes()).unwrap();
                out.len = body.len() as u64;
                id += 1;
                send(
                    &mut w,
                    &Message::Result(RunResult {
                        id,
                        reply_to: run.id,
                        job: run.job,
                        outputs: [("text".to_string(), out)].into(),
                        metrics: None,
                        watermarked: None,
                        state: None,
                    }),
                );
            }
            Message::Cancel(c) => {
                if let Some((run_id, job)) = running.take() {
                    assert_eq!(job, c.job);
                    send(&mut w, &error(id, run_id, Some(job), ErrorCode::Cancelled));
                }
            }
            Message::Shutdown(_) => return,
            _ => return,
        }
    }
}

struct Rig {
    shm: tempfile::TempDir,
    worker: Option<std::thread::JoinHandle<()>>,
}

fn start(mode: Mode) -> (Result<LlmSession, LlmError>, Rig) {
    let shm = tempfile::tempdir().unwrap();
    let (host, worker) = UnixStream::pair().unwrap();
    let dir: PathBuf = shm.path().to_path_buf();
    let thread = std::thread::spawn(move || fake_worker(worker, &dir, mode));
    let session = LlmSession::connect(host, shm.path(), Path::new("/models/x"), &AtomicBool::new(false), Duration::from_secs(10));
    (session, Rig { shm, worker: Some(thread) })
}

impl Rig {
    /// The worker ended and no shared-memory segment is left.
    fn finish(mut self) {
        self.worker.take().unwrap().join().unwrap();
        assert_eq!(std::fs::read_dir(self.shm.path()).unwrap().count(), 0);
    }
}

fn prompt() -> Vec<ChatMessage> {
    vec![ChatMessage { role: Role::User, content: "árvíztűrő tükörfúrógép".into() }]
}

#[test]
fn streams_both_channels_and_keeps_the_model_between_requests() {
    let (session, rig) = start(Mode::Good);
    let mut session = session.unwrap();
    for _ in 0..2 {
        let (mut answer, mut reasoning) = (String::new(), String::new());
        let got = session
            .generate(&prompt(), &GenerateOptions::default(), &AtomicBool::new(false), &mut |e| match e {
                LlmEvent::Answer(t) => answer.push_str(t),
                LlmEvent::Reasoning(t) => reasoning.push_str(t),
            })
            .unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((answer.as_str(), reasoning.as_str()), ("Szia, világ", "gondolom"));
        assert_eq!((got.text.as_str(), got.finish_reason.as_str(), got.completion_tokens), ("Szia, világ", "stop", Some(3)));
    }
    drop(session);
    rig.finish();
}

#[test]
fn a_cancel_reaches_the_worker_and_the_session_stays_usable() {
    let (session, rig) = start(Mode::Endless);
    let mut session = session.unwrap();
    let cancel = AtomicBool::new(false);
    let got = session.generate(&prompt(), &GenerateOptions::default(), &cancel, &mut |_| cancel.store(true, Ordering::Relaxed));
    assert_eq!(got.err(), Some(LlmError::Cancelled));
    assert!(session.is_usable());
    drop(session);
    rig.finish();
}

#[test]
fn a_missing_model_is_reported() {
    let (session, rig) = start(Mode::ModelMissing);
    assert_eq!(session.err().map(|e| e.code()), Some("model_missing"));
    rig.finish();
}

#[test]
fn a_dead_worker_is_an_error_and_ends_the_session() {
    let (session, rig) = start(Mode::Crash);
    let mut session = session.unwrap();
    let got = session.generate(&prompt(), &GenerateOptions::default(), &AtomicBool::new(false), &mut |_| {});
    assert_eq!(got.err().map(|e| e.code()), Some("crash"));
    assert!(!session.is_usable());
    drop(session);
    rig.finish();
}
