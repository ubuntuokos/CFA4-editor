//! `video.frozen` on synthetic MP4 files: a picture held for two seconds or more WARNs with its
//! start and end; a short hold and a file that always moves PASS.

mod common;

use std::sync::atomic::AtomicBool;

use cfa4_qc::expect::Rate;
use cfa4_qc::{Expectation, Options, QcProfile, Status};
use common::{FPS, Spec};

const PROFILE: &str = "schema = \"cfa4-qc-profile/1\"\nid = \"frozen-test\"\nversion = 1\ntitle = \"t\"\n\
    [checks.\"probe.open\"]\n[checks.\"video.frozen\"]\n";

fn run(spec: &Spec) -> cfa4_qc::Checked {
    let p = QcProfile::from_toml(PROFILE).unwrap();
    let expect = Expectation {
        video: Some(true),
        frames: Some(u64::from(spec.frames)),
        frame_rate: Some(Rate { num: i64::from(FPS), den: 1 }),
        ..Expectation::default()
    };
    cfa4_qc::check_with_outputs("/exports/a.mp4", common::reader(common::mp4(spec)), &p, &expect, Options::default(), &AtomicBool::new(false)).unwrap()
}

fn frozen(c: &cfa4_qc::Checked) -> &cfa4_qc::CheckResult {
    c.report.checks.iter().find(|r| r.id == "video.frozen").expect("video.frozen has a result")
}

#[test]
fn a_picture_held_for_two_seconds_warns() {
    let c = run(&Spec { frames: 120, audio_channels: None, freeze: Some((20, 80)), ..Spec::default() });
    let r = frozen(&c);
    assert_eq!(r.status, Status::Warn, "{r:?}");
    assert_eq!(r.events.len(), 1, "{:?}", r.events);
    assert_eq!(r.events[0].at.frame, Some(20));
    assert_eq!(r.detail["frozenRuns"], 1);
    assert_eq!(r.detail["frozenFrames"], 60);
}

#[test]
fn a_short_hold_and_moving_pictures_pass() {
    let short = run(&Spec { frames: 120, audio_channels: None, freeze: Some((20, 50)), ..Spec::default() });
    assert_eq!(frozen(&short).status, Status::Pass, "{:?}", frozen(&short));
    let moving = run(&Spec { frames: 120, audio_channels: None, ..Spec::default() });
    assert_eq!(frozen(&moving).status, Status::Pass);
    assert_eq!(frozen(&moving).detail["frozenFrames"], 0);
}
