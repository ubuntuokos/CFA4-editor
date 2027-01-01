//! Reading SARIF 2.1.0 files of existing analysers (CodeQL, Semgrep, Cppcheck, Bandit …).

use serde_json::Value;

use crate::AssuranceError;

/// The largest SARIF file that is read.
pub const MAX_SARIF_BYTES: u64 = 16 * 1024 * 1024;

/// What a SARIF file reports.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Sarif {
    pub tools: Vec<String>,
    pub errors: usize,
    pub others: usize,
}

/// Count the results of every run; a result without a level is a warning (SARIF 2.1.0 §3.27.10).
pub fn parse(text: &str) -> Result<Sarif, AssuranceError> {
    let bad = |why: &str| AssuranceError::Report(format!("SARIF: {why}"));
    let value: Value = serde_json::from_str(text).map_err(|_| bad("not JSON"))?;
    if value.get("version").and_then(Value::as_str) != Some("2.1.0") {
        return Err(bad("not version 2.1.0"));
    }
    let runs = value.get("runs").and_then(Value::as_array).filter(|r| !r.is_empty()).ok_or_else(|| bad("no runs"))?;
    let mut out = Sarif::default();
    for run in runs {
        let name = run.pointer("/tool/driver/name").and_then(Value::as_str).ok_or_else(|| bad("a run without a tool name"))?;
        out.tools.push(name.chars().take(80).collect());
        let results = run.get("results").and_then(Value::as_array).ok_or_else(|| bad("a run without results"))?;
        for result in results {
            if result.get("level").and_then(Value::as_str) == Some("error") {
                out.errors = out.errors.saturating_add(1);
            } else {
                out.others = out.others.saturating_add(1);
            }
        }
    }
    Ok(out)
}
