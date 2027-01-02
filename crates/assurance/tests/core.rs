//! F1 acceptance: aggregation, "no PASS without evidence", `BLOCKER = STOP`, deterministic reports,
//! the evidence store and the import of earlier audits.

use std::collections::BTreeMap;

use cfa4_assurance::legacy::{self, Validity};
use cfa4_assurance::{Evidence, EvidenceLevel, EvidenceStore, Outcome, Reason, Rule, RuleSet, RunBuilder, RunMeta, Severity, Status, report};

fn rule(id: &str, severity: Severity, depends_on: &[&str]) -> Rule {
    Rule {
        id: id.into(),
        version: 1,
        title: "t".into(),
        severity,
        required_level: EvidenceLevel::Tested,
        source: "test".into(),
        max_age_hours: None,
        manual: false,
        depends_on: depends_on.iter().map(|d| (*d).to_owned()).collect(),
        inputs: Vec::new(),
    }
}

fn meta() -> RunMeta {
    RunMeta {
        run_id: "01944f5e-7b1c-7000-8000-000000000001".into(),
        profile: "full".into(),
        actor: "test".into(),
        started_at: "2026-12-30T00:00:00Z".into(),
        commits: BTreeMap::from([("CFA4-editor".into(), "b7ba69e2".into())]),
    }
}

fn evidence(level: EvidenceLevel) -> Vec<Evidence> {
    vec![Evidence { sha256: "a".repeat(64), level, kind: "log".into(), source: "ci".into(), bytes: 1, captured_at: "2026-12-30T00:00:00Z".into() }]
}

fn pass() -> Outcome {
    Outcome::Pass { evidence: evidence(EvidenceLevel::Tested) }
}

fn fail() -> Outcome {
    Outcome::Fail { evidence: evidence(EvidenceLevel::Tested), location: "src/a.rs".into(), message: "bad".into() }
}

#[test]
fn aggregation_never_turns_a_partial_result_into_pass() {
    use Status::{Blocked, Fail, NotApplicable, NotTested, Pass};
    assert_eq!(Status::aggregate([Pass, NotTested]), NotTested);
    assert_eq!(Status::aggregate([Pass, NotTested, Blocked]), Blocked);
    assert_eq!(Status::aggregate([Blocked, Fail, Pass]), Fail);
    assert_eq!(Status::aggregate([Pass, NotApplicable]), Pass);
    assert_eq!(Status::aggregate([]), NotApplicable);
}

#[test]
fn pass_and_fail_need_evidence_of_the_required_level() {
    let rules = RuleSet::new(vec![rule("CAR-SEC-001", Severity::High, &[])]).unwrap();
    let mut run = RunBuilder::new(&rules, meta(), ["CAR-SEC-001".to_owned()]).unwrap();
    for bad in [
        Outcome::Pass { evidence: Vec::new() },
        Outcome::Pass { evidence: evidence(EvidenceLevel::Configured) },
        Outcome::Fail { evidence: Vec::new(), location: "x".into(), message: "y".into() },
        Outcome::NotApplicable { justification: " ".into() },
    ] {
        assert!(run.add("CAR-SEC-001", "*", bad, None).is_err());
    }
    run.add("CAR-SEC-001", "*", pass(), None).unwrap();
    assert!(run.add("CAR-SEC-001", "*", fail(), None).is_err(), "one result per rule and scope");
}

#[test]
fn only_a_person_judges_a_manual_rule_and_a_missing_result_is_not_tested() {
    let mut manual = rule("CAR-INT-001", Severity::Medium, &[]);
    manual.manual = true;
    let rules = RuleSet::new(vec![manual, rule("CAR-SEC-001", Severity::High, &[])]).unwrap();
    let mut run = RunBuilder::new(&rules, meta(), ["CAR-INT-001".to_owned(), "CAR-SEC-001".to_owned()]).unwrap();
    assert!(run.add("CAR-INT-001", "*", pass(), None).is_err());
    run.add("CAR-SEC-001", "*", pass(), None).unwrap();
    let run = run.finish().unwrap();
    assert_eq!(run.status(), Status::NotTested);
    assert_eq!(run.release_readiness(), "HOLD");
}

#[test]
fn a_blocker_stops_the_whole_dependency_chain() {
    // C depends on B depends on A; ids are in the opposite order of the dependencies.
    let rules = RuleSet::new(vec![
        rule("CAR-REL-001", Severity::Low, &["CAR-REL-002"]),
        rule("CAR-REL-002", Severity::Low, &["CAR-TEST-001"]),
        rule("CAR-TEST-001", Severity::Blocker, &[]),
    ])
    .unwrap();
    let all = ["CAR-REL-001", "CAR-REL-002", "CAR-TEST-001"].map(str::to_owned);
    let mut run = RunBuilder::new(&rules, meta(), all).unwrap();
    run.add("CAR-TEST-001", "*", fail(), None).unwrap();
    run.add("CAR-REL-001", "*", pass(), None).unwrap();
    let run = run.finish().unwrap();
    for id in ["CAR-REL-001", "CAR-REL-002"] {
        let result = run.results.iter().find(|r| r.rule_id == id).unwrap();
        assert!(matches!(&result.outcome, Outcome::Blocked { reason: Reason::UpstreamBlocker, .. }), "{id}: {result:?}");
    }
    let failed = run.results.iter().find(|r| r.rule_id == "CAR-TEST-001").unwrap();
    assert!(failed.finding_id.as_deref().is_some_and(|f| f.starts_with("F-CAR-TEST-001-") && f.len() == 23));
}

#[test]
fn bad_rule_sets_are_refused() {
    let cycle = vec![rule("CAR-SEC-001", Severity::Low, &["CAR-SEC-002"]), rule("CAR-SEC-002", Severity::Low, &["CAR-SEC-001"])];
    assert!(RuleSet::new(cycle).is_err());
    assert!(RuleSet::new(vec![rule("CAR-SEC-001", Severity::Low, &["CAR-SEC-009"])]).is_err());
    assert!(RuleSet::new(vec![rule("SEC-1", Severity::Low, &[])]).is_err());
}

#[test]
fn the_builtin_rules_and_profiles_load() {
    let rules = RuleSet::builtin().unwrap();
    assert_eq!(rules.len(), 49);
    assert_eq!(rules.selected("full").unwrap().len(), rules.len());
    assert!(!rules.selected("static").unwrap().is_empty());
    assert!(rules.selected("nope").is_err());
}

#[test]
fn the_report_is_deterministic_and_detects_changes() {
    let rules = RuleSet::builtin().unwrap();
    let run = || RunBuilder::new(&rules, meta(), rules.selected("static").unwrap()).unwrap().finish().unwrap();
    let first = report::report(&run()).unwrap();
    assert_eq!(cfa4_audit::canonical_bytes(&first).unwrap(), cfa4_audit::canonical_bytes(&report::report(&run()).unwrap()).unwrap());
    report::verify(&first).unwrap();
    let mut changed = first.clone();
    changed["status"] = "PASS".into();
    assert!(report::verify(&changed).is_err());
}

#[test]
fn evidence_is_redacted_stored_once_and_checked_on_read() {
    let dir = std::env::temp_dir().join(format!("cfa4-assurance-evidence-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let store = EvidenceStore::new(&dir);
    let put = || store.put("password=swordfish\nok\n", EvidenceLevel::Tested, "log", "https://u:p@host/log", "2026-12-30T00:00:00Z").unwrap();
    let first = put();
    assert_eq!(put().sha256, first.sha256);
    assert!(!first.source.contains(":p@"));
    assert!(!store.read(&first.sha256).unwrap().contains("swordfish"));
    std::fs::write(dir.join(&first.sha256), "tampered").unwrap();
    assert!(store.read(&first.sha256).is_err());
    assert!(store.read("../etc/passwd").is_err());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn earlier_audits_keep_their_record_and_an_old_pass_needs_validity() {
    assert_eq!(legacy::map_status(Some("PASS"), Validity::Unknown), (Status::NotTested, Some(Reason::Stale)));
    assert_eq!(legacy::map_status(Some("PASS"), Validity::Valid), (Status::Pass, None));
    assert_eq!(legacy::map_status(Some("HOLD"), Validity::Unknown), (Status::Blocked, None));
    assert_eq!(legacy::map_status(None, Validity::Valid), (Status::NotTested, Some(Reason::LegacyNoStatus)));

    let original = serde_json::json!({"sha256": "b".repeat(64), "original_status": "FAIL", "validity": "unknown", "label": "gpu", "extra": [1, "á"]});
    let inventory = serde_json::json!({"schema": legacy::INVENTORY_SCHEMA, "records": [original.clone()]}).to_string();
    let records = legacy::parse_inventory(&inventory).unwrap();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].mapped, Status::Fail);
    assert_eq!(records[0].original, original, "the original record round-trips unchanged");
    assert!(legacy::parse_inventory("{}").is_err());
    assert!(legacy::parse_inventory("not json").is_err());
}
