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
    pub profile: ProfileInfo,
    /// The package root as given.
    pub root: String,
    pub files: usize,
    pub counts: Counts,
    pub findings: Vec<Finding>,
}

impl ValidationReport {
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}
