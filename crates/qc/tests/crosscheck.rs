//! The second opinion (plan X1): a second engine reads the file too and `crosscheck.*` compares
//! the two readings. Tested with fake engines: agreement passes, every kind of disagreement is
//! flagged, and a missing, failing, crashing or cancelled engine is NOT_RUN or a finding, never a
//! PASS.

mod common;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use cfa4_media::SharedReader;
use cfa4_qc::crosscheck::{CrossCheck, ForeignFacts, ForeignKind, ForeignStream};
use cfa4_qc::expect::Rate;
use cfa4_qc::{Expectation, Options, QcProfile, QcReport, Status, Verdict};
use common::{FPS, H, Spec, W};

fn plan() -> Expectation {
    Expectation { video: Some(true), frames: Some(24), frame_rate: Some(Rate { num: i64::from(FPS), den: 1 }), ..Expectation::default() }
}

fn run_with(engine: Option<Arc<dyn CrossCheck>>, cancel: bool) -> QcReport {
    let p = QcProfile::builtin("delivery-web").unwrap();
    let opts = Options { crosscheck: engine, ..Options::default() };
    cfa4_qc::check("/exports/test.mp4", common::reader(common::mp4(&Spec::default())), &p, &plan(), opts, &AtomicBool::new(cancel)).unwrap()
}

fn get<'a>(r: &'a QcReport, id: &str) -> &'a cfa4_qc::CheckResult {
    r.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no result for {id}"))
}

const IDS: [&str; 4] = ["crosscheck.streams", "crosscheck.duration", "crosscheck.frameCount", "crosscheck.loudness"];

#[derive(Debug)]
enum How {
    Facts(ForeignFacts),
    Fail(&'static str),
    Crash,
}

#[derive(Debug)]
struct Fake(How);

impl CrossCheck for Fake {
    fn version(&self) -> String {
        "fake 1.0".into()
    }
    fn analyse(&self, _: &str, _: SharedReader, _: &AtomicBool) -> Result<ForeignFacts, String> {
        match &self.0 {
            How::Facts(f) => Ok(f.clone()),
            How::Fail(e) => Err((*e).into()),
            #[allow(clippy::panic)]
            How::Crash => panic!("the second engine crashed"),
        }
    }
}

/// What a faithful second engine reports for the default fixture, taken from the own reading.
fn agreeing(own: &QcReport) -> ForeignFacts {
    let duration = get(own, "integrity.duration").detail["durationMs"].as_f64().unwrap();
    let lufs = get(own, "audio.loudness").value.unwrap();
    ForeignFacts {
        streams: vec![
            ForeignStream { kind: ForeignKind::Video, codec: "h264".into(), width: Some(W), height: Some(H), channels: None, sample_rate: None },
            ForeignStream { kind: ForeignKind::Audio, codec: "aac".into(), width: None, height: None, channels: Some(2), sample_rate: Some(48_000) },
        ],
        duration_ms: Some(duration),
        video_frames: Some(24),
        integrated_lufs: Some(lufs),
    }
}

fn engine(how: How) -> Option<Arc<dyn CrossCheck>> {
    Some(Arc::new(Fake(how)))
}

#[test]
fn no_engine_is_not_run_never_pass() {
    let r = run_with(None, false);
    for id in IDS {
        let c = get(&r, id);
        assert_eq!(c.status, Status::NotRun, "{id}");
        assert!(c.reason.as_deref().unwrap().contains("no second media engine"), "{id}: {:?}", c.reason);
    }
    assert_eq!(r.tools.ffmpeg, None);
    assert_ne!(r.summary.verdict, Verdict::Pass);
}

#[test]
fn agreeing_engine_passes_and_is_named_in_the_tools() {
    let own = run_with(None, false);
    let r = run_with(engine(How::Facts(agreeing(&own))), false);
    for id in IDS {
        let c = get(&r, id);
        assert_eq!(c.status, Status::Pass, "{id}: {:?} {:?} {:?}", c.reason, c.events, c.value);
    }
    assert_eq!(r.tools.ffmpeg.as_deref(), Some("fake 1.0"));
    assert_eq!(get(&r, "crosscheck.frameCount").value, Some(0.0));
}

#[test]
fn every_disagreement_is_flagged() {
    let own = run_with(None, false);
    let mut f = agreeing(&own);
    f.video_frames = Some(23);
    f.integrated_lufs = f.integrated_lufs.map(|l| l - 3.0);
    f.duration_ms = f.duration_ms.map(|d| d + 500.0);
    f.streams[0].width = Some(W * 2);
    f.streams[1].codec = "mp3".into();
    f.streams.push(ForeignStream { kind: ForeignKind::Audio, codec: "aac".into(), width: None, height: None, channels: Some(2), sample_rate: Some(48_000) });
    let r = run_with(engine(How::Facts(f)), false);
    for id in IDS {
        assert_eq!(get(&r, id).status, Status::Fail, "{id}");
    }
    let msgs: Vec<_> = get(&r, "crosscheck.streams").events.iter().map(|e| e.message.clone()).collect();
    assert!(msgs.iter().any(|m| m.contains("picture size")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("audio streams")), "{msgs:?}");
    assert!(msgs.iter().any(|m| m.contains("audio stream 0 codec")), "{msgs:?}");
    assert_ne!(r.summary.verdict, Verdict::Pass);
}

#[test]
fn the_codec_names_of_the_two_engines_may_differ_in_spelling() {
    let own = run_with(None, false);
    let mut f = agreeing(&own);
    f.streams[0].codec = "avc1".into();
    f.streams[1].codec = "AAC-LC".into();
    let r = run_with(engine(How::Facts(f)), false);
    assert_eq!(get(&r, "crosscheck.streams").status, Status::Pass, "{:?}", get(&r, "crosscheck.streams").events);
}

#[test]
fn an_engine_that_cannot_read_the_file_is_a_finding_and_the_rest_not_run() {
    let r = run_with(engine(How::Fail("unsupported container")), false);
    let s = get(&r, "crosscheck.streams");
    assert_eq!(s.status, Status::Fail);
    assert!(s.events[0].message.contains("unsupported container"));
    for id in &IDS[1..] {
        assert_eq!(get(&r, id).status, Status::NotRun, "{id}");
    }
    assert_eq!(r.tools.ffmpeg, None);
}

#[test]
fn a_crashing_engine_does_not_crash_qc() {
    let r = run_with(engine(How::Crash), false);
    assert_eq!(get(&r, "crosscheck.streams").status, Status::Fail);
    assert!(get(&r, "crosscheck.streams").events[0].message.contains("failed unexpectedly"));
    assert_eq!(get(&r, "crosscheck.loudness").status, Status::NotRun);
}

#[test]
fn a_cancelled_run_reads_nothing_from_the_second_engine() {
    let r = run_with(engine(How::Crash), true);
    for id in IDS {
        assert_eq!(get(&r, id).status, Status::NotRun, "{id}");
    }
    assert_eq!(r.summary.verdict, Verdict::Incomplete);
}

#[test]
fn an_engine_without_audio_leaves_loudness_not_run() {
    let own = run_with(None, false);
    let mut f = agreeing(&own);
    f.integrated_lufs = None;
    let r = run_with(engine(How::Facts(f)), false);
    assert_eq!(get(&r, "crosscheck.loudness").status, Status::NotRun);
    assert_eq!(get(&r, "crosscheck.frameCount").status, Status::Pass);
}

/// An engine that says it cannot be used (switched off, refused build): NOT_RUN with its reason,
/// and the file is never handed to it.
#[derive(Debug)]
struct Unavailable;

impl CrossCheck for Unavailable {
    fn version(&self) -> String {
        "off 1.0".into()
    }
    fn unavailable(&self) -> Option<String> {
        Some("switched off for this test".into())
    }
    #[allow(clippy::panic)]
    fn analyse(&self, _: &str, _: SharedReader, _: &AtomicBool) -> Result<ForeignFacts, String> {
        panic!("an unavailable engine must not be asked to read the file")
    }
}

#[test]
fn an_unavailable_engine_is_not_run_with_its_reason() {
    let r = run_with(Some(Arc::new(Unavailable)), false);
    for id in IDS {
        let c = get(&r, id);
        assert_eq!(c.status, Status::NotRun, "{id}");
        assert!(c.reason.as_deref().unwrap_or_default().contains("switched off for this test"), "{id}: {:?}", c.reason);
    }
    assert!(r.tools.ffmpeg.is_none());
}
