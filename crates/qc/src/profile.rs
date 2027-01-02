//! QC profiles: which checks run, which of them are mandatory, and the bounds that turn a measured
//! value into PASS, WARN or FAIL.
//!
//! A profile is a small, versioned TOML file. There is no global loudness or picture threshold:
//! every bound comes from the profile chosen for the export's purpose, and the report records the
//! profile's id, version and SHA-256 next to every result.
//!
//! ```toml
//! schema = "cfa4-qc-profile/1"
//! id = "delivery-web"
//! version = 1
//! title = "Web delivery"
//! human_review = "mandatory"
//!
//! [checks."audio.loudness"]
//! requirement = "mandatory"
//! pass = { min = -15.0, max = -13.0 }    # inside: PASS
//! accept = { min = -16.0, max = -12.0 }  # inside but outside `pass`: WARN; outside: FAIL
//! ```

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::catalog::{self, Measure};
use crate::target::{StreamPolicy, Target, Tolerance};
use crate::{Error, hash};

/// Schema id of the original profile files (`[checks]` only).
pub const PROFILE_SCHEMA: &str = "cfa4-qc-profile/1";
/// Schema id of profiles that may also carry `[target]` and `[tolerance]` (format requirements).
pub const PROFILE_SCHEMA_V2: &str = "cfa4-qc-profile/2";
/// Largest profile file read (a hostile or corrupted file cannot use unbounded memory).
pub const MAX_PROFILE_BYTES: usize = 64 * 1024;
/// Longest profile id.
pub const MAX_ID_LEN: usize = 64;

/// The profiles CFA4 ships, as (id, TOML source).
pub const BUILTIN: &[(&str, &str)] = &[
    ("delivery-web", include_str!("../profiles/delivery-web.toml")),
    ("broadcast-ebu-r128", include_str!("../profiles/broadcast-ebu-r128.toml")),
    ("archive-ffv1-mkv", include_str!("../profiles/archive-ffv1-mkv.toml")),
    ("archive-prores-mov", include_str!("../profiles/archive-prores-mov.toml")),
    ("mezzanine", include_str!("../profiles/mezzanine.toml")),
    ("custom-blank", include_str!("../profiles/custom-blank.toml")),
    ("uwa-012-1-programme-4k", include_str!("../profiles/uwa-012-1-programme-4k.toml")),
    ("uwa-012-1-programme-8k", include_str!("../profiles/uwa-012-1-programme-8k.toml")),
    ("uwa-012-3-avs2-4k", include_str!("../profiles/uwa-012-3-avs2-4k.toml")),
    ("uwa-012-3-avs3-8k", include_str!("../profiles/uwa-012-3-avs3-8k.toml")),
    ("uwa-008-4k-edited-exchange", include_str!("../profiles/uwa-008-4k-edited-exchange.toml")),
    ("uwa-008-4k-compressed-exchange", include_str!("../profiles/uwa-008-4k-compressed-exchange.toml")),
];

/// Whether a check (or the human review) must have a result for the QC to pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Requirement {
    #[default]
    Mandatory,
    Optional,
}

/// A closed range; a missing side is unbounded.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bounds {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
}

impl Bounds {
    pub fn contains(&self, v: f64) -> bool {
        v.is_finite() && self.min.is_none_or(|m| v >= m) && self.max.is_none_or(|m| v <= m)
    }

    /// `self` lies inside `outer`.
    pub(crate) fn within(&self, outer: &Bounds) -> bool {
        let lo = match (self.min, outer.min) {
            (_, None) => true,
            (Some(a), Some(b)) => a >= b,
            (None, Some(_)) => false,
        };
        let hi = match (self.max, outer.max) {
            (_, None) => true,
            (Some(a), Some(b)) => a <= b,
            (None, Some(_)) => false,
        };
        lo && hi
    }

    pub(crate) fn validate(&self) -> Result<(), &'static str> {
        if self.min.is_some_and(|v| !v.is_finite()) || self.max.is_some_and(|v| !v.is_finite()) {
            return Err("bounds must be finite numbers");
        }
        if let (Some(a), Some(b)) = (self.min, self.max)
            && a > b
        {
            return Err("min is greater than max");
        }
        Ok(())
    }
}

/// One check in a profile.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CheckSpec {
    #[serde(default)]
    pub requirement: Requirement,
    /// Values inside are PASS. Required for checks that measure a value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pass: Option<Bounds>,
    /// Values inside but outside `pass` are WARN, outside FAIL. Without it, outside `pass` is FAIL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub accept: Option<Bounds>,
}

/// What the requirements of a profile rest on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis<'a> {
    /// CFA4's own default values: a PASS says the file meets them, nothing about compliance with
    /// any platform or standard, whatever the profile is called.
    Cfa4Default,
    /// Values taken from `source`, as it read on `checked` (`YYYY-MM-DD`).
    Sourced { source: &'a str, checked: &'a str },
}

/// A parsed, validated profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QcProfile {
    pub schema: String,
    pub id: String,
    pub version: u32,
    pub title: String,
    #[serde(default)]
    pub description: String,
    /// Whether the guided human review must be filled in before the QC can pass.
    #[serde(default)]
    pub human_review: Requirement,
    #[serde(default)]
    pub checks: BTreeMap<String, CheckSpec>,
    /// Format requirements (`cfa4-qc-profile/2`): turned into check rows when the profile loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Target>,
    /// Tolerances (`cfa4-qc-profile/2`): turned into check rows when the profile loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tolerance: Option<Tolerance>,
    /// SHA-256 of the TOML source this profile was read from.
    #[serde(skip)]
    pub sha256: String,
}

/// What a report says about the profile it used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProfileRef {
    pub id: String,
    pub version: u32,
    pub sha256: String,
}

fn check_id(s: &str) -> Result<(), Error> {
    let ok = !s.is_empty() && s.len() <= MAX_ID_LEN && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'.');
    if ok { Ok(()) } else { Err(Error::InvalidProfile(format!("invalid id `{}`", s.chars().take(MAX_ID_LEN).collect::<String>()))) }
}

impl QcProfile {
    /// Parse and validate a profile file.
    pub fn from_toml(text: &str) -> Result<QcProfile, Error> {
        if text.len() > MAX_PROFILE_BYTES {
            return Err(Error::InvalidProfile(format!("larger than {MAX_PROFILE_BYTES} bytes")));
        }
        let mut p: QcProfile = toml::from_str(text).map_err(|e| Error::InvalidProfile(e.to_string()))?;
        p.sha256 = hash::sha256_hex(text.as_bytes());
        p.normalize()?;
        p.validate()?;
        Ok(p)
    }

    /// A built-in profile by id.
    pub fn builtin(id: &str) -> Result<QcProfile, Error> {
        let (_, text) = BUILTIN.iter().find(|(i, _)| *i == id).ok_or_else(|| Error::UnknownProfile(id.chars().take(MAX_ID_LEN).collect()))?;
        QcProfile::from_toml(text)
    }

    /// Where the requirements come from, see [`Basis`].
    pub fn basis(&self) -> Basis<'_> {
        match self.target.as_ref().map(|t| (t.source.as_deref(), t.checked.as_deref())) {
            Some((Some(source), Some(checked))) => Basis::Sourced { source, checked },
            _ => Basis::Cfa4Default,
        }
    }

    /// Turns `[target]` and `[tolerance]` into the check rows the evaluator reads. A row that the
    /// profile also writes by hand is an error: one place says what a check demands.
    fn normalize(&mut self) -> Result<(), Error> {
        let v2 = self.schema == PROFILE_SCHEMA_V2;
        if !v2 {
            if self.target.is_some() || self.tolerance.is_some() {
                return Err(Error::InvalidProfile(format!("`[target]` and `[tolerance]` need schema `{PROFILE_SCHEMA_V2}`")));
            }
            return Ok(());
        }
        let mut rows: Vec<(&'static str, CheckSpec)> = Vec::new();
        let row = |requirement, pass: Option<Bounds>, accept: Option<Bounds>| CheckSpec { requirement, pass, accept };
        let sym = |v: f64| Bounds { min: Some(-v), max: Some(v) };
        if let Some(t) = &self.target {
            t.validate()?;
            if t.container.is_some() {
                rows.push(("probe.container", row(Requirement::Mandatory, None, None)));
            }
            if let Some(v) = &t.video {
                rows.push(("probe.videoFormat", row(Requirement::Mandatory, None, None)));
                if v.color.is_some() {
                    rows.push(("probe.colorTarget", row(Requirement::Mandatory, None, None)));
                }
            }
            if t.audio.is_some() {
                rows.push(("probe.audioFormat", row(Requirement::Mandatory, None, None)));
            }
            if let Some(l) = &t.loudness {
                if let Some(max) = l.true_peak_max {
                    rows.push(("audio.truePeak", row(Requirement::Mandatory, Some(Bounds { min: None, max: Some(max) }), None)));
                }
                if let Some(i) = &l.integrated {
                    rows.push(("audio.loudness", row(Requirement::Mandatory, Some(i.pass), i.accept)));
                }
            }
        }
        if let Some(t) = &self.tolerance {
            t.validate()?;
            if t.decode_errors == Some(0) {
                rows.push(("integrity.decode", row(Requirement::Mandatory, None, None)));
            }
            if let Some(n) = t.frame_count {
                rows.push(("integrity.frameCount", row(Requirement::Mandatory, Some(sym(f64::from(n))), None)));
            }
            for (id, ms) in [("integrity.duration", &t.duration_ms), ("integrity.avOffset", &t.av_offset_ms)] {
                if let Some(ms) = ms {
                    rows.push((id, row(Requirement::Mandatory, Some(sym(ms.pass)), ms.accept.map(sym))));
                }
            }
            match t.unexpected_streams {
                Some(StreamPolicy::Fail) => rows.push(("integrity.streams", row(Requirement::Mandatory, None, None))),
                Some(StreamPolicy::Warn) => rows.push(("integrity.streams", row(Requirement::Optional, None, None))),
                Some(StreamPolicy::Ignore) | None => {}
            }
        }
        for (id, spec) in rows {
            if self.checks.insert(id.to_string(), spec).is_some() {
                return Err(Error::InvalidProfile(format!("check `{id}`: set by `[target]` or `[tolerance]`; remove its `[checks]` row")));
            }
        }
        Ok(())
    }

    pub fn validate(&self) -> Result<(), Error> {
        if self.schema != PROFILE_SCHEMA && self.schema != PROFILE_SCHEMA_V2 {
            return Err(Error::InvalidProfile(format!("schema must be `{PROFILE_SCHEMA}` or `{PROFILE_SCHEMA_V2}`")));
        }
        check_id(&self.id)?;
        if self.version == 0 {
            return Err(Error::InvalidProfile("version starts at 1".into()));
        }
        if self.checks.is_empty() {
            return Err(Error::InvalidProfile("no checks".into()));
        }
        for (id, spec) in &self.checks {
            let bad = |why: &str| Error::InvalidProfile(format!("check `{id}`: {why}"));
            let info = catalog::check(id).ok_or_else(|| bad("unknown check id"))?;
            if matches!(id.as_str(), "probe.container" | "probe.videoFormat" | "probe.colorTarget" | "probe.audioFormat") && self.target.is_none() {
                return Err(bad("needs a `[target]` section (schema `cfa4-qc-profile/2`)"));
            }
            for b in [&spec.pass, &spec.accept].into_iter().flatten() {
                b.validate().map_err(bad)?;
            }
            match info.measure {
                Measure::Value => {
                    let Some(pass) = &spec.pass else { return Err(bad("needs `pass` bounds")) };
                    if spec.accept.as_ref().is_some_and(|a| !pass.within(a)) {
                        return Err(bad("`pass` must lie inside `accept`"));
                    }
                }
                Measure::Findings => {
                    if spec.pass.is_some() || spec.accept.is_some() {
                        return Err(bad("this check reports findings, not a value: no bounds"));
                    }
                }
            }
        }
        Ok(())
    }

    pub fn reference(&self) -> ProfileRef {
        ProfileRef { id: self.id.clone(), version: self.version, sha256: self.sha256.clone() }
    }

    /// The mandatory checks, in catalogue order.
    pub fn mandatory(&self) -> impl Iterator<Item = &str> {
        catalog::CHECKS.iter().map(|c| c.id).filter(|id| self.checks.get(*id).is_some_and(|s| s.requirement == Requirement::Mandatory))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL: &str = r#"
schema = "cfa4-qc-profile/1"
id = "t"
version = 1
title = "Test"
[checks."audio.loudness"]
pass = { min = -15.0, max = -13.0 }
accept = { min = -16.0, max = -12.0 }
[checks."integrity.decode"]
requirement = "optional"
"#;

    #[test]
    fn builtins_parse() {
        for (id, _) in BUILTIN {
            let p = QcProfile::builtin(id).unwrap();
            assert_eq!(&p.id, id);
            assert_eq!(p.sha256.len(), 64);
        }
    }

    #[test]
    fn minimal_parses_with_defaults() {
        let p = QcProfile::from_toml(MINIMAL).unwrap();
        assert_eq!(p.human_review, Requirement::Mandatory);
        assert_eq!(p.mandatory().collect::<Vec<_>>(), ["audio.loudness"]);
    }

    fn rejects(text: &str, what: &str) {
        match QcProfile::from_toml(text) {
            Err(Error::InvalidProfile(m)) => assert!(m.contains(what), "{m}"),
            other => panic!("expected an error with `{what}`, got {other:?}"),
        }
    }

    #[test]
    fn rejects_bad_profiles() {
        rejects(&MINIMAL.replace("audio.loudness", "audio.loudnes"), "unknown check id");
        rejects(&MINIMAL.replace("cfa4-qc-profile/1", "cfa4-qc-profile/9"), "schema");
        rejects(&format!("{MINIMAL}[target.container]\nallow = [\"Matroska\"]\n"), "need schema");
        rejects(&MINIMAL.replace("[checks.\"integrity.decode\"]", "[checks.\"probe.container\"]"), "needs a `[target]`");
        rejects(&MINIMAL.replace("version = 1", "version = 0"), "version");
        rejects(&MINIMAL.replace("id = \"t\"", "id = \"Bad Id\""), "invalid id");
        rejects(&MINIMAL.replace("accept = { min = -16.0, max = -12.0 }", "accept = { min = -14.0, max = -12.0 }"), "inside");
        rejects(&MINIMAL.replace("pass = { min = -15.0, max = -13.0 }", "pass = { min = -13.0, max = -15.0 }"), "greater");
        rejects(&MINIMAL.replace("pass = { min = -15.0, max = -13.0 }\n", ""), "needs `pass`");
        rejects(&format!("{MINIMAL}pass = {{ max = 1.0 }}\n"), "no bounds");
        rejects(&MINIMAL.replace("title", "titel"), "unknown field");
        rejects(&"#".repeat(MAX_PROFILE_BYTES + 1), "larger");
        rejects("not toml at all ===", "");
    }

    const V2: &str = r#"
schema = "cfa4-qc-profile/2"
id = "t2"
version = 1
title = "Test v2"
[target.container]
allow = ["Matroska"]
[target.video]
codec = ["FFV1"]
bit_depth = { pass = { min = 10 }, accept = { min = 8 } }
chroma = { pass = ["4:2:2", "4:4:4"], accept = ["4:2:0"] }
color = { transfer = ["bt709"] }
[target.audio]
codec = ["PCM"]
[target.loudness]
true_peak_max = -1.0
integrated = { pass = { min = -24.0, max = -22.0 } }
[tolerance]
decode_errors = 0
frame_count = 0
duration_ms = { pass = 42, accept = 84 }
av_offset_ms = { pass = 42 }
unexpected_streams = "warn"
"#;

    #[test]
    fn v2_target_and_tolerance_become_check_rows() {
        let p = QcProfile::from_toml(V2).unwrap();
        for id in ["probe.container", "probe.videoFormat", "probe.colorTarget", "probe.audioFormat", "integrity.decode"] {
            assert_eq!(p.checks[id].requirement, Requirement::Mandatory, "{id}");
        }
        assert_eq!(p.checks["integrity.streams"].requirement, Requirement::Optional);
        assert_eq!(p.checks["audio.truePeak"].pass, Some(Bounds { min: None, max: Some(-1.0) }));
        assert_eq!(p.checks["integrity.duration"].pass, Some(Bounds { min: Some(-42.0), max: Some(42.0) }));
        assert_eq!(p.checks["integrity.duration"].accept, Some(Bounds { min: Some(-84.0), max: Some(84.0) }));
        assert_eq!(p.checks["integrity.frameCount"].pass, Some(Bounds { min: Some(0.0), max: Some(0.0) }));
        assert!(p.checks["integrity.avOffset"].accept.is_none());
    }

    #[test]
    fn v2_rejects_bad_profiles() {
        rejects(&V2.replace("[tolerance]", "[checks.\"integrity.decode\"]\n[tolerance]"), "remove its `[checks]` row");
        rejects(&V2.replace("decode_errors = 0", "decode_errors = 3"), "only 0");
        rejects(&V2.replace("accept = { min = 8 }", "accept = { min = 12 }"), "inside");
        rejects(&V2.replace("\"4:2:2\"", "\"4:2:9\""), "chroma");
        rejects(&V2.replace("[target.audio]", "[target.audoi]"), "unknown field");
        rejects(&V2.replace("unexpected_streams = \"warn\"", "unexpected_streams = \"maybe\""), "unknown variant");
        rejects(&V2.replace("[target.container]\nallow = [\"Matroska\"]", "[target.container]\nallow = []"), "no container");
    }

    #[test]
    fn v1_profiles_are_unchanged() {
        for id in ["delivery-web", "broadcast-ebu-r128"] {
            let p = QcProfile::builtin(id).unwrap();
            assert_eq!(p.schema, PROFILE_SCHEMA);
            assert!(p.target.is_none() && p.tolerance.is_none());
        }
    }

    #[test]
    fn uwa_profiles_carry_their_parameters() {
        let get = |id: &str| QcProfile::builtin(id).unwrap();
        for (id, _) in BUILTIN.iter().filter(|(id, _)| id.starts_with("uwa-")) {
            let p = get(id);
            assert_eq!(p.schema, PROFILE_SCHEMA_V2, "{id}");
            // the title says what is checked, never that anything is certified or compliant
            let text = format!("{} {}", p.title, p.description).to_ascii_lowercase();
            assert!(!text.contains("certified") && !text.contains("compliant"), "{id}");
            assert!(p.checks["probe.videoFormat"].requirement == Requirement::Mandatory, "{id}");
        }
        let v = get("uwa-012-1-programme-4k");
        assert_eq!(v.checks["audio.truePeak"].pass, Some(Bounds { min: None, max: Some(-2.0) }));
        assert_eq!(v.checks["audio.loudness"].pass, Some(Bounds { min: Some(-26.0), max: Some(-22.0) }));
        assert_eq!(v.checks["integrity.avOffset"].pass, Some(Bounds { min: Some(-20.0), max: Some(20.0) }));
        assert_eq!(v.checks["integrity.avOffset"].accept, Some(Bounds { min: Some(-60.0), max: Some(60.0) }));
        let t = get("uwa-012-1-programme-8k").target.unwrap().video.unwrap();
        assert_eq!(t.width.unwrap().pass, Bounds { min: Some(7680.0), max: Some(7680.0) });
        let a = get("uwa-012-3-avs2-4k").target.unwrap().video.unwrap();
        assert_eq!(a.chroma.unwrap().pass, ["4:2:0"]);
        assert_eq!(a.height.unwrap().pass, Bounds { min: Some(2160.0), max: Some(2160.0) });
        let x = get("uwa-012-3-avs3-8k").target.unwrap().video.unwrap();
        assert_eq!(x.height.unwrap().pass, Bounds { min: Some(4320.0), max: Some(4320.0) });
        let c = get("uwa-008-4k-edited-exchange").target.unwrap().container.unwrap();
        assert!(c.allow.iter().any(|l| l == "MXF"));
    }

    #[test]
    fn bounds() {
        let b = Bounds { min: Some(-1.0), max: None };
        assert!(b.contains(-1.0) && b.contains(1e9) && !b.contains(-1.5) && !b.contains(f64::NAN));
    }
}
