//! CFA4-TASK-CONTROL-CENTER-001 T1: every job with a thread of its own goes through the task queue.
//! With no free memory it waits with its reason, starts once there is room, and can be cancelled
//! while it waits. A source check keeps new threads from starting outside the queue unnoticed.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use cfa4_tasks::{Current, Nominal, Snapshot};
use cfa4_time::TICKS_PER_SECOND;
use serde_json::{Value, json};

use crate::Session;
use crate::media_test_util::tmp_dir;
use crate::task_host::TaskHost;

const GIB: u64 = 1 << 30;

/// Make `s` see a machine whose free memory is `free`.
fn gate(s: &mut Session) -> Arc<AtomicU64> {
    let free = Arc::new(AtomicU64::new(0));
    let seen = free.clone();
    s.tasks = TaskHost::new(Arc::new(move || Snapshot {
        nominal: Nominal { ram_physical_bytes: Some(64 * GIB), cpus_online: Some(16), ..Nominal::default() },
        current: Current { ram_available_bytes: Some(seen.load(Ordering::Relaxed)), ..Current::default() },
        notes: vec![],
    }));
    free
}

fn job_of<'a>(s: &'a Session, r: &Value) -> &'a crate::Job {
    let id = r["job"].as_u64().unwrap_or_else(|| panic!("no job in {r}"));
    s.jobs.iter().find(|j| j.id == id).expect("the job is listed at once")
}

/// Run `command` twice on a full machine: the first job is cancelled while it waits, the second
/// waits with its reason and finishes once memory is free.
fn check(s: &mut Session, command: &str, params: impl Fn(&str) -> Value) {
    let free = gate(s);

    let r = s.execute(command, params("cancelled")).unwrap_or_else(|e| panic!("{command}: {e}"));
    let id = r["job"].as_u64().unwrap_or_else(|| panic!("no job in {r}"));
    let status = job_of(s, &r).progress.status.lock().unwrap().clone();
    assert!(status.starts_with("Waiting: "), "{command}: {status}");
    s.execute("jobs.cancel", json!({"job": id})).unwrap();
    s.poll_persistence();
    let result = job_of(s, &r).result.lock().unwrap().clone();
    assert!(matches!(&result, Some(Err(e)) if e == "cancelled"), "{command}: {result:?}");

    let r = s.execute(command, params("run")).unwrap_or_else(|e| panic!("{command}: {e}"));
    assert_eq!(s.background.waiting(), 1, "{command}");
    free.store(48 * GIB, Ordering::Relaxed);
    s.tasks.resample();
    let t0 = Instant::now();
    while job_of(s, &r).result.lock().unwrap().is_none() || s.tasks.held() > 0 {
        assert!(t0.elapsed() < Duration::from_secs(120), "{command}: did not finish");
        s.poll_persistence();
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn wav(dir: &Path) -> std::path::PathBuf {
    let pcm: Vec<f32> = (0..48_000).map(|i| (i as f32 * 0.05).sin() * 0.3).collect();
    let path = dir.join("tone.wav");
    std::fs::write(&path, cfa4_media::wav::write_wav16(&pcm, 1, 48_000)).unwrap();
    path
}

fn mp4(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("clip.mp4");
    std::fs::write(&path, crate::smart_cut_tests::source_mp4()).unwrap();
    path
}

#[test]
fn atrac_conversion_is_queued() {
    let dir = tmp_dir("queue-atrac");
    let src = wav(&dir);
    check(&mut Session::default(), "audio.atracConvert", |n| json!({"input": src, "output": dir.join(format!("{n}.at3"))}));
}

#[test]
fn stream_copy_is_queued() {
    let dir = tmp_dir("queue-copy");
    let src = mp4(&dir);
    check(&mut Session::default(), "export.start", |n| json!({"scope": "copy", "path": src, "output": dir.join(format!("{n}.mp4"))}));
}

#[test]
fn smart_cut_is_queued() {
    let dir = tmp_dir("queue-cut");
    let src = mp4(&dir);
    let frame = crate::smart_cut_tests::frame;
    check(
        &mut Session::default(),
        "export.start",
        |n| json!({"path": src, "in": frame(10), "out": frame(30), "output": dir.join(format!("{n}.mp4")), "background": true}),
    );
}

#[test]
fn qc_is_queued() {
    let dir = tmp_dir("queue-qc");
    let src = mp4(&dir);
    check(&mut Session::default(), "qc.run", |_| json!({"path": src}));
}

#[test]
fn dcp_validation_is_queued() {
    let dir = tmp_dir("queue-dcp-validate");
    check(&mut Session::default(), "dcp.validate", |_| json!({"root": dir}));
}

#[test]
fn dcp_snapshot_is_queued() {
    let dir = tmp_dir("queue-dcp-snapshot");
    let root = dir.join("dcp");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("ASSETMAP"), "x").unwrap();
    check(&mut Session::default(), "dcp.snapshot", |n| json!({"root": root, "dest": dir.join(n)}));
}

#[test]
fn direct_export_is_queued() {
    let dir = tmp_dir("queue-export");
    let mut s = Session::default();
    s.execute("file.newSequence", json!({"name": "q", "fps": 25, "width": 64, "height": 36})).unwrap();
    let params = |n: &str| json!({"format": "h264", "path": dir.join(format!("{n}.mp4")), "range": "custom", "startTime": 0, "endTime": TICKS_PER_SECOND / 5});
    check(&mut s, "file.exportMedia", params);
    check(&mut s, "export.quick", |n| params(&format!("quick-{n}")));
}

#[test]
fn segment_analysis_is_queued() {
    let dir = tmp_dir("queue-segments");
    let src = mp4(&dir);
    let (mut s, items, _) = crate::media_test_util::session_with(&[src.as_path()]);
    let item = items[0];
    check(&mut s, "segments.detectBlack", |_| json!({"item": item.0}));
}

#[test]
fn speech_detection_is_queued() {
    let dir = tmp_dir("queue-speech");
    let src = wav(&dir);
    let mut s = Session::default();
    s.execute("file.newSequence", json!({"name": "s", "audio": 1, "video": 1})).unwrap();
    let item = crate::commands::import_bytes(&mut s, &src.to_string_lossy(), std::fs::read(&src).unwrap().into(), None).unwrap();
    s.execute("timeline.place", json!({"item": item.0, "audioTrack": "A1", "seconds": 0.0})).unwrap();
    check(&mut s, "audio.detectSpeech", |_| json!({"background": true}));
}

/// Where a thread may still be started without asking the queue, and why.
const EXCEPTIONS: &[(&str, usize, &str)] = &[
    ("ai_runtime.rs", 1, "AI runtime: owned by the AI jobs plan"),
    ("autosave.rs", 1, "the autosave writer lives as long as the session"),
    ("background.rs", 1, "the queue itself"),
    ("dcpomatic_export.rs", 2, "started only by the export queue, which already holds its resources; and its progress relay"),
    ("export_tools.rs", 2, "the export queue's own export (admitted by the queue) and a test"),
    ("media_watch.rs", 1, "the folder watcher lives as long as the session"),
];

#[test]
fn no_job_thread_starts_outside_the_queue() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut dirs = vec![src.clone()];
    let mut found = Vec::new();
    while let Some(dir) = dirs.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let name = path.strip_prefix(&src).unwrap().to_string_lossy().into_owned();
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let code = text.split("\n#[cfg(test)]\nmod tests {").next().unwrap_or_default();
            let whole = if name == "export_tools.rs" { text.as_str() } else { code };
            let n = whole.matches("thread::Builder::new()").count() + whole.matches("thread::spawn(").count();
            if n > 0 {
                found.push((name, n));
            }
        }
    }
    found.sort();
    let expected: Vec<(String, usize)> = EXCEPTIONS.iter().map(|(f, n, _)| ((*f).to_owned(), *n)).collect();
    assert_eq!(found, expected, "start job threads with crate::background::start; a long-lived service needs a justified exception here");
}
