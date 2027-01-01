//! CAR-MOD-*: the crates of a Rust repository (description, tests, orphans).

use std::collections::{BTreeMap, BTreeSet};

use toml::Value;

use super::{Recorder, blocked, not_applicable};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

struct Crate {
    dir: String,
    name: String,
    described: bool,
    program: bool,
}

/// The dependency names of one manifest, including renamed and per-target ones.
fn dependencies(manifest: &Value, out: &mut BTreeSet<String>) {
    let mut tables = vec![manifest];
    if let Some(targets) = manifest.get("target").and_then(Value::as_table) {
        tables.extend(targets.values());
    }
    for table in tables {
        for kind in ["dependencies", "dev-dependencies", "build-dependencies"] {
            for (name, spec) in table.get(kind).and_then(Value::as_table).into_iter().flatten() {
                out.insert(spec.get("package").and_then(Value::as_str).unwrap_or(name).to_owned());
            }
        }
    }
}

/// The crates under `crates/` and `apps/`, and every dependency name they use.
fn read(clone: &Clone) -> Result<(Vec<Crate>, BTreeSet<String>), String> {
    let manifests: Vec<&str> =
        clone.files().filter(|f| f.ends_with("/Cargo.toml") && (f.starts_with("crates/") || f.starts_with("apps/") || f.starts_with("xtask/"))).collect();
    let mut crates = Vec::new();
    let mut used = BTreeSet::new();
    for path in manifests {
        let text = clone.text(path).ok_or_else(|| format!("cannot read {path}"))?;
        let manifest: Value = toml::from_str(&text).map_err(|_| format!("{path} is not TOML"))?;
        dependencies(&manifest, &mut used);
        let Some(package) = manifest.get("package") else { continue };
        let dir = path.trim_end_matches("Cargo.toml").to_owned();
        let main = format!("{dir}src/main.rs");
        let bin = format!("{dir}src/bin/");
        crates.push(Crate {
            name: package.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
            described: package.get("description").is_some(),
            program: !dir.starts_with("crates/") || clone.has(&main) || clone.files().any(|f| f.starts_with(&bin)),
            dir,
        });
    }
    Ok((crates, used))
}

/// CAR-MOD-001: every crate has a description and at least one test.
pub fn described_and_tested(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let (crates, _) = match read(clone) {
        Ok(v) => v,
        Err(why) => return Ok(blocked(Reason::Partial, why)),
    };
    if crates.is_empty() {
        return Ok(not_applicable("the repository has no crate"));
    }
    let Some(tests) = clone.grep(r"#\[([a-z_]+::)?test(\]|\()|#\[cfg\(test\)\]|proptest!", &["crates", "apps", "xtask"]) else {
        return Ok(blocked(Reason::Partial, "git cannot search the clone"));
    };
    let mut tested: BTreeMap<&str, bool> = crates.iter().map(|c| (c.dir.as_str(), false)).collect();
    for (path, ..) in &tests {
        if let Some((_, found)) = tested.iter_mut().find(|(dir, _)| path.starts_with(*dir)) {
            *found = true;
        }
    }
    let mut problems: Vec<String> = crates.iter().filter(|c| !c.described).map(|c| format!("{}: no description", c.name)).collect();
    problems.extend(crates.iter().filter(|c| tested.get(c.dir.as_str()) == Some(&false)).map(|c| format!("{}: no test", c.name)));
    problems.sort();
    rec.verdict("report", &clone.source(), &format!("{} crate(s)", crates.len()), &problems, "crates")
}

/// CAR-MOD-002: every library crate is used by another one.
pub fn no_orphans(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let (crates, used) = match read(clone) {
        Ok(v) => v,
        Err(why) => return Ok(blocked(Reason::Partial, why)),
    };
    if crates.is_empty() {
        return Ok(not_applicable("the repository has no crate"));
    }
    let problems: Vec<String> = crates.iter().filter(|c| !c.program && !used.contains(&c.name)).map(|c| format!("{}: nothing depends on it", c.name)).collect();
    rec.verdict("report", &clone.source(), &format!("{} crate(s)", crates.len()), &problems, "orphan crates")
}
