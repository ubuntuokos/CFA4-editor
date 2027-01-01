//! `cfa4-cli assurance run`: the repository audit (CFA4-AUDIT-PROJECT-001 F2). It reads local
//! clones and GitHub (GET only) and writes nothing but its own evidence and report.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use cfa4_assurance::collect::Recorder;
use cfa4_assurance::github::{HttpTransport, Token, Transport};
use cfa4_assurance::repo_audit::{self, Sources};
use cfa4_assurance::{EvidenceStore, RuleSet, RunMeta, report, report_md, sarif, schedule};
use serde_json::{Value, json};

use crate::args::Args;

const USAGE: &str = "assurance run --root <folder of the clones> [--profile repo|arch|ai-gpu|security|release] [--repo name]... [--sarif name=file]... \
                     [--broker-socket path | --offline] [--out report.json] [--md report.md] \
                     [--since report.json] [--save] [--scheduled]";
/// The name of the read-only fine-grained token in `cfa4-secret-broker`.
const TOKEN_KEY: &str = "assurance/github-token";

pub enum Refusal {
    Usage(String),
    Failed(String),
}

fn failed(e: impl std::fmt::Display) -> Refusal {
    Refusal::Failed(e.to_string())
}

/// Lease the token. The broker gives it only to a helper it allows by this binary's hash.
fn token(socket: &str) -> Result<Token, Refusal> {
    let key = cfa4_secret_broker::SecretKey::new(TOKEN_KEY).map_err(failed)?;
    let (_, secret) = cfa4_secret_broker::BrokerClient::new(PathBuf::from(socket)).lease(key).map_err(failed)?;
    std::str::from_utf8(secret.as_bytes())
        .ok()
        .and_then(Token::new)
        .ok_or_else(|| Refusal::Failed("the stored token is not a fine-grained GitHub token (github_pat_…); classic tokens are refused".into()))
}

fn sarif_files(a: &Args) -> Result<BTreeMap<String, Vec<String>>, Refusal> {
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for value in a.all("--sarif") {
        let (name, path) = value.split_once('=').ok_or_else(|| Refusal::Usage(USAGE.into()))?;
        let meta = std::fs::metadata(path).map_err(failed)?;
        if !meta.is_file() || meta.len() > sarif::MAX_SARIF_BYTES {
            return Err(Refusal::Failed(format!("{path}: not a regular file of an accepted size")));
        }
        out.entry(name.to_owned()).or_default().push(std::fs::read_to_string(path).map_err(failed)?);
    }
    Ok(out)
}

pub fn run(a: &Args) -> Result<Value, Refusal> {
    let allowed =
        ["--root", "--profile", "--repo", "--sarif", "--broker-socket", "--offline", "--out", "--md", "--since", "--save", "--scheduled", "--compact"];
    if let Some(opt) = a.unknown_opt(&allowed) {
        return Err(Refusal::Usage(format!("unknown assurance option `{opt}`")));
    }
    let root = a.opt("--root").ok_or_else(|| Refusal::Usage(USAGE.into()))?;
    let config = repo_audit::repos().map_err(failed)?;
    let mut names: Vec<String> = a.all("--repo").map(str::to_owned).collect();
    if names.is_empty() {
        names = config.repos.iter().map(|r| r.name.clone()).collect();
    }
    let http = if a.flag("--offline") {
        None
    } else {
        // Without a token only public repositories can be read, within a small quota.
        let token = a.opt("--broker-socket").map(token).transpose()?;
        Some(HttpTransport::new(token))
    };
    let profile = a.opt("--profile").unwrap_or(repo_audit::PROFILE).to_owned();
    // A scheduled run keeps its reports beside the evidence and builds on the newest one.
    let reports = match a.flag("--scheduled") {
        true => {
            Some(EvidenceStore::default_dir().and_then(|d| d.parent().map(|p| p.join("reports"))).ok_or_else(|| Refusal::Failed("no data directory".into()))?)
        }
        false => None,
    };
    let since = match (a.opt("--since"), &reports) {
        (Some(path), _) => Some(schedule::load(Path::new(path)).map_err(failed)?),
        // the first scheduled run, or an unreadable earlier report, checks everything
        (None, Some(dir)) => schedule::load(&schedule::latest(dir, &profile)).ok(),
        (None, None) => None,
    };
    let sources = Sources {
        since,
        clones: names.iter().map(|n| (n.clone(), Path::new(root).join(n))).collect(),
        github: http.as_ref().map(|t| t as &dyn Transport),
        sarif: sarif_files(a)?,
    };
    let rules = RuleSet::builtin().map_err(failed)?;
    let store = EvidenceStore::new(EvidenceStore::default_dir().ok_or_else(|| Refusal::Failed("no data directory".into()))?);
    let now = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
    let meta = RunMeta { run_id: uuid::Uuid::now_v7().to_string(), profile, actor: "cfa4-cli".into(), started_at: now.clone(), commits: BTreeMap::new() };
    let finished = repo_audit::run(&rules, meta, &names, &sources, Recorder { store: &store, now: &now }).map_err(failed)?;
    let value = report::report(&finished).map_err(failed)?;
    if let Some(path) = a.opt("--out") {
        std::fs::write(path, serde_json::to_vec_pretty(&value).map_err(failed)?).map_err(failed)?;
    }
    if let Some(path) = a.opt("--md") {
        std::fs::write(path, report_md::markdown(&value).map_err(failed)?).map_err(failed)?;
    }
    if let Some(dir) = &reports {
        schedule::keep(dir, &finished).map_err(failed)?;
    }
    if a.flag("--save") {
        cfa4_store::assurance_api::save(&rules, &finished).map_err(|e| Refusal::Failed(format!("{}: {}", e.code, e.message)))?;
    }
    Ok(if a.opt("--out").is_some() { json!({ "status": value.get("status"), "summary": value.get("summary"), "sha256": value.get("sha256") }) } else { value })
}
