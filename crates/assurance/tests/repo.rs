//! The repository audit on a small clone and a fake GitHub.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

use cfa4_assurance::collect::Recorder;
use cfa4_assurance::github::{GithubError, Token, Transport};
use cfa4_assurance::repo_audit::{Sources, run};
use cfa4_assurance::{EvidenceStore, RuleSet, Run, RunMeta, Status, report};

struct Fake {
    answers: Vec<(&'static str, u16, String)>,
    asked: RefCell<Vec<String>>,
}

impl Transport for Fake {
    fn get(&self, path: &str) -> Result<(u16, String), GithubError> {
        self.asked.borrow_mut().push(path.to_owned());
        let hit = self.answers.iter().find(|(part, ..)| path.contains(part));
        Ok(hit.map_or((404, String::new()), |(_, status, body)| (*status, body.clone())))
    }
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.org", "-c", "commit.gpgsign=false"])
        .args(args)
        .output()
        .unwrap();
    assert!(ok.status.success(), "{args:?}: {}", String::from_utf8_lossy(&ok.stderr));
}

fn audit(name: &str, sources: &Sources<'_>) -> (Run, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = EvidenceStore::new(dir.path());
    let meta =
        RunMeta { run_id: "r".into(), profile: "repo".into(), actor: "test".into(), started_at: "2026-12-30T00:00:00Z".into(), commits: BTreeMap::new() };
    let rules = RuleSet::builtin().unwrap();
    let done = run(&rules, meta, &[name.to_owned()], sources, Recorder { store: &store, now: "2026-12-30T00:00:00Z" }).unwrap();
    (done, dir)
}

fn status(done: &Run, rule: &str) -> Status {
    done.results.iter().find(|r| r.rule_id == rule).unwrap().outcome.status()
}

#[test]
fn a_local_clone_is_checked_and_github_refusals_block() {
    let clone = tempfile::tempdir().unwrap();
    git(clone.path(), &["init", "-q"]);
    std::fs::create_dir_all(clone.path().join(".github/workflows")).unwrap();
    std::fs::write(clone.path().join(".github/workflows/a.yml"), "steps:\n  - uses: actions/checkout@v4\n").unwrap();
    std::fs::write(clone.path().join("README.md"), "[gone](docs/no.md) token=hunter2\n").unwrap();
    git(clone.path(), &["add", "-A"]);
    git(clone.path(), &["commit", "-qm", "x"]);
    let fake = Fake {
        answers: vec![
            ("/rules/branches/main", 403, String::new()),
            ("/pulls?", 200, r#"[{"number":7,"draft":false,"body":"no session","user":{"type":"User"}}]"#.into()),
            ("/issues?", 200, "[]".into()),
        ],
        asked: RefCell::default(),
    };
    let sources =
        Sources { clones: BTreeMap::from([("CFA4-editor".to_owned(), clone.path().to_path_buf())]), github: Some(&fake), sarif: BTreeMap::new(), since: None };
    let (done, _evidence) = audit("CFA4-editor", &sources);
    for failing in ["CAR-REPO-002", "CAR-REPO-003", "CAR-REPO-004", "CAR-REPO-008", "CAR-DOC-001"] {
        assert_eq!(status(&done, failing), Status::Fail, "{failing}");
    }
    assert_eq!(status(&done, "CAR-REPO-001"), Status::Blocked);
    assert_eq!(status(&done, "CAR-REPO-005"), Status::Blocked);
    assert_eq!(status(&done, "CAR-REPO-007"), Status::NotApplicable);
    assert!(!report::report(&done).unwrap().to_string().contains("hunter2"));
}

#[test]
fn of_the_private_repository_only_the_visibility_is_read() {
    let fake =
        Fake { answers: vec![("/repos/ubuntuokos/CFA4-private", 200, r#"{"private":false,"description":"secretwords"}"#.into())], asked: RefCell::default() };
    let sources = Sources { clones: BTreeMap::from([("CFA4-private".to_owned(), ".".into())]), github: Some(&fake), sarif: BTreeMap::new(), since: None };
    let (done, evidence) = audit("CFA4-private", &sources);
    assert_eq!(status(&done, "CAR-REPO-010"), Status::Fail);
    assert_eq!(fake.asked.borrow().as_slice(), ["/repos/ubuntuokos/CFA4-private"]);
    assert!(done.meta.commits.is_empty());
    for file in std::fs::read_dir(evidence.path()).unwrap() {
        assert!(!std::fs::read_to_string(file.unwrap().path()).unwrap().contains("secretwords"));
    }
    assert!(done.results.iter().all(|r| r.rule_id == "CAR-REPO-010" || r.outcome.status() == Status::NotApplicable));
}

#[test]
fn only_fine_grained_tokens_are_accepted_and_never_shown() {
    assert!(Token::new("ghp_0123456789012345678901234567890123").is_none());
    let token = Token::new("github_pat_0123456789012345678901234").unwrap();
    assert_eq!(format!("{token:?}"), "Token(<secret>)");
}

#[test]
fn architecture_rules_read_the_clone_and_a_block_stays_in_its_repository() {
    let clone = tempfile::tempdir().unwrap();
    git(clone.path(), &["init", "-q"]);
    let write = |path: &str, text: &str| {
        let path = clone.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("Cargo.lock", "name = \"rusqlite\"\n");
    write("crates/a/Cargo.toml", "[package]\nname = \"a\"\ndescription = \"d\"\n[dev-dependencies]\nb = { path = \"../b\" }\n");
    write("crates/a/src/lib.rs", "#[cfg(test)]\nmod tests {}\n");
    write("crates/b/Cargo.toml", "[package]\nname = \"b\"\n");
    write("crates/b/src/lib.rs", "// nothing\n");
    write("crates/s/src/x.sql", "CREATE SCHEMA IF NOT EXISTS s;\n");
    write("python/cfa4_qt/x.py", "from PyQt5 import QtCore\n# .exec_( in a comment\n");
    git(clone.path(), &["add", "-A"]);
    git(clone.path(), &["commit", "-qm", "x"]);
    let dir = tempfile::tempdir().unwrap();
    let store = EvidenceStore::new(dir.path());
    let meta = RunMeta { run_id: "r".into(), profile: "arch".into(), actor: "t".into(), started_at: "2026-12-30T00:00:00Z".into(), commits: BTreeMap::new() };
    let clean = tempfile::tempdir().unwrap();
    git(clean.path(), &["init", "-q"]);
    git(clean.path(), &["commit", "-qm", "x", "--allow-empty"]);
    let clones = BTreeMap::from([("CFA4-editor".to_owned(), clone.path().to_path_buf()), ("CFA4-sdk".to_owned(), clean.path().to_path_buf())]);
    let sources = Sources { clones, github: None, sarif: BTreeMap::new(), since: None };
    let names = ["CFA4-editor".to_owned(), "CFA4-sdk".to_owned()];
    let done = run(&RuleSet::builtin().unwrap(), meta, &names, &sources, Recorder { store: &store, now: "2026-12-30T00:00:00Z" }).unwrap();
    let of = |rule: &str, scope: &str| done.results.iter().find(|r| r.rule_id == rule && r.scope == scope).unwrap().outcome.clone();
    for rule in ["CAR-MOD-001", "CAR-MOD-002", "CAR-DB-001", "CAR-QT-001"] {
        assert_eq!(of(rule, "CFA4-editor").status(), Status::Fail, "{rule}");
    }
    // `b` is used by `a`; `a` itself is used by nothing.
    let cfa4_assurance::Outcome::Fail { message, .. } = of("CAR-MOD-002", "CFA4-editor") else { panic!("orphan") };
    assert!(message.contains("a: nothing") && !message.contains("b: nothing"), "{message}");
    // The failed blocker stops the schema check of its own repository only.
    let upstream = |scope| matches!(of("CAR-DB-002", scope), cfa4_assurance::Outcome::Blocked { reason: cfa4_assurance::Reason::UpstreamBlocker, .. });
    assert!(upstream("CFA4-editor") && !upstream("CFA4-sdk"));
}

#[test]
fn ai_components_never_pass_and_excluded_packages_fail() {
    let clone = tempfile::tempdir().unwrap();
    git(clone.path(), &["init", "-q"]);
    let write = |path: &str, text: &str| {
        let path = clone.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    };
    write("requirements/x.txt", "moviepy==2.0\n");
    write("crates/a/src/lib.rs", "// vulkan\nfn f() { Command::new(\"ffmpeg\"); }\n");
    write("crates/a/model.onnx", "w");
    git(clone.path(), &["add", "-A"]);
    git(clone.path(), &["commit", "-qm", "x"]);
    let dir = tempfile::tempdir().unwrap();
    let store = EvidenceStore::new(dir.path());
    let meta = RunMeta { run_id: "r".into(), profile: "ai-gpu".into(), actor: "t".into(), started_at: "2026-12-30T00:00:00Z".into(), commits: BTreeMap::new() };
    let clones = BTreeMap::from([("CFA4-editor".to_owned(), clone.path().to_path_buf())]);
    let sources = Sources { clones, github: None, sarif: BTreeMap::new(), since: None };
    let done = run(&RuleSet::builtin().unwrap(), meta, &["CFA4-editor".to_owned()], &sources, Recorder { store: &store, now: "2026-12-30T00:00:00Z" }).unwrap();
    let of = |rule: &str, scope: &str| done.results.iter().find(|r| r.rule_id == rule && r.scope == scope).unwrap().outcome.clone();
    assert_eq!(of("CAR-AI-001", "Vulkan").status(), Status::NotTested);
    // Without a plans clone an absent component cannot be called not applicable.
    assert_eq!(of("CAR-AI-001", "vLLM").status(), Status::Blocked);
    assert!(done.results.iter().filter(|r| r.rule_id == "CAR-AI-001").all(|r| r.outcome.status() != Status::Pass));
    assert_eq!(of("CAR-AI-002", "CFA4-editor").status(), Status::Fail);
    assert_eq!(of("CAR-MODEL-001", "CFA4-editor").status(), Status::Fail);
    let cfa4_assurance::Outcome::NotTested { detail, .. } = of("CAR-MEDIA-001", "CFA4-editor") else { panic!("media") };
    assert!(detail.contains("crates/a/src/lib.rs:2"), "{detail}");
}

#[test]
fn a_secret_is_located_without_its_value_and_an_old_pass_expires() {
    let clone = tempfile::tempdir().unwrap();
    git(clone.path(), &["init", "-q"]);
    // Built at run time, so that this file itself holds nothing that looks like a secret.
    let token = format!("ghp_{}", "a1".repeat(18));
    // Joined here for the same reason: a suppression marker without its reason.
    std::fs::write(clone.path().join("a.py"), format!("T = \"{token}\"\nx = 1  {} nosec\n", '#')).unwrap();
    std::fs::create_dir_all(clone.path().join("docs")).unwrap();
    std::fs::write(clone.path().join("docs/patent-review.md"), "| Formátum | Irány | Komponens | Csomag | Eredmény | Dátum | Vizsgáló / forrás |\n|---|---|---|---|---|---|---|\n| X | dec | y | alap | függőben |  |  |\n").unwrap();
    git(clone.path(), &["add", "-A"]);
    git(clone.path(), &["commit", "-qm", "x"]);
    let dir = tempfile::tempdir().unwrap();
    let store = EvidenceStore::new(dir.path());
    let meta =
        RunMeta { run_id: "r".into(), profile: "security".into(), actor: "t".into(), started_at: "2026-12-30T00:00:00Z".into(), commits: BTreeMap::new() };
    let clones = BTreeMap::from([("CFA4-editor".to_owned(), clone.path().to_path_buf())]);
    let sources = Sources { clones, github: None, sarif: BTreeMap::new(), since: None };
    let rules = RuleSet::builtin().unwrap();
    let done = run(&rules, meta, &["CFA4-editor".to_owned()], &sources, Recorder { store: &store, now: "2026-12-30T00:00:00Z" }).unwrap();
    let of = |rule: &str| done.results.iter().find(|r| r.rule_id == rule).unwrap().outcome.clone();
    let cfa4_assurance::Outcome::Fail { message, .. } = of("CAR-SEC-002") else { panic!("secret") };
    assert!(message.contains("a.py:1") && !message.contains(&token), "{message}");
    assert_eq!(of("CAR-SEC-004").status(), Status::Fail);
    assert_eq!(of("CAR-LIC-003").status(), Status::NotTested);
    let written = std::fs::read_dir(dir.path()).unwrap().filter_map(|e| std::fs::read_to_string(e.unwrap().path()).ok()).any(|t| t.contains(&token));
    assert!(!written, "the value reached the evidence");

    let report = serde_json::json!({ "run": { "started_at": "2026-12-30T00:00:00Z", "results": [
        { "rule_id": "CAR-SEC-001", "scope": "r", "status": "PASS" },
        { "rule_id": "CAR-SEC-002", "scope": "r", "status": "PASS" } ] } });
    let at = |t: &str| chrono::DateTime::parse_from_rfc3339(t).unwrap().to_utc();
    assert!(cfa4_assurance::report::expired(&report, &rules, at("2026-12-30T23:00:00Z")).is_empty());
    assert_eq!(cfa4_assurance::report::expired(&report, &rules, at("2026-12-31T01:00:00Z")), ["CAR-SEC-001 r"]);
}

#[test]
fn the_release_gate_holds_and_no_release_result_is_a_pass() {
    let clone = tempfile::tempdir().unwrap();
    git(clone.path(), &["init", "-q"]);
    std::fs::create_dir_all(clone.path().join("docs/audit")).unwrap();
    std::fs::create_dir_all(clone.path().join("packaging")).unwrap();
    std::fs::write(clone.path().join("packaging/nfpm.yaml"), "arch: arm64\n").unwrap();
    let gate = r#"{"verdict":"HOLD","gates":[{"id":"a","status":"PASS"},{"id":"clean_vm","status":"OPEN"}]}"#;
    std::fs::write(clone.path().join("docs/audit/f9-release-readiness.json"), gate).unwrap();
    git(clone.path(), &["add", "-A"]);
    git(clone.path(), &["commit", "-qm", "x"]);
    let fake = Fake {
        answers: vec![
            ("/releases", 200, r#"[{"tag_name":"v1","draft":false,"assets":[{"name":"a.deb"}]}]"#.into()),
            ("/git/ref/tags/v1", 200, "{}".into()),
            ("/actions/runs", 200, r#"{"workflow_runs":[]}"#.into()),
        ],
        asked: RefCell::default(),
    };
    let dir = tempfile::tempdir().unwrap();
    let store = EvidenceStore::new(dir.path());
    let meta =
        RunMeta { run_id: "r".into(), profile: "release".into(), actor: "t".into(), started_at: "2026-12-30T00:00:00Z".into(), commits: BTreeMap::new() };
    let clones = BTreeMap::from([("CFA4-editor".to_owned(), clone.path().to_path_buf())]);
    let sources = Sources { clones, github: Some(&fake), sarif: BTreeMap::new(), since: None };
    let done = run(&RuleSet::builtin().unwrap(), meta, &["CFA4-editor".to_owned()], &sources, Recorder { store: &store, now: "2026-12-30T00:00:00Z" }).unwrap();
    let of = |rule: &str| done.results.iter().find(|r| r.rule_id == rule).unwrap().outcome.clone();
    let cfa4_assurance::Outcome::Blocked { detail, .. } = of("CAR-REL-001") else { panic!("{:?}", of("CAR-REL-001")) };
    assert!(detail.contains("HOLD") && detail.contains("clean_vm"), "{detail}");
    // A real failure behind the held gate stays visible: the release file has no checksum.
    assert_eq!(of("CAR-REL-002").status(), Status::Fail);
    assert_eq!(of("CAR-PKG-001").status(), Status::Fail);
    assert_eq!(done.release_readiness(), "HOLD");
}

#[test]
fn a_changed_file_checks_only_the_rules_that_depend_on_it() {
    let clone = tempfile::tempdir().unwrap();
    git(clone.path(), &["init", "-q"]);
    std::fs::create_dir_all(clone.path().join(".github/workflows")).unwrap();
    std::fs::write(clone.path().join(".github/workflows/a.yml"), "steps:\n  - uses: actions/checkout@v4\n").unwrap();
    std::fs::write(clone.path().join("notes.md"), "one\n").unwrap();
    let commit = || {
        git(clone.path(), &["add", "-A"]);
        git(clone.path(), &["commit", "-qm", "x"]);
    };
    commit();
    let dir = tempfile::tempdir().unwrap();
    let store = EvidenceStore::new(dir.path());
    let rules = RuleSet::builtin().unwrap();
    let audit = |id: &str, since: Option<Run>| {
        let meta =
            RunMeta { run_id: id.into(), profile: "repo".into(), actor: "t".into(), started_at: "2026-12-30T00:00:00Z".into(), commits: BTreeMap::new() };
        let clones = BTreeMap::from([("CFA4-editor".to_owned(), clone.path().to_path_buf())]);
        let sources = Sources { clones, github: None, sarif: BTreeMap::new(), since };
        run(&rules, meta, &["CFA4-editor".to_owned()], &sources, Recorder { store: &store, now: "2026-12-30T00:00:00Z" }).unwrap()
    };
    let origin = |done: &Run, rule: &str| done.results.iter().find(|r| r.rule_id == rule).unwrap().reused_from.clone();
    let first = audit("first", None);
    std::fs::write(clone.path().join("notes.md"), "two\n").unwrap();
    commit();
    let second = audit("second", Some(first.clone()));
    // the workflows did not change; the documents did
    assert_eq!(origin(&second, "CAR-REPO-002").as_deref(), Some("first"));
    assert_eq!(status(&second, "CAR-REPO-002"), Status::Fail);
    assert_eq!(origin(&second, "CAR-DOC-001"), None);
    // what asks GitHub is never taken over
    assert_eq!(origin(&second, "CAR-REPO-003"), None);
    // a third run still names the run that computed it
    assert_eq!(origin(&audit("third", Some(second.clone())), "CAR-REPO-002").as_deref(), Some("first"));

    // without its evidence the result is computed again
    for entry in std::fs::read_dir(dir.path()).unwrap() {
        std::fs::remove_file(entry.unwrap().path()).unwrap();
    }
    assert_eq!(origin(&audit("fourth", Some(second)), "CAR-REPO-002"), None);

    // the kept report reads back, and its Markdown is the same bytes every time
    let reports = tempfile::tempdir().unwrap();
    cfa4_assurance::schedule::keep(reports.path(), &first).unwrap();
    let back = cfa4_assurance::schedule::load(&cfa4_assurance::schedule::latest(reports.path(), "repo")).unwrap();
    assert_eq!(back, first);
    let value = report::report(&first).unwrap();
    let markdown = cfa4_assurance::report_md::markdown(&value).unwrap();
    assert_eq!(markdown, cfa4_assurance::report_md::markdown(&report::report(&back).unwrap()).unwrap());
    let mut changed = value;
    changed["status"] = "PASS".into();
    assert!(cfa4_assurance::report_md::markdown(&changed).is_err());
}

#[test]
fn text_from_a_repository_cannot_become_markup() {
    use cfa4_assurance::{Outcome, Reason, RunBuilder};
    let rules = RuleSet::builtin().unwrap();
    let meta = RunMeta { run_id: "r".into(), profile: "repo".into(), actor: "t".into(), started_at: "2026-12-30T00:00:00Z".into(), commits: BTreeMap::new() };
    let mut builder = RunBuilder::new(&rules, meta, ["CAR-REPO-002".to_owned()]).unwrap();
    let detail = "![x](file:///etc/passwd) <img src=y>\n| a |".to_owned();
    builder.add("CAR-REPO-002", "CFA4-editor", Outcome::NotTested { reason: Reason::NotRun, detail }, None).unwrap();
    let markdown = cfa4_assurance::report_md::markdown(&report::report(&builder.finish().unwrap()).unwrap()).unwrap();
    assert!(markdown.contains(r"\!\[x\]") && markdown.contains(r"\<img") && !markdown.contains(" <img"), "{markdown}");
}
