//! PV-2: the QC evidence of a package (`PKG.QC.*`, `PKG.VER.*`), with real `cfa4-qc` reports built
//! in the tests. A report that was edited, made for another file, or says FAIL/INCOMPLETE never
//! lets the package pass.

use std::fs;
use std::path::PathBuf;

use cfa4_pkg_validate::rules::*;
use cfa4_pkg_validate::{PackageProfile, Status, ValidationControl, ValidationReport, ValidationRequest, Verdict, validate};
use cfa4_qc::catalog::{self, Measure};
use cfa4_qc::report::{Answer, AnswerValue, Parts, RenderOutcome, RenderStatus, ReviewState};
use cfa4_qc::{CheckResult, FileRef, HumanReview, QcProfile, QcReport};
use sha2::Digest;

fn sha256(d: &[u8]) -> String {
    sha2::Sha256::digest(d).iter().map(|b| format!("{b:02x}")).collect()
}

fn review_done() -> HumanReview {
    HumanReview {
        state: ReviewState::Done,
        reviewer: Some("QC".into()),
        answers: cfa4_qc::report::QUESTIONS
            .iter()
            .map(|(id, _)| Answer {
                question: (*id).into(),
                answer: if *id == "picture.colorContrast" { AnswerValue::Yes } else { AnswerValue::No },
                note: String::new(),
            })
            .collect(),
        findings: vec![],
    }
}

/// A report whose mandatory checks all pass (a value inside each pass bound), or FAILs when `fail`.
fn qc_report(profile_id: &str, master_name: &str, master: &[u8], fail: bool, complete: bool) -> QcReport {
    let p = QcProfile::builtin(profile_id).unwrap();
    let checks: Vec<CheckResult> = if complete {
        p.checks
            .iter()
            .map(|(id, spec)| match catalog::check(id).unwrap().measure {
                Measure::Value => {
                    let b = spec.pass.unwrap();
                    let mid = match (b.min, b.max) {
                        (Some(a), Some(z)) => (a + z) / 2.0,
                        (Some(a), None) => a + 1.0,
                        (None, Some(z)) => z - 1.0,
                        (None, None) => 0.0,
                    };
                    CheckResult::measured(id, spec, if fail { 1.0e6 } else { mid })
                }
                Measure::Findings => CheckResult::findings(id, spec, cfa4_qc::Status::Fail, vec![]),
            })
            .collect()
    } else {
        vec![]
    };
    let parts = Parts { checks, human: Some(review_done()), render: Some(RenderOutcome { status: RenderStatus::Done, error: None }), ..Parts::default() };
    QcReport::assemble(&p, FileRef { path: format!("/work/out/{master_name}"), sha256: sha256(master), bytes: master.len() as u64 }, parts).unwrap()
}

struct Pkg(PathBuf);

impl Pkg {
    fn new(tag: &str) -> Pkg {
        let d = std::env::temp_dir().join(format!("cfa4-pkgv-qc-{}-{tag}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        Pkg(d)
    }
    fn put(&self, rel: &str, data: &[u8]) {
        fs::write(self.0.join(rel), data).unwrap();
    }
    fn manifest(&self) {
        let mut names: Vec<String> =
            fs::read_dir(&self.0).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n != "MANIFEST.sha256").collect();
        names.sort();
        let mut t = String::new();
        for n in names {
            t.push_str(&format!("{}  {n}\n", sha256(&fs::read(self.0.join(&n)).unwrap())));
        }
        fs::write(self.0.join("MANIFEST.sha256"), t).unwrap();
    }
    fn run(&self) -> ValidationReport {
        validate(&ValidationRequest::new(&self.0, qc_only_profile()), &ValidationControl::new()).unwrap()
    }
}

impl Drop for Pkg {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn status_of(r: &ValidationReport, rule: &str) -> Status {
    r.findings.iter().filter(|f| f.rule == rule).map(|f| f.status).max().unwrap_or(Status::Unchecked)
}

/// The archive profile without the metadata declaration (PV-3): these tests are about the QC evidence.
fn qc_only_profile() -> PackageProfile {
    let mut p = PackageProfile::builtin("broadcast-master-archive").unwrap();
    p.meta = None;
    p
}

const MASTER: &[u8] = b"the master essence, long enough to hash";

fn good(tag: &str) -> Pkg {
    let p = Pkg::new(tag);
    p.put("show.mxf", MASTER);
    p.put("show.cfa4qc.json", qc_report("broadcast-ebu-r128", "show.mxf", MASTER, false, true).to_json().unwrap().as_bytes());
    p.manifest();
    p
}

#[test]
fn package_with_a_matching_passing_report_passes() {
    let p = good("good");
    let r = p.run();
    assert_eq!(r.verdict, Verdict::Pass, "{:#?}", r.findings);
    for rule in [QC_PRESENT, QC_VALID, QC_BOUND, QC_VERDICT, VER_SCHEMA, VER_PROFILE] {
        assert_eq!(status_of(&r, rule), Status::Pass, "{rule}");
    }
}

#[test]
fn missing_report_fails() {
    let p = good("missing");
    fs::remove_file(p.0.join("show.cfa4qc.json")).unwrap();
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, QC_PRESENT), Status::Fail);
    assert_eq!(status_of(&r, QC_BOUND), Status::Unchecked);
    assert_ne!(r.verdict, Verdict::Pass);
}

#[test]
fn two_reports_are_ambiguous() {
    let p = good("two");
    p.put("other.cfa4qc.json", b"{}");
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, QC_PRESENT), Status::Fail);
    assert_ne!(r.verdict, Verdict::Pass);
}

#[test]
fn report_for_another_file_does_not_cover_the_master() {
    let p = good("other");
    p.put("show.mxf", b"a DIFFERENT master of another length"); // the report was made for MASTER
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, QC_BOUND), Status::Fail);
    assert_eq!(r.verdict, Verdict::Fail);
    // same length, different bytes: the size check alone would not catch it, the hash does
    let mut same_len = MASTER.to_vec();
    same_len[3] ^= 1;
    p.put("show.mxf", &same_len);
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, QC_BOUND), Status::Fail);
    assert!(r.findings.iter().any(|f| f.rule == QC_BOUND && f.evidence.as_deref().is_some_and(|e| e.contains("SHA-256") || e.contains("report"))));
}

#[test]
fn renamed_master_is_a_warning_not_a_pass_of_the_name() {
    let p = good("renamed");
    fs::rename(p.0.join("show.mxf"), p.0.join("final.mxf")).unwrap();
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, QC_BOUND), Status::Warning);
    assert_eq!(r.verdict, Verdict::Pass); // hash and size still bind the report to the file
}

#[test]
fn fail_verdict_and_incomplete_verdict_never_pass() {
    let p = good("failv");
    p.put("show.cfa4qc.json", qc_report("broadcast-ebu-r128", "show.mxf", MASTER, true, true).to_json().unwrap().as_bytes());
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, QC_VERDICT), Status::Fail);
    assert_eq!(r.verdict, Verdict::Fail);

    p.put("show.cfa4qc.json", qc_report("broadcast-ebu-r128", "show.mxf", MASTER, false, false).to_json().unwrap().as_bytes());
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, QC_VERDICT), Status::Fail, "an INCOMPLETE report cannot vouch for the file");
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn edited_report_is_refused() {
    let p = good("edited");
    let text = String::from_utf8(fs::read(p.0.join("show.cfa4qc.json")).unwrap()).unwrap();
    // flip the verdict of a FAILed report to PASS by hand
    let failed = qc_report("broadcast-ebu-r128", "show.mxf", MASTER, true, true).to_json().unwrap();
    let forged = failed.replacen("\"verdict\": \"FAIL\"", "\"verdict\": \"PASS\"", 1);
    assert_ne!(forged, failed, "the forgery changed something");
    assert_ne!(forged, text);
    p.put("show.cfa4qc.json", forged.as_bytes());
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, QC_VALID), Status::Fail);
    assert_eq!(status_of(&r, QC_VERDICT), Status::Unchecked);
    assert_ne!(r.verdict, Verdict::Pass);
}

#[test]
fn unsupported_schema_and_garbage_are_not_pass() {
    let p = good("schema");
    let text = String::from_utf8(fs::read(p.0.join("show.cfa4qc.json")).unwrap()).unwrap();
    p.put("show.cfa4qc.json", text.replacen("cfa4-qc-report/2", "cfa4-qc-report/9", 1).as_bytes());
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, VER_SCHEMA), Status::Fail);
    assert_eq!(status_of(&r, QC_VALID), Status::Unchecked);
    assert_ne!(r.verdict, Verdict::Pass);

    for junk in [&b"not json"[..], b"{}", b"[]", &[0xFF, 0xFE][..], b""] {
        p.put("show.cfa4qc.json", junk);
        p.manifest();
        let r = p.run();
        assert_ne!(r.verdict, Verdict::Pass);
    }
}

#[test]
fn report_made_with_another_qc_profile_fails() {
    let p = good("profile");
    p.put("show.cfa4qc.json", qc_report("delivery-web", "show.mxf", MASTER, false, true).to_json().unwrap().as_bytes());
    p.manifest();
    let r = p.run();
    assert_eq!(status_of(&r, VER_PROFILE), Status::Fail);
    assert_eq!(r.verdict, Verdict::Fail);
}

#[test]
fn profiles_without_qc_keep_the_qc_rules_not_applicable() {
    let p = good("noqc");
    let mut prof = qc_only_profile();
    prof.qc = None;
    let r = validate(&ValidationRequest::new(&p.0, prof), &ValidationControl::new()).unwrap();
    for rule in [QC_PRESENT, QC_VALID, QC_BOUND, QC_VERDICT, VER_SCHEMA, VER_PROFILE] {
        assert_eq!(status_of(&r, rule), Status::NotApplicable, "{rule}");
    }
}

#[test]
fn oversized_report_is_not_read() {
    let p = good("big");
    let mut req = ValidationRequest::new(&p.0, qc_only_profile());
    req.limits.max_report_bytes = 10;
    let r = validate(&req, &ValidationControl::new()).unwrap();
    assert_eq!(status_of(&r, QC_PRESENT), Status::Fail);
    assert_ne!(r.verdict, Verdict::Pass);
}

#[test]
fn builtin_profile_round_trips_with_qc_spec() {
    let p = PackageProfile::builtin("broadcast-master-archive").unwrap();
    assert_eq!(p.version, 3);
    assert_eq!(PackageProfile::from_json(&p.to_json()).unwrap(), p);
}
