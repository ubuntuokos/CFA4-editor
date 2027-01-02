//! A run: results that cannot be built without what their status needs (plan ch. 4).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{AssuranceError, Evidence, Reason, Rule, RuleSet, Severity, Status, sha256_hex};

/// A result with everything its status requires.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Outcome {
    Pass { evidence: Vec<Evidence> },
    Fail { evidence: Vec<Evidence>, location: String, message: String },
    Blocked { reason: Reason, detail: String },
    NotTested { reason: Reason, detail: String },
    NotApplicable { justification: String },
}

impl Outcome {
    pub fn status(&self) -> Status {
        match self {
            Outcome::Pass { .. } => Status::Pass,
            Outcome::Fail { .. } => Status::Fail,
            Outcome::Blocked { .. } => Status::Blocked,
            Outcome::NotTested { .. } => Status::NotTested,
            Outcome::NotApplicable { .. } => Status::NotApplicable,
        }
    }

    pub fn evidence(&self) -> &[Evidence] {
        match self {
            Outcome::Pass { evidence } | Outcome::Fail { evidence, .. } => evidence,
            _ => &[],
        }
    }

    fn check(&self, rule: &Rule) -> Result<(), AssuranceError> {
        let bad = |why: &str| Err(AssuranceError::BadResult(format!("{}: {why}", rule.id)));
        match self {
            Outcome::Pass { evidence } if !evidence.iter().any(|e| e.level >= rule.required_level) => bad("PASS needs evidence of the required level"),
            Outcome::Fail { evidence, .. } if evidence.is_empty() => bad("FAIL needs evidence"),
            Outcome::NotApplicable { justification } if justification.trim().is_empty() => bad("NOT_APPLICABLE needs a justification"),
            _ => Ok(()),
        }
    }
}

/// One rule's result in one scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultRecord {
    pub rule_id: String,
    pub rule_version: u32,
    pub severity: Severity,
    /// A repository, module or component name; `*` for the whole project.
    pub scope: String,
    /// Stable across runs for the same rule, scope and place; only on `FAIL`.
    pub finding_id: Option<String>,
    /// What the result was computed from (plan 4.3); `None` means it cannot be reused.
    pub fingerprint: Option<String>,
    /// The run that computed this result, when it was taken over unchanged.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reused_from: Option<String>,
    #[serde(flatten)]
    pub outcome: Outcome,
}

/// `F-<rule>-<8 hex>` of the rule, the scope and the place.
pub fn finding_id(rule_id: &str, scope: &str, location: &str) -> String {
    let hash = sha256_hex(format!("{rule_id}\0{scope}\0{location}").as_bytes());
    format!("F-{rule_id}-{}", hash.get(..8).unwrap_or_default())
}

/// What a run was about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunMeta {
    /// UUIDv7.
    pub run_id: String,
    pub profile: String,
    pub actor: String,
    /// RFC 3339 UTC.
    pub started_at: String,
    /// Repository name to the commit SHA that was examined.
    pub commits: BTreeMap<String, String>,
}

/// A finished run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    #[serde(flatten)]
    pub meta: RunMeta,
    pub ruleset_sha256: String,
    pub results: Vec<ResultRecord>,
}

impl Run {
    pub fn status(&self) -> Status {
        Status::aggregate(self.results.iter().map(|r| r.outcome.status()))
    }

    /// `HOLD` unless everything is `PASS` or does not apply. It is never a permission to release.
    pub fn release_readiness(&self) -> &'static str {
        match self.status() {
            Status::Pass => "READY",
            _ => "HOLD",
        }
    }
}

/// Collects the results of the rules selected for a run.
#[derive(Debug)]
pub struct RunBuilder<'a> {
    rules: &'a RuleSet,
    meta: RunMeta,
    selected: BTreeSet<String>,
    results: Vec<ResultRecord>,
}

impl<'a> RunBuilder<'a> {
    /// `selected` rules all get a result; one without a result becomes `NOT_TESTED` (`NOT_RUN`).
    pub fn new(rules: &'a RuleSet, meta: RunMeta, selected: impl IntoIterator<Item = String>) -> Result<Self, AssuranceError> {
        let selected: BTreeSet<String> = selected.into_iter().collect();
        for id in &selected {
            rules.get(id)?;
        }
        Ok(RunBuilder { rules, meta, selected, results: Vec::new() })
    }

    /// A result from a collector. A manual rule cannot get `PASS` or `FAIL` this way (R5.12).
    pub fn add(&mut self, rule_id: &str, scope: &str, outcome: Outcome, fingerprint: Option<String>) -> Result<(), AssuranceError> {
        let rule = self.rules.get(rule_id)?;
        if rule.manual && matches!(outcome.status(), Status::Pass | Status::Fail) {
            return Err(AssuranceError::BadResult(format!("{rule_id}: only a person can judge this rule")));
        }
        if !self.selected.contains(rule_id) {
            return Err(AssuranceError::BadResult(format!("{rule_id} is not part of this run")));
        }
        if self.results.iter().any(|r| r.rule_id == rule_id && r.scope == scope) {
            return Err(AssuranceError::BadResult(format!("{rule_id} already has a result for {scope}")));
        }
        outcome.check(rule)?;
        let finding = match &outcome {
            Outcome::Fail { location, .. } => Some(finding_id(rule_id, scope, location)),
            _ => None,
        };
        self.results.push(ResultRecord {
            rule_id: rule.id.clone(),
            rule_version: rule.version,
            severity: rule.severity,
            scope: scope.to_owned(),
            finding_id: finding,
            fingerprint,
            reused_from: None,
            outcome,
        });
        Ok(())
    }

    /// Take over a result of an earlier run; `origin` is that run.
    pub fn reuse(&mut self, earlier: &ResultRecord, origin: &str) -> Result<(), AssuranceError> {
        self.add(&earlier.rule_id, &earlier.scope, earlier.outcome.clone(), earlier.fingerprint.clone())?;
        if let Some(added) = self.results.last_mut() {
            added.reused_from = Some(earlier.reused_from.clone().unwrap_or_else(|| origin.to_owned()));
        }
        Ok(())
    }

    /// Fill the missing results, apply `BLOCKER = STOP` along the dependencies and order the results.
    pub fn finish(mut self) -> Result<Run, AssuranceError> {
        for id in &self.selected {
            if !self.results.iter().any(|r| &r.rule_id == id) {
                let rule = self.rules.get(id)?;
                self.results.push(ResultRecord {
                    rule_id: rule.id.clone(),
                    rule_version: rule.version,
                    severity: rule.severity,
                    scope: "*".into(),
                    finding_id: None,
                    fingerprint: None,
                    reused_from: None,
                    outcome: Outcome::NotTested { reason: Reason::NotRun, detail: "no collector produced a result".into() },
                });
            }
        }
        // Rules are visited after their dependencies, so a block propagates along the whole chain.
        // A block stays in its scope (repository); the scope `*` stands for all of them.
        let mut stopped: BTreeSet<(&str, String)> = BTreeSet::new();
        for rule in self.rules.order()? {
            for r in self.results.iter_mut().filter(|r| r.rule_id == rule.id) {
                let cause = rule
                    .depends_on
                    .iter()
                    .find(|d| stopped.iter().any(|(id, scope)| *id == d.as_str() && (scope == &r.scope || scope == "*" || r.scope == "*")));
                if let Some(cause) = cause {
                    stopped.insert((&rule.id, r.scope.clone()));
                    // A real failure stays visible; anything else is blocked.
                    if r.outcome.status() != Status::Fail {
                        r.outcome = Outcome::Blocked { reason: Reason::UpstreamBlocker, detail: cause.clone() };
                    }
                } else if rule.severity == Severity::Blocker && matches!(r.outcome.status(), Status::Fail | Status::Blocked) {
                    stopped.insert((&rule.id, r.scope.clone()));
                }
            }
        }
        self.results.sort_by(|a, b| (&a.rule_id, &a.scope).cmp(&(&b.rule_id, &b.scope)));
        Ok(Run { meta: self.meta, ruleset_sha256: self.rules.digest()?, results: self.results })
    }
}
