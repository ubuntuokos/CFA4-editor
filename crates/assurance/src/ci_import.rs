//! Checks of the state on GitHub (rulesets, pull requests, existing CI results, analysis alerts)
//! through the read-only client. A request that is refused or cut short gives `BLOCKED`, never
//! `PASS`.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::Value;

use crate::collect::{Recorder, blocked, not_applicable, not_tested};
use crate::github::{GithubError, Page, Transport, get_json, get_list};
use crate::{AssuranceError, Outcome, Reason};

fn refused(error: &GithubError) -> Outcome {
    let reason = match error {
        GithubError::Refused { .. } => Reason::NoAccess,
        GithubError::Unavailable { .. } => Reason::NoTool,
    };
    blocked(reason, error.to_string())
}

fn complete(page: Result<Page, GithubError>) -> Result<Vec<Value>, Outcome> {
    match page {
        Ok(p) if p.complete => Ok(p.items),
        Ok(_) => Err(blocked(Reason::Partial, "the list is longer than the client reads")),
        Err(e) => Err(refused(&e)),
    }
}

fn text<'a>(value: &'a Value, pointer: &str) -> &'a str {
    value.pointer(pointer).and_then(Value::as_str).unwrap_or_default()
}

/// CAR-REPO-001: `main` has an active ruleset with a pull request rule and the required checks.
pub fn ruleset(transport: &dyn Transport, repo: &str, required: &[String], rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let path = format!("/repos/{repo}/rules/branches/main");
    let rules = match complete(get_list(transport, &path, None)) {
        Ok(v) => v,
        Err(o) => return Ok(o),
    };
    let types: BTreeSet<&str> = rules.iter().map(|r| text(r, "/type")).collect();
    let checks: BTreeSet<&str> =
        rules.iter().filter_map(|r| r.pointer("/parameters/required_status_checks").and_then(Value::as_array)).flatten().map(|c| text(c, "/context")).collect();
    let mut problems: Vec<String> =
        ["pull_request", "deletion", "non_fast_forward"].iter().filter(|t| !types.contains(*t)).map(|t| format!("no `{t}` rule")).collect();
    problems.extend(required.iter().filter(|c| !checks.contains(c.as_str())).map(|c| format!("`{c}` is not a required check")));
    rec.verdict("report", &path, &format!("rules: {types:?}\nrequired checks: {checks:?}"), &problems, "main ruleset")
}

/// Open pull requests to `main` that are not drafts.
fn ready_pulls(transport: &dyn Transport, repo: &str) -> Result<Vec<Value>, Outcome> {
    let mut pulls = complete(get_list(transport, &format!("/repos/{repo}/pulls?state=open&base=main"), None))?;
    pulls.retain(|p| p.get("draft").and_then(Value::as_bool) != Some(true) && text(p, "/user/type") != "Bot");
    Ok(pulls)
}

fn number(value: &Value) -> u64 {
    value.get("number").and_then(Value::as_u64).unwrap_or_default()
}

/// CAR-REPO-003: every ready pull request names its session (R1.9).
pub fn session_lines(transport: &dyn Transport, repo: &str, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let pulls = match ready_pulls(transport, repo) {
        Ok(v) => v,
        Err(o) => return Ok(o),
    };
    if pulls.is_empty() {
        return Ok(not_applicable("no open pull request that is ready for review"));
    }
    let problems: Vec<String> = pulls
        .iter()
        .filter(|p| !text(p, "/body").lines().any(|l| l.trim_start().starts_with("Munkamenet:")))
        .map(|p| format!("#{}: no `Munkamenet:` line", number(p)))
        .collect();
    rec.verdict("report", &format!("{repo} pull requests"), &format!("{} ready pull request(s)", pulls.len()), &problems, "pull request bodies")
}

/// CAR-REPO-008: every ready pull request is named by an open `Gazda:` issue.
pub fn gazda_issues(transport: &dyn Transport, repo: &str, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let pulls = match ready_pulls(transport, repo) {
        Ok(v) => v,
        Err(o) => return Ok(o),
    };
    if pulls.is_empty() {
        return Ok(not_applicable("no open pull request that is ready for review"));
    }
    let issues = match complete(get_list(transport, &format!("/repos/{repo}/issues?state=open"), None)) {
        Ok(v) => v,
        Err(o) => return Ok(o),
    };
    let named: BTreeSet<u64> = issues
        .iter()
        .filter(|i| i.get("pull_request").is_none() && text(i, "/title").starts_with("Gazda:"))
        .flat_map(|i| {
            let all = format!("{} {}", text(i, "/title"), text(i, "/body"));
            all.split('#').skip(1).filter_map(|t| t.split(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok())).collect::<Vec<u64>>()
        })
        .collect();
    let problems: Vec<String> = pulls.iter().map(number).filter(|n| !named.contains(n)).map(|n| format!("#{n}: no open `Gazda:` issue names it")).collect();
    rec.verdict("report", &format!("{repo} issues"), &format!("{} ready pull request(s)", pulls.len()), &problems, "gazda issues")
}

/// The named jobs passed on this content (CI evidence of several rules). `commits` are the commits
/// whose content is the examined one. `Job::Step` asks for one step of a job. What did not run is
/// not a pass.
pub fn jobs_passed(
    transport: &dyn Transport,
    repo: &str,
    commits: &[&str],
    jobs: &[String],
    location: &str,
    rec: Recorder<'_>,
) -> Result<Outcome, AssuranceError> {
    if jobs.is_empty() {
        return Ok(not_applicable("no CI job is configured for this repository"));
    }
    let mut seen: BTreeMap<String, String> = BTreeMap::new();
    for commit in commits {
        let runs = match complete(get_list(transport, &format!("/repos/{repo}/actions/runs?head_sha={commit}"), Some("workflow_runs"))) {
            Ok(v) => v,
            Err(o) => return Ok(o),
        };
        for run in runs {
            let id = run.get("id").and_then(Value::as_u64).unwrap_or_default();
            let list = match complete(get_list(transport, &format!("/repos/{repo}/actions/runs/{id}/jobs"), Some("jobs"))) {
                Ok(v) => v,
                Err(o) => return Ok(o),
            };
            for job in list {
                for wanted in jobs {
                    let (job_name, step) = wanted.split_once("::").map_or((wanted.as_str(), None), |(j, s)| (j, Some(s)));
                    if text(&job, "/name") != job_name {
                        continue;
                    }
                    let conclusion = match step {
                        None => text(&job, "/conclusion"),
                        Some(step) => job
                            .get("steps")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .find(|s| text(s, "/name") == step)
                            .map_or("", |s| text(s, "/conclusion")),
                    };
                    // A failure wins over any success of the same job.
                    if matches!(conclusion, "success" | "failure" | "timed_out") && seen.get(wanted).is_none_or(|c| c == "success") {
                        seen.insert(wanted.clone(), conclusion.to_owned());
                    }
                }
            }
        }
    }
    let checked = format!("commits: {commits:?}\n{seen:?}");
    let source = format!("{repo} actions");
    let failed: Vec<String> = seen.iter().filter(|(_, c)| c.as_str() != "success").map(|(n, c)| format!("{n}: {c}")).collect();
    if !failed.is_empty() {
        return rec.verdict("report", &source, &checked, &failed, location);
    }
    let missing: Vec<&str> = jobs.iter().filter(|j| !seen.contains_key(*j)).map(String::as_str).collect();
    if !missing.is_empty() {
        return Ok(not_tested(Reason::Partial, format!("no result for this content: {}", missing.join(", "))));
    }
    rec.pass("report", &source, &checked)
}

/// CAR-REPO-006 from the code scanning alerts of `main`.
pub fn scanning_alerts(transport: &dyn Transport, repo: &str, commit: &str, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let analyses = match get_json(transport, &format!("/repos/{repo}/code-scanning/analyses?ref=refs/heads/main&per_page=30")) {
        Ok(v) => v,
        Err(e) => return Ok(refused(&e)),
    };
    let tools: BTreeSet<&str> = analyses.as_array().into_iter().flatten().filter(|a| text(a, "/commit_sha") == commit).map(|a| text(a, "/tool/name")).collect();
    if tools.is_empty() {
        return Ok(not_tested(Reason::Stale, "no code scanning analysis of this commit"));
    }
    let alerts = match complete(get_list(transport, &format!("/repos/{repo}/code-scanning/alerts?state=open&ref=refs/heads/main"), None)) {
        Ok(v) => v,
        Err(o) => return Ok(o),
    };
    let problems: Vec<String> = alerts
        .iter()
        .filter(|a| text(a, "/rule/severity") == "error" || matches!(text(a, "/rule/security_severity_level"), "high" | "critical"))
        .map(|a| format!("alert {}: {}", number(a), text(a, "/rule/id")))
        .collect();
    let checked = format!("analyses of {commit}: {tools:?}\nopen alerts: {}", alerts.len());
    rec.verdict("sarif", &format!("{repo} code scanning"), &checked, &problems, "code scanning")
}

/// CAR-REPO-010: a private repository is private.
pub fn private_visibility(transport: &dyn Transport, repo: &str, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let path = format!("/repos/{repo}");
    let value = match get_json(transport, &path) {
        Ok(v) => v,
        Err(e) => return Ok(refused(&e)),
    };
    let private = value.get("private").and_then(Value::as_bool) == Some(true);
    let problems: Vec<String> = if private { Vec::new() } else { vec!["the repository is not private".into()] };
    // Only this flag: nothing else of a private repository may reach the evidence.
    rec.verdict("report", &path, &format!("private: {private}"), &problems, "visibility")
}
