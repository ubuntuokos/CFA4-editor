//! The report (`cfa4-pkg-report/1`) and the package verdict, kept apart from the findings.

use serde::{Deserialize, Serialize};

use crate::profile::PackageProfile;
use crate::{Finding, Status};

pub const SCHEMA: &str = "cfa4-pkg-report/1";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    /// Every required rule of the profile is `Pass`, `Warning` or `NotApplicable`.
    Pass,
    /// A required rule failed.
    Fail,
    /// No required rule failed, but one was `Skipped` or `Unchecked` (or has no finding at all).
    Incomplete,
    /// The validation was cancelled.
    Interrupted,
}

impl Verdict {
    /// Optional rules never change the verdict; a required rule without a finding is `Unchecked`.
    pub fn of(profile: &PackageProfile, findings: &[Finding]) -> Verdict {
        if findings.iter().any(|f| f.status == Status::Interrupted) {
            return Verdict::Interrupted;
        }
        let (mut fail, mut incomplete) = (false, false);
        for pr in profile.rules.iter().filter(|r| r.required) {
            match findings.iter().filter(|f| f.rule == pr.rule).map(|f| f.status).max() {
                Some(Status::Fail) => fail = true,
                Some(Status::Pass | Status::NotApplicable | Status::Warning) => {}
                Some(Status::Skipped | Status::Unchecked | Status::Interrupted) | None => incomplete = true,
            }
        }
        if fail {
            Verdict::Fail
        } else if incomplete {
            Verdict::Incomplete
        } else {
            Verdict::Pass
        }
    }
}

/// The result a person or a script acts on (`cfa4-cli pkg validate` exit code, D4 of the plan).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Overall {
    /// Verdict `PASS` and no warning.
    Pass,
    /// Verdict `PASS`, but at least one finding is a warning.
    Warn,
    /// Anything else: a failed rule, an incomplete or interrupted validation. A package that was
    /// not fully checked is never reported as delivered, so the default is the strict one.
    #[default]
    Fail,
}

impl Overall {
    pub fn of(verdict: Verdict, counts: &Counts) -> Overall {
        match verdict {
            Verdict::Pass if counts.warning == 0 => Overall::Pass,
            Verdict::Pass => Overall::Warn,
            Verdict::Fail | Verdict::Incomplete | Verdict::Interrupted => Overall::Fail,
        }
    }
    /// Exit code of the command line: 0 PASS, 1 WARN, 2 FAIL.
    pub fn exit_code(self) -> i32 {
        match self {
            Overall::Pass => 0,
            Overall::Warn => 1,
            Overall::Fail => 2,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Counts {
    pub pass: usize,
    pub fail: usize,
    pub warning: usize,
    pub skipped: usize,
    pub unchecked: usize,
    pub not_applicable: usize,
    pub interrupted: usize,
}

impl Counts {
    pub fn of(findings: &[Finding]) -> Counts {
        let mut c = Counts::default();
        for f in findings {
            *match f.status {
                Status::Pass => &mut c.pass,
                Status::Fail => &mut c.fail,
                Status::Warning => &mut c.warning,
                Status::Skipped => &mut c.skipped,
                Status::Unchecked => &mut c.unchecked,
                Status::NotApplicable => &mut c.not_applicable,
                Status::Interrupted => &mut c.interrupted,
            } += 1;
        }
        c
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileInfo {
    pub id: String,
    pub version: u32,
    pub title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidationReport {
    pub schema: String,
    pub verdict: Verdict,
    /// PASS, WARN or FAIL (see [`Overall`]).
    #[serde(default)]
    pub overall: Overall,
    pub profile: ProfileInfo,
    /// The package root as given.
    pub root: String,
    pub files: usize,
    /// SHA-256 of the manifest file: the manifest lists the hash of every file, so this one value
    /// identifies the content of the package (owner decision 2026-12-24). `None`: the profile has no
    /// manifest, the manifest is missing, too large or could not be read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest_sha256: Option<String>,
    pub counts: Counts,
    pub findings: Vec<Finding>,
}

impl ValidationReport {
    /// A short text for a person: the result, the profile, the counts, then every finding that is
    /// not a pass.
    pub fn summary(&self) -> String {
        let c = &self.counts;
        let mut t = format!(
            "{:?}: {} v{} ({}) — {} file(s), {} pass, {} fail, {} warning, {} unchecked, {} not applicable\n",
            self.overall, self.profile.id, self.profile.version, self.root, self.files, c.pass, c.fail, c.warning, c.unchecked, c.not_applicable
        );
        for f in self.findings.iter().filter(|f| !matches!(f.status, Status::Pass | Status::NotApplicable)) {
            t.push_str(&format!("  {:?} {} {}\n", f.status, f.rule, f.message));
        }
        t
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}
