//! Package commands (`pkg.*`, plan CFA4-TV-EDITING-STUDIO-001 chapter 11, TV-F2 PV-4):
//! `pkg.validate` checks a broadcast delivery package folder with a package profile and returns the
//! `cfa4-pkg-report/1` report. Read-only: the package is never changed, and a report is never
//! written into it.
//!
//! `cfa4-cli pkg validate` runs this very command, so the command line and every other entry
//! point (control channel, MCP) give the same result and use the same id.
//!
//! The command runs in the calling thread; a GUI validating a large package runs it in a job.

use std::path::Path;

use serde_json::{Value, json};

use cfa4_pkg_validate::{PackageProfile, ValidationControl, ValidationRequest, validate};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{EngineError, Result, Session};

const DEFAULT_PROFILE: &str = "broadcast-delivery-basic";

/// Whether `out` would be written inside the package folder `root` (links and `..` resolved; a
/// file that does not exist yet is judged by its folder).
fn inside(root: &Path, out: &Path) -> bool {
    let Ok(root) = root.canonicalize() else { return false };
    let dir = out.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    dir.canonicalize().is_ok_and(|d| d.starts_with(&root))
}

fn run(_s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "pkg.validate";
    let root = str_p(p, "root").ok_or_else(|| bad(cmd, "need `root` (the package folder)"))?;
    let profile = PackageProfile::resolve(str_p(p, "profile").unwrap_or(DEFAULT_PROFILE)).map_err(|e| bad(cmd, e.to_string()))?;
    let out = str_p(p, "out");
    if let Some(out) = out
        && inside(Path::new(root), Path::new(out))
    {
        return Err(bad(cmd, format!("{out}: the report would be written inside the package; name a file outside it")));
    }
    let report = validate(&ValidationRequest::new(root, profile), &ValidationControl::new()).map_err(|e| EngineError::Other(format!("{root}: {e}")))?;
    if let Some(out) = out {
        cfa4_format::atomic::atomic_write(Path::new(out), report.to_json().as_bytes()).map_err(|e| EngineError::Other(format!("{out}: {e}")))?;
    }
    Ok(json!({
        "root": root,
        "overall": report.overall,
        "verdict": report.verdict,
        "exitCode": report.overall.exit_code(),
        "summary": report.summary(),
        "report": report,
        "savedTo": out,
    }))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "pkg.validate",
        label: "Validate Delivery Package",
        menu: &[],
        shortcut: None,
        params: r#"{"root":str,"profile":str?,"out":str?}"#,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}
