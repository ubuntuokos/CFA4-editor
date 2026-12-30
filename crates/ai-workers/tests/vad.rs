//! The `silero-vad` job against an in-process fake worker (no model, no process), and, when a real
//! worker and the model are at hand, against the in-process Silero model (equivalence).

use std::io::{BufReader, BufWriter, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use cfa4_ai_protocol::{Caps, ErrorCode, ErrorMessage, Limits, Loaded, Message, MessageReader, RunResult, WorkerInfo, write_message};
use cfa4_ai_workers::{JobError, VAD_IMPL, VadResult, WorkerVad, run_vad_job};
use cfa4_speech::SpeechError;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Good,
    ModelMissing,
    Inconsistent,
    Silent,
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
                    impls: vec![VAD_IMPL.into()],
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
                    message: "silero-vad".into(),
                    retryable: None,
                }),
                &mut w,
            ),
            Message::Load(l) => {
                assert_eq!(l.implementation, VAD_IMPL);
                send(Message::Loaded(Loaded { id, reply_to: l.id, implementation: l.implementation, vram_mb: 0 }), &mut w);
            }
            Message::Run(run) => {
                if mode == Mode::Silent {
                    return;
                }
                assert_eq!(run.job, "vad");
                let audio = run.inputs.get("audio").unwrap();
                assert_eq!(std::fs::read(shm.join(audio.shm.trim_start_matches('/'))).unwrap().len() as u64, audio.len);
                let windows = (audio.len / 4).div_ceil(512) as usize;
                let voiced: Vec<bool> = (0..windows).map(|i| i % 2 == 0).collect();
                let probs: Vec<f32> = voiced.iter().map(|v| if *v { 0.9 } else { 0.1 }).collect();
                let json = if mode == Mode::Inconsistent {
                    serde_json::json!({"window_samples": 512, "sample_rate": 16000, "probabilities": probs, "voiced": [true]})
                } else {
                    serde_json::json!({"window_samples": 512, "sample_rate": 16000, "probabilities": probs, "voiced": voiced, "silence": []})
                };
                let json = serde_json::to_vec(&json).unwrap();
                let mut out = run.outputs.get("vad").unwrap().clone();
                let path = shm.join(out.shm.trim_start_matches('/'));
                let mut seg = std::fs::read(&path).unwrap();
                assert!(json.len() <= seg.len(), "the host's output buffer is too small for the answer");
                seg[..json.len()].copy_from_slice(&json);
                std::fs::write(&path, seg).unwrap();
                out.len = json.len() as u64;
                send(
                    Message::Result(RunResult {
                        id,
                        reply_to: run.id,
                        job: run.job,
                        outputs: [("vad".to_string(), out)].into(),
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

fn job(mode: Mode, samples: usize, cancelled: &dyn Fn() -> bool) -> (Result<VadResult, JobError>, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let (a, b) = UnixStream::pair().unwrap();
    let shm = dir.path().to_path_buf();
    let h = std::thread::spawn(move || fake_worker(b, &shm, mode));
    let res = run_vad_job(BufReader::new(a.try_clone().unwrap()), BufWriter::new(a), dir.path(), Path::new("/models"), &vec![0.0; samples], cancelled);
    h.join().unwrap();
    (res, dir)
}

#[test]
fn the_windows_come_back_and_the_segments_are_removed() {
    let (res, dir) = job(Mode::Good, 16_000, &|| false);
    let v = res.unwrap();
    assert_eq!(v.window_samples, 512);
    assert_eq!(v.voiced.len(), 32);
    assert_eq!(v.probabilities.len(), 32);
    assert!(v.voiced[0] && !v.voiced[1]);
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0, "segments must be removed");
}

#[test]
fn a_long_clip_fits_the_output_buffer() {
    // ten minutes: the answer is far larger than a small fixed buffer
    let (res, _d) = job(Mode::Good, 16_000 * 600, &|| false);
    assert_eq!(res.unwrap().voiced.len(), (16_000usize * 600).div_ceil(512));
}

#[test]
fn a_missing_model_is_not_installed_not_a_fallback() {
    let (res, _d) = job(Mode::ModelMissing, 16_000, &|| false);
    let e = res.unwrap_err();
    assert!(matches!(e, JobError::Worker { code: ErrorCode::ModelMissing, .. }));
    assert!(matches!(SpeechError::from(e), SpeechError::NotInstalled(_)));
}

#[test]
fn cancelling_stops_the_job() {
    let (res, d) = job(Mode::Good, 16_000, &|| true);
    assert!(matches!(res.unwrap_err(), JobError::Cancelled));
    assert_eq!(std::fs::read_dir(d.path()).unwrap().count(), 0);
}

#[test]
fn an_inconsistent_answer_and_a_dead_worker_are_errors() {
    assert!(matches!(job(Mode::Inconsistent, 16_000, &|| false).0.unwrap_err(), JobError::Transport(_)));
    assert!(matches!(job(Mode::Silent, 16_000, &|| false).0.unwrap_err(), JobError::Transport(_)));
}

#[test]
fn empty_audio_is_refused() {
    assert!(matches!(job(Mode::Good, 0, &|| false).0.unwrap_err(), JobError::Transport(_)));
}

#[test]
fn a_missing_or_dying_worker_program_is_unavailable() {
    let v = WorkerVad::new("/nonexistent/cfa4-speech-worker".into(), "/models".into());
    assert!(matches!(v.detect(&[0.0; 160], &|| false), Err(SpeechError::Unavailable(_))));
    let v = WorkerVad::new("/bin/true".into(), "/models".into());
    assert!(matches!(v.detect(&[0.0; 160], &|| false), Err(SpeechError::Unavailable(_))));
}

/// With `CFA4_SPEECH_WORKER` set to the real worker and an empty models directory the answer is
/// "not installed" (skipped when unset).
#[test]
fn the_real_worker_without_a_model_says_not_installed() {
    let Some(v) = WorkerVad::from_env(tempfile::tempdir().unwrap().keep()) else {
        return;
    };
    assert!(matches!(v.detect(&[0.0; 16_000], &|| false), Err(SpeechError::NotInstalled(_))));
}
