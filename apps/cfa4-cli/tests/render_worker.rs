// SPDX-License-Identifier: GPL-3.0-or-later
//! KDN-14 slice S2b: `cfa4-cli render-worker` as the worker of a sliced render. The slices of a
//! project, rendered by real worker processes, must put together to exactly the render in one
//! piece (decision D-20: identical decoded content, here PCM samples of a WAV render).

use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cfa4_render_slices::{ProcessWorker, SliceRange};
use cfa4_tasks::slice_run::{RunPolicy, SliceJob, run_slices};
use cfa4_time::Tick;

const CLI: &str = env!("CARGO_BIN_EXE_cfa4-cli");

/// The sample bytes of a canonical 44-byte-header WAV.
fn pcm(path: &std::path::Path) -> Vec<u8> {
    let b = std::fs::read(path).expect("read wav");
    assert!(b.len() > 44 && &b[0..4] == b"RIFF", "not a wav: {}", path.display());
    let at = b.windows(4).position(|w| w == b"data").expect("data chunk") + 8;
    b[at..].to_vec()
}

#[test]
fn sliced_render_by_worker_processes_equals_the_render_in_one_piece() {
    let dir = tempfile::tempdir().unwrap();
    let whole = dir.path().join("whole.wav");
    let o = std::process::Command::new(CLI).args(["--demo", "export"]).arg(&whole).args(["--start", "0", "--end", "3"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let whole_pcm = pcm(&whole);
    // the first 3 s of the demo, cut at whole seconds (frame boundaries)
    let secs = |s: f64| Tick::from_seconds_f64(s);
    let cuts = [0.0, 1.0, 2.0, 3.0];
    let mut ranges = Vec::new();
    for w in cuts.windows(2) {
        ranges.push(SliceRange { start: secs(w[0]), end: secs(w[1]) });
    }
    let worker = ProcessWorker {
        program: CLI.into(),
        args: vec!["--demo".into(), "render-worker".into(), "--format".into(), "wav".into()],
        output_dir: dir.path().to_path_buf(),
        extension: "wav".into(),
        ranges: ranges.clone(),
        timeout: Duration::from_secs(120),
    };
    let jobs: Vec<SliceJob> = (0..ranges.len() as u32).map(|i| SliceJob { index: i, first_segment: i, segment_count: 1 }).collect();
    let report = run_slices(&worker, &jobs, &RunPolicy { workers: 2, max_attempts: 2 }, &AtomicBool::new(false)).expect("sliced render");
    assert_eq!(report.outputs.len(), ranges.len());
    let mut joined = Vec::new();
    for out in &report.outputs {
        joined.extend(pcm(&out.path));
    }
    assert_eq!(joined.len(), whole_pcm.len(), "the slices cover as many samples as the whole");
    assert!(joined == whole_pcm, "the joined slices differ from the render in one piece");
}

#[test]
fn render_worker_needs_a_format_and_its_own_project() {
    let o = std::process::Command::new(CLI).args(["--demo", "render-worker"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
    let o = std::process::Command::new(CLI).args(["render-worker", "--format", "wav", "--bridge", "127.0.0.1:9"]).output().unwrap();
    assert_eq!(o.status.code(), Some(2));
}
