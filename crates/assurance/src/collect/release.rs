//! CAR-REL-*: the existing F9 release gate and the published releases (plan ch. 6.2, group 15).
//! A result here is a report, never a permission to publish.

use serde_json::Value;

use crate::collect::{Recorder, blocked, not_applicable, not_tested};
use crate::github::{Transport, get_json, get_list};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

const GATE: &str = "docs/audit/f9-release-readiness.json";

/// CAR-REL-001: an open gate holds the release. Gates whose evidence points at another
/// organisation are not taken as proven.
pub fn f9_gate(clone: &Clone, owner: &str, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    if !clone.has(GATE) {
        return Ok(not_applicable("no F9 release gate in this repository"));
    }
    let data = clone.text(GATE).and_then(|t| serde_json::from_str::<Value>(&t).ok());
    let gates = data.as_ref().and_then(|d| d.get("gates")).and_then(Value::as_array);
    let Some((data, gates)) = data.as_ref().zip(gates).filter(|(_, g)| !g.is_empty()) else {
        return rec.verdict("report", &clone.source(), GATE, &["the gate file cannot be read".to_owned()], GATE);
    };
    let field = |g: &Value, key: &str| g.get(key).and_then(Value::as_str).unwrap_or_default().to_owned();
    let passed = gates.iter().filter(|g| field(g, "status") == "PASS").count();
    let open: Vec<String> = gates.iter().filter(|g| field(g, "status") != "PASS").map(|g| field(g, "id")).collect();
    let verdict = data.get("verdict").and_then(Value::as_str).unwrap_or_default();
    if !open.is_empty() || verdict == "HOLD" {
        let detail = format!("F9 gate HOLD: {passed} PASS, {} open: {}", open.len(), open.join(", "));
        return Ok(blocked(Reason::ManualReview, detail));
    }
    let own = format!("github.com/{owner}/");
    let foreign = gates.iter().filter(|g| {
        let evidence = field(g, "evidence");
        evidence.contains("github.com/") && !evidence.contains(&own)
    });
    let foreign = foreign.count();
    if foreign > 0 {
        return Ok(not_tested(Reason::Stale, format!("{foreign} gate(s) cite evidence of another organisation")));
    }
    rec.pass("report", &clone.source(), &format!("F9 gate: {passed} gates PASS; this is not a release authorisation"))
}

/// CAR-REL-002: every published release has its tag and a checksum for each file. The contents
/// of the checksum files are not downloaded, so a complete release is still not a `PASS`.
pub fn published(transport: &dyn Transport, repo: &str, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let page = match get_list(transport, &format!("/repos/{repo}/releases"), None) {
        Ok(p) if p.complete => p.items,
        Ok(_) => return Ok(blocked(Reason::Partial, "the list is longer than the client reads")),
        Err(e) => return Ok(blocked(Reason::NoAccess, e.to_string())),
    };
    let releases: Vec<&Value> = page.iter().filter(|r| r.get("draft").and_then(Value::as_bool) != Some(true)).collect();
    if releases.is_empty() {
        return Ok(not_applicable("no published release"));
    }
    let mut problems = Vec::new();
    for release in &releases {
        let tag = release.get("tag_name").and_then(Value::as_str).unwrap_or_default();
        // A tag is data from the server; only one that cannot change the request path is asked for.
        let plain = !tag.is_empty() && !tag.contains("..") && tag.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-+".contains(&b));
        if !plain {
            problems.push("a release has an unusual tag name".to_owned());
            continue;
        }
        if get_json(transport, &format!("/repos/{repo}/git/ref/tags/{tag}")).is_err() {
            problems.push(format!("{tag}: the tag cannot be read"));
        }
        let names: Vec<&str> =
            release.get("assets").and_then(Value::as_array).into_iter().flatten().filter_map(|a| a.get("name").and_then(Value::as_str)).collect();
        if !names.contains(&"SHA256SUMS") {
            let bare = names.iter().filter(|n| !n.ends_with(".sha256") && !names.contains(&format!("{n}.sha256").as_str()));
            problems.extend(bare.map(|n| format!("{tag}: {n} has no checksum")));
        }
    }
    if problems.is_empty() {
        return Ok(not_tested(Reason::Partial, "tags and checksum files exist; their contents are not compared"));
    }
    rec.verdict("report", &format!("{repo} releases"), &format!("{} release(s)", releases.len()), &problems, "releases")
}
