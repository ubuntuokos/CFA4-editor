//! The rule registry: JSON files under `config/assurance/rules/`, built into the program.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::{AssuranceError, EvidenceLevel, Severity, sha256_hex};

/// One audit rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rule {
    /// `CAR-<GROUP>-<nnn>`.
    pub id: String,
    pub version: u32,
    pub title: String,
    pub severity: Severity,
    /// The lowest evidence level a `PASS` needs.
    pub required_level: EvidenceLevel,
    /// Where the collector gets its data.
    pub source: String,
    /// A `PASS` older than this is expired: new alerts arrive without a code change (plan 4.3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_age_hours: Option<u32>,
    /// Only a person can judge it (`human_only`, the Qt GUI).
    #[serde(default)]
    pub manual: bool,
    /// Rules whose `BLOCKER` failure makes this one `BLOCKED`.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// The path prefixes whose committed content the result depends on; empty means every file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    schema: String,
    rules: Vec<Rule>,
}

const RULE_SCHEMA: &str = "cfa4-assurance-rules-v1";

macro_rules! rule_file {
    ($name:literal) => {
        ($name, include_str!(concat!("../../../config/assurance/rules/", $name)))
    };
}

/// The rule files that are part of this build.
const BUILTIN: &[(&str, &str)] = &[
    rule_file!("arch.json"),
    rule_file!("mod.json"),
    rule_file!("api.json"),
    rule_file!("int.json"),
    rule_file!("db.json"),
    rule_file!("media.json"),
    rule_file!("ai.json"),
    rule_file!("model.json"),
    rule_file!("gpu.json"),
    rule_file!("perf.json"),
    rule_file!("sec.json"),
    rule_file!("lic.json"),
    rule_file!("test.json"),
    rule_file!("pkg.json"),
    rule_file!("rel.json"),
    rule_file!("repo.json"),
    rule_file!("doc.json"),
    rule_file!("qt.json"),
];

const PROFILES: &[&str] = &[
    include_str!("../../../config/assurance/profiles/static.json"),
    include_str!("../../../config/assurance/profiles/full.json"),
    include_str!("../../../config/assurance/profiles/release.json"),
    include_str!("../../../config/assurance/profiles/repo.json"),
    include_str!("../../../config/assurance/profiles/arch.json"),
    include_str!("../../../config/assurance/profiles/ai-gpu.json"),
    include_str!("../../../config/assurance/profiles/security.json"),
];

/// Which rule groups a run covers.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub schema: String,
    pub id: String,
    pub title: String,
    pub groups: Vec<String>,
}

/// The built-in profiles.
pub fn profiles() -> Result<Vec<Profile>, AssuranceError> {
    PROFILES.iter().map(|text| serde_json::from_str(text).map_err(|e| AssuranceError::BadRule(format!("profile: {e}")))).collect()
}

/// A validated set of rules, ordered by id.
#[derive(Debug, Clone)]
pub struct RuleSet {
    rules: BTreeMap<String, Rule>,
}

fn id_is_valid(id: &str) -> bool {
    let mut parts = id.split('-');
    let (Some("CAR"), Some(group), Some(number), None) = (parts.next(), parts.next(), parts.next(), parts.next()) else {
        return false;
    };
    !group.is_empty() && group.bytes().all(|b| b.is_ascii_uppercase()) && number.len() == 3 && number.bytes().all(|b| b.is_ascii_digit())
}

impl RuleSet {
    /// The rules built into this program.
    pub fn builtin() -> Result<RuleSet, AssuranceError> {
        let mut rules = Vec::new();
        for (name, text) in BUILTIN {
            let file: RuleFile = serde_json::from_str(text).map_err(|e| AssuranceError::BadRule(format!("{name}: {e}")))?;
            if file.schema != RULE_SCHEMA {
                return Err(AssuranceError::BadRule(format!("{name}: unknown schema {}", file.schema)));
            }
            rules.extend(file.rules);
        }
        RuleSet::new(rules)
    }

    /// Check ids, uniqueness, known dependencies and that the dependencies have no cycle.
    pub fn new(list: Vec<Rule>) -> Result<RuleSet, AssuranceError> {
        let mut rules = BTreeMap::new();
        for rule in list {
            if !id_is_valid(&rule.id) || rule.version == 0 || rule.title.is_empty() {
                return Err(AssuranceError::BadRule(format!("invalid rule {}", rule.id)));
            }
            let id = rule.id.clone();
            if rules.insert(id.clone(), rule).is_some() {
                return Err(AssuranceError::BadRule(format!("duplicate rule {id}")));
            }
        }
        let set = RuleSet { rules };
        set.order()?;
        Ok(set)
    }

    /// The rules so that every rule comes after the ones it depends on (no recursion).
    pub fn order(&self) -> Result<Vec<&Rule>, AssuranceError> {
        let mut done = BTreeSet::new();
        let mut out = Vec::with_capacity(self.rules.len());
        while out.len() < self.rules.len() {
            let before = out.len();
            for rule in self.rules.values() {
                if done.contains(rule.id.as_str()) {
                    continue;
                }
                if let Some(missing) = rule.depends_on.iter().find(|d| !self.rules.contains_key(*d)) {
                    return Err(AssuranceError::BadRule(format!("{} depends on unknown rule {missing}", rule.id)));
                }
                if rule.depends_on.iter().all(|d| done.contains(d.as_str())) {
                    done.insert(rule.id.as_str());
                    out.push(rule);
                }
            }
            if out.len() == before {
                return Err(AssuranceError::BadRule("the rule dependencies contain a cycle".into()));
            }
        }
        Ok(out)
    }

    pub fn get(&self, id: &str) -> Result<&Rule, AssuranceError> {
        self.rules.get(id).ok_or_else(|| AssuranceError::UnknownRule(id.to_owned()))
    }

    /// The ids of the rules in a profile's groups.
    pub fn selected(&self, profile_id: &str) -> Result<Vec<String>, AssuranceError> {
        let profile = profiles()?.into_iter().find(|p| p.id == profile_id).ok_or_else(|| AssuranceError::BadRule(format!("unknown profile {profile_id}")))?;
        Ok(self.rules.keys().filter(|id| id.split('-').nth(1).is_some_and(|g| profile.groups.iter().any(|p| p == g))).cloned().collect())
    }

    pub fn iter(&self) -> impl Iterator<Item = &Rule> {
        self.rules.values()
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    /// SHA-256 of the canonical form of all rules: the rule-set version a report names.
    pub fn digest(&self) -> Result<String, AssuranceError> {
        let list: Vec<&Rule> = self.rules.values().collect();
        let value = serde_json::to_value(list).map_err(|e| AssuranceError::BadRule(e.to_string()))?;
        Ok(sha256_hex(&cfa4_audit::canonical_bytes(&value)?))
    }
}
