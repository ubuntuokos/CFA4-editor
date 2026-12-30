//! CAR-AI-*: the AI and GPU components of plan 6.3 and the excluded technologies.

use serde::Deserialize;

use super::{Recorder, blocked, not_applicable, not_tested};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Component {
    name: String,
    terms: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Excluded {
    id: String,
    packages: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Catalog {
    schema: String,
    components: Vec<Component>,
    excluded: Vec<Excluded>,
}

fn catalog() -> Result<Catalog, AssuranceError> {
    let text = include_str!("../../../../config/assurance/components.json");
    let catalog: Catalog = serde_json::from_str(text).map_err(|e| AssuranceError::BadRule(format!("components.json: {e}")))?;
    if catalog.schema != "cfa4-assurance-components-v1" {
        return Err(AssuranceError::BadRule("components.json: unknown schema".into()));
    }
    Ok(catalog)
}

/// Code and build configuration; documents and this audit's own lists do not count.
const CODE: &[&str] = &["*.rs", "*.py", "*.toml", "*requirements*.txt", ":!crates/assurance", ":!config/assurance"];

fn first_mention(clone: &Clone, component: &Component, paths: &[&str]) -> Option<Option<String>> {
    for term in &component.terms {
        if let Some(path) = clone.mentions(term, paths)? {
            return Some(Some(path));
        }
    }
    Some(None)
}

/// CAR-AI-001: one result per component. `declared` is a plan that names it, `configured` is code
/// or build configuration that names it. Only a run on the reference machine would be `tested`,
/// and this collector runs nothing, so no component passes here.
pub fn components(clones: &[(&str, &Clone)], plans: Option<&Clone>) -> Result<Vec<(String, Outcome)>, AssuranceError> {
    let mut results = Vec::new();
    for component in catalog()?.components {
        let mut configured = Vec::new();
        let mut failed = clones.is_empty();
        for (name, clone) in clones {
            match first_mention(clone, &component, CODE) {
                Some(Some(path)) => configured.push(format!("{name}:{path}")),
                Some(None) => {}
                None => failed = true,
            }
        }
        let declared = plans.and_then(|p| first_mention(p, &component, &["*.md"]));
        let outcome = match (configured.is_empty(), declared) {
            (false, declared) => {
                let plan = declared.flatten().unwrap_or_else(|| "not found".into());
                not_tested(Reason::NotRun, format!("declared: {plan}; configured: {}; tested: no run on the reference machine", configured.join(", ")))
            }
            _ if failed => blocked(Reason::NoAccess, "no code clone could be searched"),
            (true, None) => blocked(Reason::NoAccess, "there is no local clone of the plans"),
            (true, Some(Some(path))) => not_tested(Reason::NotImplemented, format!("declared: {path}; configured: no; tested: no")),
            (true, Some(None)) => not_applicable("no plan and no code names it"),
        };
        results.push((component.name, outcome));
    }
    Ok(results)
}

/// Package names in the lock file and the requirement files.
fn packages(clone: &Clone) -> Option<Vec<(String, String)>> {
    let files: Vec<&str> = clone.files().filter(|f| *f == "Cargo.lock" || (f.ends_with(".txt") && f.contains("requirements"))).collect();
    let mut out = Vec::new();
    for path in files {
        for line in clone.text(path)?.lines() {
            let name = if path == "Cargo.lock" {
                line.strip_prefix("name = ").map(|n| n.trim_matches('"'))
            } else {
                line.split(['=', '<', '>', '~', '!', '[', ';', ' ']).next()
            };
            if let Some(name) = name.filter(|n| !n.is_empty() && !n.starts_with('#') && !n.starts_with('-')) {
                out.push((path.to_owned(), name.to_ascii_lowercase()));
            }
        }
    }
    Some(out)
}

/// CAR-AI-002: an excluded package is a failure. Finding none covers only dependency names, so
/// it is not a pass.
pub fn excluded(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let Some(found) = packages(clone) else {
        return Ok(blocked(Reason::Partial, "cannot read a lock or requirement file"));
    };
    if found.is_empty() {
        return Ok(not_applicable("no lock or requirement file"));
    }
    let catalog = catalog()?;
    let problems: Vec<String> = found
        .iter()
        .filter_map(|(path, name)| {
            let entry = catalog.excluded.iter().find(|e| e.packages.iter().any(|p| p == name))?;
            Some(format!("{path}: {name} ({})", entry.id))
        })
        .collect();
    if problems.is_empty() {
        return Ok(not_tested(Reason::ManualReview, "no excluded package among the dependencies; the rest of the register needs a person"));
    }
    rec.verdict("report", &clone.source(), "dependency names", &problems, "excluded technology")
}
