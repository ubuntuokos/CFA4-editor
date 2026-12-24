//! The host client against an in-process fake worker that speaks the protocol (no model, no process).

use std::io::{BufReader, BufWriter, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use cfa4_ai_protocol::{Caps, ErrorCode, ErrorMessage, Limits, Loaded, Message, MessageReader, RunResult, WorkerInfo, write_message};
use cfa4_ai_workers::{JobError, WorkerTranscriber, run_job, run_vad};
use cfa4_project::{Transcript, Word};
use cfa4_speech::{Options, SpeechError, Transcriber};

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Good,
    ModelMissing,
    Silent,
}

fn transcript() -> Transcript {
    let mut t = Transcript { language: "en".into(), source: "whisper-base".into(), ..Default::default() };
    t.words.push(Word { text: "hello".into(), start: cfa4_time::Tick(0), end: cfa4_time::Tick(1_000_000), speaker: None, confidence: 1.0, language: None });
    t
}

fn fake_worker(stream: UnixStream, shm: &Path, mode: Mode) {
    let mut r = MessageReader::new(BufReader::new(stream.try_clone().unwrap()));
    let mut w = BufWriter::new(stream);
    let mut id = 100;
    let send = |m: Message, w: &mut BufWriter<UnixStream>| {
        write_message(w, &m).unwrap();
        w.flush().unwrap();
    };
    while let Ok(Some(msg)) = r.next_message() {
        id += 1;
        match msg {
            Message::Hello(h) => send(
                Message::Caps(Caps {
                    id,
                    reply_to: h.id,
                    protocol: 3,
                    worker: WorkerInfo { name: "fake".into(), version: "0".into(), license: None },
                    impls: vec!["whisper-base".into(), "silero-vad".into()],
                    limits: Limits { max_jobs: 1, max_buffer_bytes: None },
                    devices: None,
                    features: None,
                }),
                &mut w,
            ),
            Message::Load(l) if mode == Mode::ModelMissing => send(
                Message::Error(ErrorMessage {
                    id,
                    reply_to: Some(l.id),
                    job: None,
                    code: ErrorCode::ModelMissing,
                    message: "whisper-base".into(),
                    retryable: None,
                }),
                &mut w,
            ),
            Message::Load(l) => send(Message::Loaded(Loaded { id, reply_to: l.id, implementation: l.implementation, vram_mb: 0 }), &mut w),
            Message::Run(run) => {
                if mode == Mode::Silent {
                    return; // closes the connection
                }
                let audio = run.inputs.get("audio").unwrap();
                let bytes = std::fs::read(shm.join(audio.shm.trim_start_matches('/'))).unwrap();
                assert_eq!(bytes.len() as u64, audio.len);
                let (name, json) = if run.implementation == "silero-vad" {
                    let n = bytes.len() / 4 / 512 + 1;
                    let voiced: Vec<bool> = (0..n).map(|i| i % 2 == 0).collect();
                    ("vad", serde_json::to_vec(&serde_json::json!({"window_samples": 512, "sample_rate": 16000, "voiced": voiced})).unwrap())
                } else {
                    ("transcript", serde_json::to_vec(&transcript()).unwrap())
                };
                let mut out = run.outputs.get(name).unwrap().clone();
                let path = shm.join(out.shm.trim_start_matches('/'));
                let mut seg = std::fs::read(&path).unwrap();
                seg[..json.len()].copy_from_slice(&json);
                std::fs::write(&path, seg).unwrap();
                out.len = json.len() as u64;
                send(
                    Message::Progress(cfa4_ai_protocol::Progress { id, reply_to: run.id, job: run.job.clone(), done: 1, total: 2, stage: Some("half".into()) }),
                    &mut w,
                );
                send(
                    Message::Result(RunResult {
                        id: id + 1,
                        reply_to: run.id,
                        job: run.job,
                        outputs: [(name.to_string(), out)].into(),
                        metrics: None,
                        watermarked: None,
                    }),
                    &mut w,
                );
            }
            Message::Shutdown(_) => return,
            _ => {}
        }
    }
}

fn job(mode: Mode, progress: &mut dyn FnMut(f32, &str) -> bool) -> (Result<Transcript, JobError>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let shm = dir.path().to_path_buf();
    let h = std::thread::spawn(move || fake_worker(b, &shm, mode));
    let res = run_job(
        BufReader::new(a.try_clone().unwrap()),
        BufWriter::new(a),
        dir.path(),
        "whisper-base",
        Path::new("/models"),
        &[0.0; 16_000],
        &Options::default(),
        progress,
    );
    h.join().unwrap();
    (res, dir)
}

#[test]
fn a_transcript_comes_back_and_the_segments_are_removed() {
    let mut seen = Vec::new();
    let (res, dir) = job(Mode::Good, &mut |f, s| {
        seen.push((f, s.to_string()));
        true
    });
    let t = res.unwrap();
    assert_eq!(t.words.len(), 1);
    assert_eq!(seen, vec![(0.5, "half".to_string())]);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "segments must be removed");
}

#[test]
fn a_missing_model_is_not_installed_not_a_fallback() {
    let (res, _d) = job(Mode::ModelMissing, &mut |_, _| true);
    assert!(matches!(res.unwrap_err(), JobError::Worker { code: ErrorCode::ModelMissing, .. }));
    assert!(matches!(SpeechError::from(JobError::Worker { code: ErrorCode::ModelMissing, message: "m".into() }), SpeechError::NotInstalled(_)));
}

#[test]
fn stopping_in_the_progress_callback_cancels() {
    let (res, _d) = job(Mode::Good, &mut |_, _| false);
    assert!(matches!(res.unwrap_err(), JobError::Cancelled));
}

#[test]
fn a_worker_that_closes_the_connection_is_an_error_not_a_hang() {
    let (res, _d) = job(Mode::Silent, &mut |_, _| true);
    assert!(matches!(res.unwrap_err(), JobError::Transport(_)));
}

#[test]
fn empty_audio_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let (a, _b) = UnixStream::pair().unwrap();
    let res = run_job(
        BufReader::new(a.try_clone().unwrap()),
        BufWriter::new(a),
        dir.path(),
        "whisper-base",
        Path::new("/m"),
        &[],
        &Options::default(),
        &mut |_, _| true,
    );
    assert!(matches!(res.unwrap_err(), JobError::Transport(_)));
}

#[test]
fn a_missing_or_dying_worker_program_is_unavailable() {
    let t = WorkerTranscriber::new("/nonexistent/cfa4-speech-worker".into(), "/models".into(), "whisper-base".into());
    assert!(matches!(t.transcribe(&[0.0; 160], &Options::default(), &mut |_, _| true), Err(SpeechError::Unavailable(_))));
    let t = WorkerTranscriber::new("/bin/true".into(), "/models".into(), "whisper-base".into());
    assert!(matches!(t.transcribe(&[0.0; 160], &Options::default(), &mut |_, _| true), Err(SpeechError::Unavailable(_))));
}

/// With `CFA4_SPEECH_WORKER` set to the real worker program (built from CFA4-AI_modules), and no
/// model in an empty models directory, the answer is "not installed" (skipped when unset).
#[test]
fn the_real_worker_without_a_model_says_not_installed() {
    let Some(t) = WorkerTranscriber::from_env(tempfile::tempdir().unwrap().keep(), "whisper-base") else {
        return;
    };
    assert!(matches!(t.transcribe(&[0.0; 16_000], &Options::default(), &mut |_, _| true), Err(SpeechError::NotInstalled(_))));
}

#[test]
fn the_silero_detector_answers_one_flag_per_window_and_the_segments_are_removed() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let shm = dir.path().to_path_buf();
    let h = std::thread::spawn(move || fake_worker(b, &shm, Mode::Good));
    let (voiced, window) =
        run_vad(BufReader::new(a.try_clone().unwrap()), BufWriter::new(a), dir.path(), Path::new("/models"), &[0.0; 16_000], &mut |_, _| true).unwrap();
    h.join().unwrap();
    assert_eq!(window, 512);
    assert_eq!(voiced.len(), 16_000 / 512 + 1);
    assert!(voiced[0] && !voiced[1]);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "the shared-memory segments are removed");
}

#[test]
fn the_silero_detector_without_its_model_is_model_missing_not_a_fallback() {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let shm = dir.path().to_path_buf();
    let h = std::thread::spawn(move || fake_worker(b, &shm, Mode::ModelMissing));
    let res = run_vad(BufReader::new(a.try_clone().unwrap()), BufWriter::new(a), dir.path(), Path::new("/models"), &[0.0; 16_000], &mut |_, _| true);
    h.join().unwrap();
    assert!(matches!(res, Err(JobError::Worker { code: ErrorCode::ModelMissing, .. })));
    assert!(matches!(SpeechError::from(res.unwrap_err()), SpeechError::NotInstalled(_)));
}
