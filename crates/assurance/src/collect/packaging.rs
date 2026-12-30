//! CAR-PKG-*: the packages of the product (plan ch. 6.2, group 14). Only `.deb` and `tar.gz` for
//! x86_64 (R5.1); installing and removing them is a test on a clean machine, not made here.

use crate::collect::{Recorder, not_applicable, not_tested};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

fn nfpm_files(clone: &Clone) -> Vec<&str> {
    clone.files().filter(|f| !f.starts_with("vendor/") && f.rsplit('/').next().is_some_and(|n| n.starts_with("nfpm") && n.ends_with(".yaml"))).collect()
}

/// Whether a file describes a package of another format.
fn other_format(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let ends = [".spec", ".wxs", ".nsi", ".AppImage", ".dmg", ".flatpakref"].iter().any(|s| name.ends_with(s));
    ends || ["PKGBUILD", "snapcraft.yaml", "Info.plist"].contains(&name)
}

pub fn formats(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let manifests = nfpm_files(clone);
    if manifests.is_empty() {
        return Ok(not_applicable("no package is built from this repository"));
    }
    let mut problems: Vec<String> =
        clone.files().filter(|f| !f.starts_with("vendor/") && other_format(f)).map(|f| format!("{f}: another package format")).collect();
    for path in &manifests {
        let Some(text) = clone.text(path) else {
            problems.push(format!("{path}: cannot be read"));
            continue;
        };
        match text.lines().find_map(|l| l.strip_prefix("arch:")).map(str::trim) {
            Some("amd64") => {}
            other => problems.push(format!("{path}: arch is {other:?}, not amd64")),
        }
    }
    rec.verdict("report", &clone.source(), &format!("package manifests: {manifests:?}"), &problems, "packaging")
}

/// CAR-PKG-002.
pub fn install(clone: &Clone) -> Outcome {
    if nfpm_files(clone).is_empty() {
        return not_applicable("no package is built from this repository");
    }
    not_tested(Reason::NotRun, "installing and removing has to be tested on a clean Ubuntu 26.04 machine")
}
