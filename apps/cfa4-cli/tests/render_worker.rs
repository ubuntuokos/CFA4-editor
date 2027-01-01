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

/// The demo project, saved to `project` (a one-line script so the save has something to follow).
fn save_demo(dir: &std::path::Path, project: &std::path::Path) -> std::process::Output {
    let script = dir.join("setup.jsonl");
    std::fs::write(&script, "{\"id\":\"markers.markIn\",\"params\":{\"frame\":0}}\n").unwrap();
    std::process::Command::new(CLI).args(["--demo", "--save-as"]).arg(project).arg("run").arg(&script).output().unwrap()
}

fn frame_hashes(ffmpeg: &str, file: &std::path::Path) -> Vec<String> {
    let o = std::process::Command::new(ffmpeg).args(["-v", "error", "-i"]).arg(file).args(["-map", "0:v", "-f", "framemd5", "-"]).output().expect("run ffmpeg");
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    String::from_utf8_lossy(&o.stdout).lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split(',').nth(5).map(|h| h.trim().to_string())).collect()
}

/// D-20 on a real render: with an all-intra format every frame is coded alone, so the sliced render
/// decodes to exactly the frames of the render in one piece. (Inter-coded formats such as H.264 are
/// not bit-identical across slices, see the execution plan 8C.4 D-20.)
#[test]
fn render_sliced_with_an_intra_format_decodes_to_the_same_frames_as_one_piece() {
    let Some(ffmpeg) = ["/usr/local/bin/ffmpeg", "/usr/bin/ffmpeg"].into_iter().find(|p| std::path::Path::new(p).exists()) else {
        eprintln!("SKIPPED (render_sliced intra test): ffmpeg not found");
        return;
    };
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("p.fcproj");
    let setup = save_demo(dir.path(), &project);
    assert!(setup.status.success(), "{}", String::from_utf8_lossy(&setup.stderr));
    let whole = dir.path().join("whole.mov");
    let sliced = dir.path().join("sliced.mov");
    let run = |args: &[&str]| {
        let o = std::process::Command::new(CLI).arg("--project").arg(&project).arg("exec").args(args).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    let w = format!("path={}", whole.display());
    run(&["file.exportMedia", &w, "format=prores", "range=custom", "startSeconds=0", "endSeconds=2", "wait=true"]);
    let s = format!("path={}", sliced.display());
    let out = run(&["render.sliced", &s, "format=prores", "range=custom", "startSeconds=0", "endSeconds=2", "slices=3", "maxWorkers=2"]);
    assert!(out.contains("\"slices\": 3"), "{out}");
    let (a, b) = (frame_hashes(ffmpeg, &whole), frame_hashes(ffmpeg, &sliced));
    assert!(!a.is_empty());
    assert_eq!(a, b, "the sliced render must decode to the frames of the one-piece render");
    assert!(
        std::fs::read_dir(dir.path()).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().starts_with(".render-slices")),
        "the slice folder is removed"
    );
}

#[test]
fn render_sliced_refuses_what_it_cannot_do_and_never_takes_a_program_from_the_caller() {
    let dir = tempfile::tempdir().unwrap();
    let project = dir.path().join("p.fcproj");
    let setup = save_demo(dir.path(), &project);
    assert!(setup.status.success());
    let try_run = |args: &[&str]| std::process::Command::new(CLI).arg("--project").arg(&project).arg("exec").args(args).output().unwrap();
    // not an MP4/MOV path, no format, a program offered by the caller is not even a parameter
    assert!(!try_run(&["render.sliced", &format!("path={}", dir.path().join("a.wav").display()), "format=wav"]).status.success());
    assert!(!try_run(&["render.sliced", &format!("path={}", dir.path().join("a.mp4").display())]).status.success());
    let o = try_run(&["render.sliced", &format!("path={}", dir.path().join("a.mp4").display()), "format=h264", "program=/bin/true", "slices=0"]);
    assert!(!o.status.success());
    // a project that is not saved cannot be rendered by workers that open the file
    let o = std::process::Command::new(CLI)
        .args(["--demo", "exec", "render.sliced"])
        .arg(format!("path={}", dir.path().join("b.mp4").display()))
        .arg("format=h264")
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(String::from_utf8_lossy(&o.stderr).contains("save the project"), "{}", String::from_utf8_lossy(&o.stderr));
}
