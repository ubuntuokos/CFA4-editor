//! CAR-GPU-* and CAR-PERF-*: what needs the reference machine stays `NOT_TESTED`.

use super::{Recorder, blocked, not_applicable, not_tested};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

const DEFERRED: &str = "docs/development/deferred-physical-tests.md";

/// CAR-GPU-001: whether each NVIDIA path has a vendor neutral or CPU twin is judged by a person.
pub fn vendor_neutral(clone: &Clone) -> Result<Outcome, AssuranceError> {
    let Some(found) = clone.grep("nvenc|nvdec|cuvid|libcuda|NVENC|NVDEC|CUDA", &["crates/*.rs", "apps/*.rs", ":!crates/assurance"]) else {
        return Ok(blocked(Reason::Partial, "git cannot search the clone"));
    };
    let mut files: Vec<&str> = found.iter().map(|(path, ..)| path.as_str()).collect();
    files.dedup();
    if files.is_empty() {
        return Ok(not_applicable("no NVIDIA specific code"));
    }
    Ok(not_tested(
        Reason::ManualReview,
        format!("{} file(s) name an NVIDIA path, for example {}", files.len(), files.iter().take(5).copied().collect::<Vec<_>>().join(", ")),
    ))
}

/// CAR-PERF-002: the list of skipped physical tests exists and has entries.
pub fn deferred_tests(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let Some(text) = clone.text(DEFERRED) else {
        return Ok(not_applicable("no list of deferred physical tests in this repository"));
    };
    let rows = text.lines().filter(|l| l.starts_with("| 20")).count();
    let problems = if rows == 0 { vec!["the list has no entry".to_owned()] } else { Vec::new() };
    rec.verdict("report", &clone.source(), &format!("{rows} deferred test(s)"), &problems, DEFERRED)
}
