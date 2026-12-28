//! `video.flash` on a synthetic MP4: the new area, red and pattern pre-screens leave an ordinary
//! moving picture alone and report their scope.

mod common;

use std::sync::atomic::AtomicBool;

use cfa4_qc::expect::Rate;
use cfa4_qc::{Expectation, Options, QcProfile, Status};
use common::{FPS, Spec};

const PROFILE: &str = "schema = \"cfa4-qc-profile/1\"\nid = \"flash-test\"\nversion = 1\ntitle = \"t\"\n\
    [checks.\"probe.open\"]\n[checks.\"video.flash\"]\n";

#[test]
fn an_ordinary_picture_passes_and_reports_the_new_counters() {
    let spec = Spec { frames: 60, audio_channels: None, ..Spec::default() };
    let p = QcProfile::from_toml(PROFILE).unwrap();
    let expect = Expectation { video: Some(true), frames: Some(60), frame_rate: Some(Rate { num: i64::from(FPS), den: 1 }), ..Expectation::default() };
    let c =
        cfa4_qc::check_with_outputs("/exports/a.mp4", common::reader(common::mp4(&spec)), &p, &expect, Options::default(), &AtomicBool::new(false)).unwrap();
    let r = c.report.checks.iter().find(|r| r.id == "video.flash").expect("video.flash has a result");
    assert_eq!(r.status, Status::Pass, "{r:?}");
    for key in ["areaFlashes", "redFlashes", "patternRuns", "areaShare", "redSwing", "patternPairs"] {
        assert!(r.detail.contains_key(key), "{key} missing: {:?}", r.detail);
    }
    assert_eq!(r.detail["redFlashes"], 0);
}
