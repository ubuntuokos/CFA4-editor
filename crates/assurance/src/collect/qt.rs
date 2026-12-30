//! CAR-QT-001: the GUI uses only the Qt 6 API of PySide6 (R5.7).

use super::{Recorder, blocked, not_applicable};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

/// Other bindings and calls that are Qt 5 only.
const FORBIDDEN: &str = r"^[[:space:]]*(import|from)[[:space:]]+(PyQt[0-9]|PySide2)\b|\.exec_\(|\bQDesktopWidget\b";

pub fn qt6_only(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    if !clone.files().any(|f| f.starts_with("python/") && f.ends_with(".py")) {
        return Ok(not_applicable("the repository has no Python GUI"));
    }
    let Some(found) = clone.grep(FORBIDDEN, &["python/*.py"]) else {
        return Ok(blocked(Reason::Partial, "git cannot search the clone"));
    };
    // A rule that names the forbidden text in a comment is not a use of it.
    let problems: Vec<String> = found.iter().filter(|(.., text)| !text.trim_start().starts_with('#')).map(|(path, line, _)| format!("{path}:{line}")).collect();
    rec.verdict("report", &clone.source(), "python/**/*.py", &problems, "Qt 5 API")
}
