//! `PKG.QC.*` and `PKG.VER.*` (PV-2): the QC report the package carries must be a valid
//! `cfa4-qc-report`, made for exactly the master file in the package (SHA-256 and size), with a
//! verdict that allows delivery, a supported schema and the QC profile the package profile asks for.
//!
//! The report is read with `cfa4_qc::QcReport::from_json`, which refuses a report whose verdict
//! does not match its results, so a hand-edited report cannot vouch for a file.

use std::sync::atomic::AtomicBool;

use cfa4_qc::report::READ_SCHEMAS;
use cfa4_qc::{QcReport, Verdict};
use serde_json::Value;

use crate::profile::{Algorithm, QcSpec};
use crate::rules::*;
use crate::walk::Walk;
use crate::{Finding, Location, Status, ValidationControl, ValidationRequest, glob, hashing};

pub(crate) enum Report {
    /// The profile asks for no QC evidence.
    NotRequired,
    Missing,
    /// More than one file matches the report pattern: which one counts is not decided here.
    Ambiguous(Vec<String>),
    Unreadable {
        path: String,
        why: String,
    },
    Found {
        path: String,
        schema: Option<String>,
        parsed: Result<Box<QcReport>, String>,
    },
}

pub(crate) struct QcState(Report);

fn loc(path: &str) -> Location {
    Location::file(path)
}

pub(crate) fn load(req: &ValidationRequest, w: &Walk) -> QcState {
    let Some(spec) = &req.profile.qc else { return QcState(Report::NotRequired) };
    let hits: Vec<&crate::walk::Entry> = w.files.iter().filter(|e| glob::matches(&spec.report, &e.path)).collect();
    let entry = match hits.as_slice() {
        [] => return QcState(Report::Missing),
        [one] => *one,
        many => return QcState(Report::Ambiguous(many.iter().map(|e| e.path.clone()).collect())),
    };
    if entry.size > req.limits.max_report_bytes {
        return QcState(Report::Unreadable { path: entry.path.clone(), why: format!("larger than {} bytes", req.limits.max_report_bytes) });
    }
    let text =
        match std::fs::read(req.root.join(&entry.path)).map_err(|e| e.to_string()).and_then(|b| String::from_utf8(b).map_err(|_| "not UTF-8".to_string())) {
            Ok(t) => t,
            Err(why) => return QcState(Report::Unreadable { path: entry.path.clone(), why }),
        };
    let schema = serde_json::from_str::<Value>(&text).ok().and_then(|v| v.get("schema").and_then(Value::as_str).map(str::to_string));
    let parsed = QcReport::from_json(&text).map(Box::new).map_err(|e| e.to_string());
    QcState(Report::Found { path: entry.path.clone(), schema, parsed })
}

fn base_name(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

pub(crate) fn check(rule: &str, req: &ValidationRequest, w: &Walk, st: &QcState, control: &ValidationControl, push: &mut dyn FnMut(Finding)) {
    let Some(spec) = &req.profile.qc else {
        push(Finding::new(rule, Status::NotApplicable, "the profile asks for no QC report"));
        return;
    };
    let unchecked = |why: &str| Finding::new(rule, Status::Unchecked, why.to_string());
    match (&st.0, rule) {
        (Report::NotRequired, _) => push(Finding::new(rule, Status::NotApplicable, "the profile asks for no QC report")),
        // --- presence ---
        (Report::Missing, QC_PRESENT) => push(Finding::new(rule, Status::Fail, format!("no QC report ({})", spec.report))),
        (Report::Ambiguous(p), QC_PRESENT) => {
            push(Finding::new(rule, Status::Fail, format!("{} files match {}: exactly one QC report is expected", p.len(), spec.report)).evidence(p.join(", ")))
        }
        (Report::Unreadable { path, why }, QC_PRESENT) => {
            push(Finding::new(rule, Status::Fail, "the QC report cannot be read").at(loc(path)).evidence(why.clone()))
        }
        (Report::Found { path, .. }, QC_PRESENT) => push(Finding::new(rule, Status::Pass, "one QC report").at(loc(path))),
        // --- everything else needs a report that was found ---
        (Report::Missing | Report::Ambiguous(_) | Report::Unreadable { .. }, _) => push(unchecked("there is no single readable QC report to check")),
        (Report::Found { path, schema, .. }, VER_SCHEMA) => match schema {
            Some(s) if READ_SCHEMAS.contains(&s.as_str()) => push(Finding::new(rule, Status::Pass, format!("report schema {s} is supported")).at(loc(path))),
            Some(s) => {
                push(Finding::new(rule, Status::Fail, format!("report schema {s:?} is not supported (known: {})", READ_SCHEMAS.join(", "))).at(loc(path)))
            }
            None => push(Finding::new(rule, Status::Fail, "the report has no schema field (or is not JSON)").at(loc(path))),
        },
        (Report::Found { path, schema, parsed }, QC_VALID) => match (parsed, schema) {
            (Ok(_), _) => push(Finding::new(rule, Status::Pass, "the QC report is well formed and consistent").at(loc(path))),
            (Err(_), Some(s)) if !READ_SCHEMAS.contains(&s.as_str()) => push(unchecked("unsupported schema, see PKG.VER.001").at(loc(path))),
            (Err(e), _) => push(Finding::new(rule, Status::Fail, "the QC report is invalid").at(loc(path)).evidence(e.clone())),
        },
        (Report::Found { path, parsed, .. }, _) => match parsed {
            Err(_) => push(unchecked("the QC report is not valid, see PKG.QC.002").at(loc(path))),
            Ok(r) => match rule {
                QC_VERDICT => verdict(rule, path, r, push),
                VER_PROFILE => version(rule, path, r, spec, push),
                QC_BOUND => bound(rule, req, w, path, r, spec, control, push),
                other => push(Finding::new(other, Status::Unchecked, "rule is not implemented by this validator")),
            },
        },
    }
}

fn verdict(rule: &str, path: &str, r: &QcReport, push: &mut dyn FnMut(Finding)) {
    let (status, msg) = match r.summary.verdict {
        Verdict::Pass => (Status::Pass, "QC verdict PASS"),
        Verdict::Warn => (Status::Warning, "QC verdict WARN: delivery is allowed with the warnings the report lists"),
        Verdict::Fail => (Status::Fail, "QC verdict FAIL"),
        // the QC itself says it cannot vouch for the file
        Verdict::Incomplete => (Status::Fail, "QC verdict INCOMPLETE: a mandatory result is missing, the report cannot vouch for the file"),
    };
    let mut f = Finding::new(rule, status, msg).at(loc(path));
    if !r.summary.reasons.is_empty() {
        f = f.evidence(r.summary.reasons.join("; "));
    }
    push(f);
}

fn version(rule: &str, path: &str, r: &QcReport, spec: &QcSpec, push: &mut dyn FnMut(Finding)) {
    if spec.profile.is_none() && spec.min_profile_version.is_none() {
        push(Finding::new(rule, Status::NotApplicable, "the package profile names no QC profile").at(loc(path)));
        return;
    }
    let id_ok = spec.profile.as_deref().is_none_or(|p| p == r.profile.id);
    let ver_ok = spec.min_profile_version.is_none_or(|v| r.profile.version >= v);
    let evidence = format!(
        "report made with {} v{}; required {} v{}+",
        r.profile.id,
        r.profile.version,
        spec.profile.as_deref().unwrap_or("any"),
        spec.min_profile_version.unwrap_or(0)
    );
    if id_ok && ver_ok {
        push(Finding::new(rule, Status::Pass, "the QC profile and version are as required").at(loc(path)).evidence(evidence));
    } else {
        push(Finding::new(rule, Status::Fail, "the QC report was made with another QC profile or an older version").at(loc(path)).evidence(evidence));
    }
}

#[allow(clippy::too_many_arguments)]
fn bound(
    rule: &str,
    req: &ValidationRequest,
    w: &Walk,
    report_path: &str,
    r: &QcReport,
    spec: &QcSpec,
    control: &ValidationControl,
    push: &mut dyn FnMut(Finding),
) {
    let masters: Vec<&crate::walk::Entry> = w.files.iter().filter(|e| spec.media.iter().any(|p| glob::matches(p, &e.path))).collect();
    if masters.is_empty() {
        push(Finding::new(rule, Status::Fail, format!("no master file ({}) for the QC report to cover", spec.media.join(" | "))).at(loc(report_path)));
        return;
    }
    let cancel: &AtomicBool = &control.cancel;
    let want = r.output.sha256.to_ascii_lowercase();
    for m in masters {
        let finding = if m.size != r.output.bytes {
            Finding::new(rule, Status::Fail, "the QC report was made for another file (size differs)")
                .evidence(format!("report {} bytes, file {} bytes", r.output.bytes, m.size))
        } else {
            match hashing::file_hash(&req.root.join(&m.path), Algorithm::Sha256, cancel) {
                Ok(Some(got)) if got == want => {
                    if base_name(&r.output.path) == base_name(&m.path) {
                        Finding::new(rule, Status::Pass, "the QC report covers this file (SHA-256 and size match)")
                    } else {
                        Finding::new(rule, Status::Warning, "the QC report covers this file (SHA-256 and size match) but under another name")
                            .evidence(format!("report names {}", base_name(&r.output.path)))
                    }
                }
                Ok(Some(got)) => {
                    Finding::new(rule, Status::Fail, "the QC report was made for another file (SHA-256 differs)").evidence(format!("report {want}, file {got}"))
                }
                Ok(None) => {
                    push(Finding::new(rule, Status::Interrupted, "validation cancelled"));
                    return;
                }
                Err(e) => Finding::new(rule, Status::Unchecked, "the master file could not be read").evidence(e.to_string()),
            }
        };
        push(finding.at(loc(&m.path)));
    }
}
