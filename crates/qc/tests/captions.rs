//! Caption QC in a QC run (plan CFA4-TV-EDITING-STUDIO-001, TV-F1d): the `captions.*` checks judge
//! the caption file given with the run, and are NOT_RUN (never PASS) without one.

mod common;

use std::sync::atomic::AtomicBool;

use cfa4_qc::{CaptionInput, Expectation, Options, QcProfile, QcReport, Status};
use common::Spec;

const IDS: [&str; 7] =
    ["captions.empty", "captions.order", "captions.overlap", "captions.duration", "captions.readingSpeed", "captions.lineLength", "captions.lineCount"];

fn profile() -> QcProfile {
    let mut text =
        String::from("schema = \"cfa4-qc-profile/2\"\nid = \"captions-test\"\nversion = 1\ntitle = \"t\"\ndescription = \"t\"\n[checks.\"probe.open\"]\n");
    for id in IDS {
        text.push_str(&format!("[checks.\"{id}\"]\n"));
    }
    QcProfile::from_toml(&text).unwrap()
}

fn run(srt: Option<&str>) -> QcReport {
    let captions = srt.map(|t| {
        let document = cfa4_captions::parse(t.as_bytes(), cfa4_captions::Format::Srt).unwrap();
        CaptionInput { document, limits: cfa4_qc::captions::CaptionLimits::default() }
    });
    let opts = Options { decode: false, captions, ..Options::default() };
    cfa4_qc::check("/exports/test.mp4", common::reader(common::mp4(&Spec::default())), &profile(), &Expectation::default(), opts, &AtomicBool::new(false))
        .unwrap()
}

fn get<'a>(r: &'a QcReport, id: &str) -> &'a cfa4_qc::CheckResult {
    r.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no result for {id}"))
}

#[test]
fn no_caption_file_is_not_run_never_pass() {
    let r = run(None);
    for id in IDS {
        assert_eq!(get(&r, id).status, Status::NotRun, "{id}");
    }
}

#[test]
fn clean_captions_pass_every_rule() {
    let r = run(Some("1\n00:00:01,000 --> 00:00:03,000\nHello there.\n\n2\n00:00:03,500 --> 00:00:05,500\nSecond line.\n"));
    for id in IDS {
        assert_eq!(get(&r, id).status, Status::Pass, "{id}");
    }
}

#[test]
fn each_broken_rule_is_found_at_its_cue() {
    let long = "x".repeat(60);
    let srt = format!(
        "1\n00:00:01,000 --> 00:00:01,300\nToo short.\n\n2\n00:00:02,000 --> 00:00:04,000\n{long}\n\n3\n00:00:05,000 --> 00:00:07,000\na\nb\nc\n\n4\n00:00:06,500 --> 00:00:09,000\nOverlaps the one before.\n"
    );
    let r = run(Some(&srt));
    for id in ["captions.duration", "captions.lineLength", "captions.lineCount", "captions.overlap", "captions.readingSpeed"] {
        let c = get(&r, id);
        assert_eq!(c.status, Status::Fail, "{id}");
        assert!(!c.events.is_empty(), "{id}");
    }
    assert_eq!(get(&r, "captions.empty").status, Status::Pass);
}
