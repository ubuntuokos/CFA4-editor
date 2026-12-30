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
    let sources = Sources { clones: BTreeMap::from([("CFA4-editor".to_owned(), clone.path().to_path_buf())]), github: Some(&fake), sarif: BTreeMap::new() };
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
    let sources = Sources { clones: BTreeMap::from([("CFA4-private".to_owned(), ".".into())]), github: Some(&fake), sarif: BTreeMap::new() };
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
