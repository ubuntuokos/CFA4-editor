//! The Markdown report, made from the JSON report and nothing else, so the same run gives the
//! same bytes (plan ch. 8, AC-10).

use serde_json::Value;

use crate::{AssuranceError, report};

const PRODUCTS: &[&str] = &["*", "CFA--ffmpeg", "CFA4-AI_modules", "CFA4-Codecs", "CFA4-editor", "CFA4-sdk"];

/// The risk of a result that did not pass, from its severity and its scope:
/// `BLOCKER` or `HIGH` in the product is `high`; the same in a tool, or `MEDIUM` in the product,
/// is `medium`; anything else is `low`.
pub fn risk(severity: &str, scope: &str) -> &'static str {
    let product = PRODUCTS.contains(&scope);
    match (severity, product) {
        ("BLOCKER" | "HIGH", true) => "high",
        ("BLOCKER" | "HIGH", false) | ("MEDIUM", true) => "medium",
        _ => "low",
    }
}

/// Text that came from a repository or from GitHub is data: it stays on one line and cannot
/// become markup, a link or an image.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\\' | '`' | '*' | '_' | '[' | ']' | '<' | '>' | '|' | '!' | '#' | '~' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value.get(key).and_then(Value::as_str).unwrap_or_default()
}

/// The report as Markdown; a report that does not match its SHA-256 is refused.
pub fn markdown(value: &Value) -> Result<String, AssuranceError> {
    report::verify(value)?;
    let run = value.get("run").unwrap_or(&Value::Null);
    let results: Vec<&Value> = run.get("results").and_then(Value::as_array).into_iter().flatten().collect();
    let mut out = String::from("# CFA4 audit\n\n");
    for (label, content) in [
        ("Futás", text(run, "run_id")),
        ("Profil (hatókör)", text(run, "profile")),
        ("Indító", text(run, "actor")),
        ("Időpont", text(run, "started_at")),
        ("Szabálykészlet (SHA-256)", text(run, "ruleset_sha256")),
        ("Jelentés (SHA-256)", text(value, "sha256")),
        ("Állapot", text(value, "status")),
        ("Kiadási készültség", text(value, "release_readiness")),
    ] {
        out.push_str(&format!("- **{label}:** {}\n", escape(content)));
    }
    out.push_str("\n## Vizsgált commitok\n\n| Tároló | Commit |\n|---|---|\n");
    for (name, commit) in run.get("commits").and_then(Value::as_object).into_iter().flatten() {
        out.push_str(&format!("| {} | {} |\n", escape(name), escape(commit.as_str().unwrap_or_default())));
    }
    out.push_str("\n## Összesítés\n\n| Állapot | Darab |\n|---|---|\n");
    for status in ["PASS", "FAIL", "BLOCKED", "NOT_TESTED", "NOT_APPLICABLE"] {
        let count = value.pointer(&format!("/summary/{status}")).and_then(Value::as_u64).unwrap_or_default();
        out.push_str(&format!("| {} | {count} |\n", escape(status)));
    }
    out.push_str(
        "\n## Hibajegyzék\n\n| Azonosító | Szabály | Hatókör | Súlyosság | Kockázat | Visszaellenőrzés | Hely és leírás |\n|---|---|---|---|---|---|---|\n",
    );
    for r in results.iter().filter(|r| text(r, "status") == "FAIL") {
        let (severity, scope) = (text(r, "severity"), text(r, "scope"));
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | nyitott | {}: {} |\n",
            escape(text(r, "finding_id")),
            escape(text(r, "rule_id")),
            escape(scope),
            escape(severity),
            risk(severity, scope),
            escape(text(r, "location")),
            escape(text(r, "message")),
        ));
    }
    out.push_str("\n## Eredmények\n\n| Szabály | Hatókör | Állapot | Súlyosság | Kockázat | Részlet | Bizonyíték (SHA-256) | Átvéve a futásból |\n|---|---|---|---|---|---|---|---|\n");
    for r in &results {
        let (status, severity, scope) = (text(r, "status"), text(r, "severity"), text(r, "scope"));
        let details: Vec<&str> = ["reason", "detail", "justification", "message"].iter().map(|k| text(r, k)).filter(|s| !s.is_empty()).collect();
        let evidence: Vec<&str> = r.get("evidence").and_then(Value::as_array).into_iter().flatten().map(|e| text(e, "sha256")).collect();
        out.push_str(&format!(
            "| {} | {} | {} | {} | {} | {} | {} | {} |\n",
            escape(text(r, "rule_id")),
            escape(scope),
            escape(status),
            escape(severity),
            if matches!(status, "FAIL" | "BLOCKED") { risk(severity, scope) } else { "" },
            escape(&details.join(": ")),
            escape(&evidence.join(" ")),
            escape(text(r, "reused_from")),
        ));
    }
    Ok(out)
}
