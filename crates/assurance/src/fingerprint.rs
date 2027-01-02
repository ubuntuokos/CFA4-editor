//! What a result was computed from (plan 4.3). A rule whose collector reads only committed files
//! of clones has a fingerprint: while it is unchanged, the earlier result is taken over. A rule
//! that asks GitHub, a person or a machine has none and is always checked again.

use crate::repo::Clone;
use crate::{EvidenceStore, Outcome, ResultRecord, Rule, sha256_hex};

/// The rules whose collectors read nothing but clones.
const LOCAL: &[&str] = &[
    "CAR-AI-002",
    "CAR-API-002",
    "CAR-DB-001",
    "CAR-DB-002",
    "CAR-DB-003",
    "CAR-DOC-001",
    "CAR-DOC-002",
    "CAR-DOC-003",
    "CAR-GPU-001",
    "CAR-LIC-003",
    "CAR-MEDIA-001",
    "CAR-MEDIA-002",
    "CAR-MOD-001",
    "CAR-MOD-002",
    "CAR-MODEL-001",
    "CAR-MODEL-002",
    "CAR-PERF-002",
    "CAR-PKG-001",
    "CAR-PKG-002",
    "CAR-QT-001",
    "CAR-REL-001",
    "CAR-REPO-002",
    "CAR-REPO-004",
    "CAR-REPO-007",
    "CAR-SEC-002",
    "CAR-SEC-004",
    "CAR-TEST-003",
];

/// The code and the lists a result depends on: a changed collector never reuses an old result.
const ENGINE: &[&str] = &[
    include_str!("collect/mod.rs"),
    include_str!("collect/ai.rs"),
    include_str!("collect/database.rs"),
    include_str!("collect/hardware.rs"),
    include_str!("collect/interfaces.rs"),
    include_str!("collect/license.rs"),
    include_str!("collect/media.rs"),
    include_str!("collect/models.rs"),
    include_str!("collect/modules.rs"),
    include_str!("collect/packaging.rs"),
    include_str!("collect/qt.rs"),
    include_str!("collect/release.rs"),
    include_str!("collect/repro.rs"),
    include_str!("collect/security.rs"),
    include_str!("collect/testing.rs"),
    include_str!("redact.rs"),
    include_str!("repo.rs"),
    include_str!("repo_audit.rs"),
    include_str!("../../../config/assurance/repos.json"),
];

/// `None` when the result cannot be reused. `other` is the second clone the rule compares with.
pub fn of(rule: &Rule, scope: &str, clone: Option<&Clone>, others: &[Option<&Clone>]) -> Option<String> {
    if !LOCAL.contains(&rule.id.as_str()) {
        return None;
    }
    let clone = clone?;
    let mut text = format!("{}\0{}\0{scope}\0", rule.id, rule.version);
    for part in ENGINE {
        text.push_str(&sha256_hex(part.as_bytes()));
    }
    // without `inputs` the whole tree counts
    let covered = |path: &str| rule.inputs.is_empty() || rule.inputs.iter().any(|p| path.starts_with(p.as_str()));
    for (path, id) in clone.objects().filter(|(path, _)| covered(path)) {
        text.push_str(&format!("\0{path} {id}"));
    }
    for other in others {
        match other {
            Some(c) => {
                for (path, id) in c.objects() {
                    text.push_str(&format!("\0{path} {id}"));
                }
            }
            None => text.push_str("\0-"),
        }
    }
    Some(sha256_hex(text.as_bytes()))
}

/// The earlier result that still holds: a `PASS` or `FAIL` of the same fingerprint whose evidence
/// is still in the store.
pub fn reusable<'a>(earlier: &'a [ResultRecord], rule: &Rule, scope: &str, fingerprint: Option<&str>, store: &EvidenceStore) -> Option<&'a ResultRecord> {
    let wanted = fingerprint?;
    earlier.iter().find(|r| {
        r.rule_id == rule.id
            && r.scope == scope
            && r.fingerprint.as_deref() == Some(wanted)
            && matches!(r.outcome, Outcome::Pass { .. } | Outcome::Fail { .. })
            && r.outcome.evidence().iter().all(|e| store.read(&e.sha256).is_ok())
    })
}
