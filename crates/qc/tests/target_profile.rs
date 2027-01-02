//! AM-2 (CFA4-RENDER-INTEGRATION-PLAN-001 16.5, AC-29): a QC profile that names where its
//! requirements come from (`[target] source` and `checked`), checked on synthetic files.

mod common;

use std::sync::atomic::AtomicBool;

use cfa4_qc::profile::Basis;
use cfa4_qc::{Expectation, Options, QcProfile, QcReport, Status, Verdict};

fn profile(target: &str) -> Result<QcProfile, cfa4_qc::Error> {
    QcProfile::from_toml(&format!("schema = \"cfa4-qc-profile/2\"\nid = \"video-site\"\nversion = 1\ntitle = \"YouTube 1080p\"\n{target}"))
}

/// A profile needs a check: this section adds one.
const CONTAINER: &str = "[target.container]\nallow = [\"MPEG-4\"]\n";

const SOURCED: &str = "[target]\nsource = \"https://example.org/upload-requirements\"\nchecked = \"2027-01-01\"\n";

fn run(p: &QcProfile, bytes: Vec<u8>) -> QcReport {
    cfa4_qc::check("/out/export.mp4", common::reader(bytes), p, &Expectation::default(), Options::default(), &AtomicBool::new(false)).unwrap()
}

fn status(r: &QcReport, id: &str) -> Status {
    r.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no result for {id}")).status
}

#[test]
fn only_a_sourced_target_claims_a_basis() {
    let p = profile(&format!("{SOURCED}{CONTAINER}")).unwrap();
    assert_eq!(p.basis(), Basis::Sourced { source: "https://example.org/upload-requirements", checked: "2027-01-01" });
    // a platform's name in the title is not evidence
    assert_eq!(profile(CONTAINER).unwrap().basis(), Basis::Cfa4Default);
    for (id, _) in cfa4_qc::profile::BUILTIN {
        assert_eq!(QcProfile::builtin(id).unwrap().basis(), Basis::Cfa4Default, "{id}");
    }
}

#[test]
fn source_and_date_are_validated() {
    let long = "x".repeat(cfa4_qc::target::MAX_SOURCE + 1);
    for bad in [
        "[target]\nsource = \"a\"\n".to_string(),
        "[target]\nchecked = \"2027-01-01\"\n".to_string(),
        "[target]\nsource = \" \"\nchecked = \"2027-01-01\"\n".to_string(),
        format!("[target]\nsource = \"{long}\"\nchecked = \"2027-01-01\"\n"),
        "[target]\nsource = \"a\"\nchecked = \"2027-02-30\"\n".to_string(),
        "[target]\nsource = \"a\"\nchecked = \"2027-1-1\"\n".to_string(),
        "[target]\nsource = \"a\"\nchecked = \"01/01/2027\"\n".to_string(),
        "[target]\nsource = \"a\"\nchecked = \"+2027-1-01\"\n".to_string(),
        "[target]\nsource = 1\nchecked = \"2027-01-01\"\n".to_string(),
    ] {
        let err = profile(&format!("{bad}{CONTAINER}")).unwrap_err().to_string();
        assert!(err.contains("source") || err.contains("checked"), "{bad}: {err}");
    }
    // `/1` profiles have no `[target]` at all
    assert!(
        QcProfile::from_toml("schema = \"cfa4-qc-profile/1\"\nid = \"a\"\nversion = 1\ntitle = \"a\"\n[target]\nsource = \"a\"\nchecked = \"2027-01-01\"\n")
            .is_err()
    );
}

#[test]
fn a_wrong_file_fails_the_target_and_checking_changes_nothing() {
    let file = common::mp4(&common::Spec::default());
    let good = profile(&format!("{SOURCED}{CONTAINER}[target.video]\ncodec = [\"H.264\"]\nwidth = {{ pass = {{ min = 64, max = 64 }} }}\n")).unwrap();
    let r = run(&good, file.clone());
    assert_eq!(status(&r, "probe.container"), Status::Pass);
    assert_eq!(status(&r, "probe.videoFormat"), Status::Pass);

    // wrong codec, wrong size and wrong loudness
    for bad in ["[target.video]\ncodec = [\"HEVC\"]\n", "[target.video]\nwidth = { pass = { min = 1920, max = 1920 } }\n"] {
        let r = run(&profile(&format!("{SOURCED}{bad}")).unwrap(), file.clone());
        assert_eq!(status(&r, "probe.videoFormat"), Status::Fail, "{bad}");
        assert_eq!(r.summary.verdict, Verdict::Fail, "{bad}");
    }
    let loud = profile(&format!("{SOURCED}[target.loudness]\nintegrated = {{ pass = {{ min = -24.0, max = -22.0 }} }}\n")).unwrap();
    let r = run(&loud, file.clone());
    assert_eq!(status(&r, "audio.loudness"), Status::Fail);

    // QC reads only: the file on disk stays byte for byte the same
    let path = std::env::temp_dir().join(format!("cfa4-qc-am2-{}.mp4", std::process::id()));
    std::fs::write(&path, &file).unwrap();
    cfa4_qc::check_file(&path, &good, &Expectation::default(), Options::default(), &AtomicBool::new(false)).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), file);
    std::fs::remove_file(&path).unwrap();
}
