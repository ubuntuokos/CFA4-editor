//! The second-engine checks (`crosscheck.*`): a stand-in engine reports facts about a synthetic
//! MP4, and QC judges the differences by the profile. No engine, a refusing engine or a crashing
//! one is NOT_RUN with the reason, never PASS.

mod common;

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cfa4_qc::crosscheck::{CrossCheck, RefStream, RefStreamKind, ReferenceFacts};
use cfa4_qc::expect::Rate;
use cfa4_qc::{Expectation, Options, QcProfile, QcReport, Status, Verdict};
use common::{FPS, H, Spec, W};

const PROFILE: &str = concat!(
    include_str!("../profiles/delivery-web.toml"),
    r#"
[checks."crosscheck.streams"]
[checks."crosscheck.duration"]
pass = { min = -42.0, max = 42.0 }
accept = { min = -84.0, max = 84.0 }
[checks."crosscheck.frameCount"]
pass = { min = 0.0, max = 0.0 }
[checks."crosscheck.loudness"]
pass = { min = -0.1, max = 0.1 }
accept = { min = -0.5, max = 0.5 }
"#
);

#[derive(Debug, Clone)]
struct Fake {
    result: Result<ReferenceFacts, String>,
    panic: bool,
}

impl CrossCheck for Fake {
    fn analyse(&self, _: &Path, _: bool, _: &AtomicBool) -> Result<ReferenceFacts, String> {
        assert!(!self.panic, "the engine crashed");
        self.result.clone()
    }
}

fn facts(duration_ms: f64, lufs: f64) -> ReferenceFacts {
    ReferenceFacts {
        version: "Fake 1.0".into(),
        streams: vec![
            RefStream { kind: RefStreamKind::Video { width: W, height: H }, codec: "h264".into() },
            RefStream { kind: RefStreamKind::Audio { channels: 2, sample_rate: 48_000 }, codec: "aac".into() },
        ],
        duration_ms: Some(duration_ms),
        video_frames: Some(48),
        audio_lufs: Some(lufs),
    }
}

fn plan() -> Expectation {
    Expectation {
        video: Some(true),
        frames: Some(48),
        frame_rate: Some(Rate { num: i64::from(FPS), den: 1 }),
        audio_tracks: Some(1),
        audio_channels: Some(2),
        ..Expectation::default()
    }
}

fn run_with(engine: Option<Fake>) -> QcReport {
    let p = QcProfile::from_toml(PROFILE).unwrap();
    let opts = Options { crosscheck: engine.map(|e| Arc::new(e) as Arc<dyn CrossCheck>), crosscheck_path: Some("/exports/a.mp4".into()), ..Options::default() };
    let bytes = common::mp4(&Spec { frames: 48, ..Spec::default() });
    cfa4_qc::check("/exports/a.mp4", common::reader(bytes), &p, &plan(), opts, &AtomicBool::new(false)).unwrap()
}

fn get<'a>(r: &'a QcReport, id: &str) -> &'a cfa4_qc::CheckResult {
    r.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no result for {id}"))
}

/// QC's own duration and loudness of the file, read from a run against a placeholder engine.
fn baseline() -> (f64, f64) {
    let r = run_with(Some(Fake { result: Ok(facts(0.0, 0.0)), panic: false }));
    let ms = get(&r, "crosscheck.duration").detail["qcMs"].as_f64().unwrap();
    let lufs = get(&r, "crosscheck.loudness").detail["qcLufs"].as_f64().unwrap();
    (ms, lufs)
}

#[test]
fn an_engine_that_agrees_passes_and_is_named_in_the_report() {
    let (ms, lufs) = baseline();
    let r = run_with(Some(Fake { result: Ok(facts(ms, lufs)), panic: false }));
    for id in ["crosscheck.streams", "crosscheck.duration", "crosscheck.frameCount", "crosscheck.loudness"] {
        assert_eq!(get(&r, id).status, Status::Pass, "{id}: {:?}", get(&r, id));
    }
    assert_eq!(r.tools.ffmpeg.as_deref(), Some("Fake 1.0"));
}

#[test]
fn differences_between_the_engines_are_judged_by_the_profile() {
    let (ms, lufs) = baseline();
    let mut f = facts(ms + 60.0, lufs + 0.3);
    f.video_frames = Some(49);
    f.streams[1].kind = RefStreamKind::Audio { channels: 1, sample_rate: 48_000 };
    f.streams[0].kind = RefStreamKind::Video { width: W + 2, height: H };
    f.streams[0].codec = "hevc".into();
    let r = run_with(Some(Fake { result: Ok(f), panic: false }));
    assert_eq!(get(&r, "crosscheck.duration").status, Status::Warn);
    assert_eq!(get(&r, "crosscheck.loudness").status, Status::Warn);
    assert_eq!(get(&r, "crosscheck.frameCount").status, Status::Fail);
    assert_eq!(get(&r, "crosscheck.frameCount").value, Some(1.0));
    let s = get(&r, "crosscheck.streams");
    assert_eq!(s.status, Status::Fail);
    let text: String = s.events.iter().map(|e| e.message.clone()).collect::<Vec<_>>().join(" | ");
    for want in ["picture size", "video codec", "audio stream 0"] {
        assert!(text.contains(want), "{want} in {text}");
    }
    assert_eq!(r.summary.verdict, Verdict::Fail);
}

#[test]
fn no_engine_a_refusal_or_a_crash_is_not_run_with_the_reason() {
    for (engine, reason) in [
        (None, "no second decoding engine"),
        (Some(Fake { result: Err("FFmpeg is switched off".into()), panic: false }), "switched off"),
        (Some(Fake { result: Ok(facts(0.0, 0.0)), panic: true }), "crashed"),
    ] {
        let r = run_with(engine);
        for id in ["crosscheck.streams", "crosscheck.duration", "crosscheck.frameCount", "crosscheck.loudness"] {
            let c = get(&r, id);
            assert_eq!(c.status, Status::NotRun, "{id}");
            assert!(c.reason.as_deref().unwrap_or("").contains(reason), "{id}: {:?}", c.reason);
        }
        assert_eq!(r.tools.ffmpeg, None);
        // the checks are mandatory in this profile: the verdict is never PASS
        assert_ne!(r.summary.verdict, Verdict::Pass);
    }
}
