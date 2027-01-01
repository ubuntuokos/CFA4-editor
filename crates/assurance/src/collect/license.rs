//! CAR-LIC-*: dependency licences, asset attribution and the patent register.

use super::{Recorder, blocked, not_applicable, not_tested};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

const REGISTER: &str = "docs/patent-review.md";
const COLUMNS: usize = 7;

/// Whether the repository has Python dependencies, whose licences `cargo deny` does not see.
pub fn has_python_dependencies(clone: &Clone) -> bool {
    clone.files().any(|f| f.ends_with(".txt") && f.contains("requirements")) || clone.has("pyproject.toml")
}

/// CAR-LIC-001 from the licence step of `cargo deny`.
pub fn dependency_licences(deny: Outcome, python: bool) -> Outcome {
    match deny {
        Outcome::Pass { .. } if python => {
            not_tested(Reason::Partial, "cargo deny passed; the licences of the Python dependencies are only reported, not gated")
        }
        other => other,
    }
}

/// CAR-LIC-003: a recorded result has its date and source; a pending base row is not a pass.
pub fn patent_register(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    if !clone.has(REGISTER) {
        return Ok(not_applicable("no patent register"));
    }
    let Some(text) = clone.text(REGISTER) else {
        return Ok(blocked(Reason::Partial, "cannot read the patent register"));
    };
    let (mut rows, mut pending, mut problems, mut in_table) = (0usize, 0usize, Vec::new(), false);
    for (index, line) in text.lines().enumerate() {
        if !line.starts_with('|') {
            in_table = false;
            continue;
        }
        let cells: Vec<&str> = line.trim().trim_matches('|').split('|').map(str::trim).collect();
        if !in_table {
            in_table = cells.len() == COLUMNS && cells.first() == Some(&"Formátum");
            continue;
        }
        let [_, _, _, package, result, date, source] = cells.as_slice() else {
            problems.push(format!("line {}: not {COLUMNS} cells", index.saturating_add(1)));
            continue;
        };
        if cells.iter().all(|c| c.chars().all(|c| matches!(c, '-' | ':' | ' '))) {
            continue;
        }
        rows = rows.saturating_add(1);
        match *result {
            "függőben" if package.contains("alap") => pending = pending.saturating_add(1),
            "függőben" => {}
            "szabad" | "korlátozott" | "tisztázatlan" if !date.is_empty() && !source.is_empty() => {}
            _ => problems.push(format!("line {}: result without date or source, or unknown", index.saturating_add(1))),
        }
    }
    if rows == 0 {
        problems.push("the register has no rows".to_owned());
    }
    if problems.is_empty() && pending > 0 {
        return Ok(not_tested(Reason::Partial, format!("{pending} of {rows} rows of base package formats are not reviewed yet")));
    }
    rec.verdict("report", &clone.source(), &format!("{rows} rows"), &problems, REGISTER)
}
