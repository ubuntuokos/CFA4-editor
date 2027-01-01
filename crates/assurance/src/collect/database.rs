//! CAR-DB-*: one database engine (EX-041) and the schema map of CFA4-DATA-PG-001.

use std::collections::BTreeSet;

use super::{Recorder, blocked, not_applicable};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

/// Rust crates that bring a second database engine.
const ENGINES: &[&str] = &[
    "rusqlite",
    "libsqlite3-sys",
    "sqlx-sqlite",
    "sqlx-mysql",
    "mysql",
    "mysql_async",
    "mongodb",
    "redis",
    "sled",
    "rocksdb",
    "redb",
    "duckdb",
    "heed",
    "lmdb",
];
/// Python imports of a second engine.
const PYTHON_IMPORT: &str = r"^[[:space:]]*(import|from)[[:space:]]+(sqlite3|redis|pymongo|MySQLdb|pymysql|duckdb|lmdb)\b";
/// Developer tools: not part of the product (CAR-DB-003).
const DEVTOOLS: &str = "python/cfa4_devtools/";
const MAP: &str = "CFA4-DATA-PG-001.md";

fn imports(clone: &Clone, devtools: bool) -> Option<Vec<String>> {
    let found = clone.grep(PYTHON_IMPORT, &["*.py"])?;
    Some(
        found
            .into_iter()
            .filter(|(path, ..)| path.starts_with(DEVTOOLS) == devtools && !path.split('/').any(|p| p == "tests"))
            .map(|(path, line, _)| format!("{path}:{line}"))
            .collect(),
    )
}

/// CAR-DB-001: the product has no second engine, by its lock file and its Python imports.
pub fn one_engine(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let locks: Vec<&str> = clone.files().filter(|f| *f == "Cargo.lock").collect();
    let python = clone.files().any(|f| f.ends_with(".py"));
    if locks.is_empty() && !python {
        return Ok(not_applicable("no Rust or Python code"));
    }
    let mut problems = Vec::new();
    for path in locks {
        let Some(text) = clone.text(path) else {
            return Ok(blocked(Reason::Partial, format!("cannot read {path}")));
        };
        for name in text.lines().filter_map(|l| l.strip_prefix("name = ")).map(|n| n.trim_matches('"')) {
            if ENGINES.contains(&name) {
                problems.push(format!("{path}: {name}"));
            }
        }
    }
    let Some(found) = imports(clone, false) else {
        return Ok(blocked(Reason::Partial, "git cannot search the clone"));
    };
    problems.extend(found);
    rec.verdict("report", &clone.source(), "Cargo.lock and product Python imports", &problems, "database engines")
}

/// CAR-DB-003: no second engine in the developer tools either.
pub fn devtool_engines(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    if !clone.files().any(|f| f.starts_with(DEVTOOLS)) {
        return Ok(not_applicable("no developer tools"));
    }
    match imports(clone, true) {
        Some(found) => rec.verdict("report", &clone.source(), DEVTOOLS, &found, DEVTOOLS),
        None => Ok(blocked(Reason::Partial, "git cannot search the clone")),
    }
}

/// The schema a line creates.
fn created(line: &str) -> Option<String> {
    let upper = line.to_ascii_uppercase();
    let at = upper.find("CREATE SCHEMA ")? + "CREATE SCHEMA ".len();
    let mut rest = line.get(at..)?.trim_start();
    if rest.to_ascii_uppercase().starts_with("IF NOT EXISTS ") {
        rest = rest.get("IF NOT EXISTS ".len()..)?.trim_start();
    }
    let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
    // A placeholder of a format string (`{schema}`) gives no name.
    (!name.is_empty()).then_some(name)
}

/// CAR-DB-002: every schema the migrations create is a row of the schema map.
pub fn schema_map(clone: &Clone, plans: Option<&Clone>, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let Some(found) = clone.grep("CREATE SCHEMA ", &["*.sql", "*.rs"]) else {
        return Ok(blocked(Reason::Partial, "git cannot search the clone"));
    };
    // Tests create throw-away schemas.
    let schemas: BTreeSet<String> =
        found.iter().filter(|(path, ..)| !path.split('/').any(|p| p == "tests" || p.ends_with("tests.rs"))).filter_map(|(.., text)| created(text)).collect();
    if schemas.is_empty() {
        return Ok(not_applicable("the repository creates no schema"));
    }
    let Some(map) = plans.and_then(|p| p.text(MAP)) else {
        return Ok(blocked(Reason::NoAccess, format!("there is no local clone of the plans with {MAP}")));
    };
    let listed: BTreeSet<&str> = map.lines().filter_map(|l| l.strip_prefix("| `")?.split_once('`').map(|(name, _)| name)).collect();
    let problems: Vec<String> = schemas.iter().filter(|s| !listed.contains(s.as_str())).map(|s| format!("schema `{s}` is not in the schema map")).collect();
    rec.verdict("report", &clone.source(), &format!("schemas: {schemas:?}"), &problems, "schema map")
}
