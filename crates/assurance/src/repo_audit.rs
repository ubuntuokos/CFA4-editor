//! The repository audit: which check gives the result of which rule, for the configured
//! repositories (`config/assurance/repos.json`, plan 6.1).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use crate::collect::{
    Recorder, ai, blocked, database, hardware, interfaces, license, media, models, modules, not_applicable, not_tested, packaging, qt, release, repro,
    security, testing,
};
use crate::github::Transport;
use crate::{AssuranceError, Outcome, Reason, RuleSet, Run, RunBuilder, RunMeta, ci_import, fingerprint, repo, sarif};

/// The profile of the repository audit; `arch` selects the architecture and module groups.
pub const PROFILE: &str = "repo";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoConfig {
    pub name: String,
    #[serde(default)]
    pub required_checks: Vec<String>,
    #[serde(default)]
    pub quality_jobs: Vec<String>,
    /// The CI job that runs `cargo xtask layers`.
    #[serde(default)]
    pub layer_jobs: Vec<String>,
    /// The CI jobs that run the `human_only` tests.
    #[serde(default)]
    pub human_only_jobs: Vec<String>,
    /// The CI steps that run `cargo deny` for advisories and for licences.
    #[serde(default)]
    pub advisory_jobs: Vec<String>,
    #[serde(default)]
    pub licence_jobs: Vec<String>,
    #[serde(default)]
    pub clippy_jobs: Vec<String>,
    /// The CI step that runs `cargo xtask assets`.
    #[serde(default)]
    pub asset_jobs: Vec<String>,
    /// The CI jobs that are the required gates of a commit, tests included.
    #[serde(default)]
    pub test_jobs: Vec<String>,
    /// The plans repository.
    #[serde(default)]
    pub plans: bool,
    /// Only visibility: no content, path or extract of it may reach a report.
    #[serde(default)]
    pub structure_only: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Repos {
    pub schema: String,
    pub owner: String,
    pub repos: Vec<RepoConfig>,
}

/// The built-in repository list.
pub fn repos() -> Result<Repos, AssuranceError> {
    serde_json::from_str(include_str!("../../../config/assurance/repos.json")).map_err(|e| AssuranceError::BadRule(format!("repos.json: {e}")))
}

const COMPONENTS: &str = "CAR-AI-001";

/// What a run looks at.
#[derive(Default)]
pub struct Sources<'a> {
    /// Repository name to its local clone.
    pub clones: BTreeMap<String, PathBuf>,
    /// `None` runs without the network.
    pub github: Option<&'a dyn Transport>,
    /// Repository name to the text of SARIF files of its `HEAD`.
    pub sarif: BTreeMap<String, Vec<String>>,
    /// An earlier run whose results are taken over where nothing they depend on changed.
    pub since: Option<Run>,
}

/// Every rule of the profile gets one result per repository named in `names`.
pub fn run(rules: &RuleSet, mut meta: RunMeta, names: &[String], sources: &Sources<'_>, rec: Recorder<'_>) -> Result<Run, AssuranceError> {
    let config = repos()?;
    let mut chosen = Vec::new();
    for name in names {
        let found = config.repos.iter().find(|r| &r.name == name).ok_or_else(|| AssuranceError::BadRule(format!("unknown repository {name}")))?;
        chosen.push(found);
    }
    let mut clones = BTreeMap::new();
    for repo_config in chosen.iter().filter(|r| !r.structure_only) {
        if let Some(clone) = sources.clones.get(&repo_config.name).and_then(|dir| repo::Clone::open(dir)) {
            meta.commits.insert(repo_config.name.clone(), clone.head.clone());
            clones.insert(repo_config.name.clone(), clone);
        }
    }
    // The two clones other repositories are compared with, whether or not they are audited.
    let open = |name: &str| sources.clones.get(name).and_then(|dir| repo::Clone::open(dir));
    let (sdk, plans) = (open("CFA4-sdk"), open("CFA4-Plans"));
    let selected = rules.selected(&meta.profile)?;
    let mut builder = RunBuilder::new(rules, meta, selected.clone())?;
    // The component matrix is one for the whole system, not one per repository.
    if selected.iter().any(|id| id == COMPONENTS) {
        let code: Vec<(&str, &repo::Clone)> = chosen.iter().filter(|r| !r.plans).filter_map(|r| Some((r.name.as_str(), clones.get(&r.name)?))).collect();
        for (name, outcome) in ai::components(&code, plans.as_ref())? {
            builder.add(COMPONENTS, &name, outcome, None)?;
        }
    }
    for repo_config in chosen {
        for id in selected.iter().filter(|id| *id != COMPONENTS) {
            let context = Context { owner: &config.owner, config: repo_config, clone: clones.get(&repo_config.name), sdk: sdk.as_ref(), plans: plans.as_ref() };
            let rule = rules.get(id)?;
            let others: &[Option<&repo::Clone>] = match id.as_str() {
                "CAR-API-002" => &[sdk.as_ref()],
                "CAR-DB-002" => &[plans.as_ref()],
                _ => &[],
            };
            let fingerprint = fingerprint::of(rule, &repo_config.name, context.clone, others);
            if let Some(since) = &sources.since
                && let Some(earlier) = fingerprint::reusable(&since.results, rule, &repo_config.name, fingerprint.as_deref(), rec.store)
            {
                builder.reuse(earlier, &since.meta.run_id)?;
                continue;
            }
            let outcome = check(id, &context, sources, rec)?;
            builder.add(id, &repo_config.name, outcome, fingerprint)?;
        }
    }
    builder.finish()
}

/// What one repository's checks look at.
struct Context<'a> {
    owner: &'a str,
    config: &'a RepoConfig,
    clone: Option<&'a repo::Clone>,
    sdk: Option<&'a repo::Clone>,
    plans: Option<&'a repo::Clone>,
}

fn check(id: &str, context: &Context<'_>, sources: &Sources<'_>, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let Context { owner, config, clone, sdk, plans } = *context;
    let full = format!("{owner}/{}", config.name);
    if config.structure_only && id != "CAR-REPO-010" {
        return Ok(not_applicable("only the visibility of this repository is examined"));
    }
    let offline = || Ok(blocked(Reason::NoAccess, "the run has no GitHub access"));
    let no_clone = || Ok(blocked(Reason::NoAccess, "there is no local clone"));
    match id {
        "CAR-REPO-001" => match sources.github {
            Some(t) => ci_import::ruleset(t, &full, &config.required_checks, rec),
            None => offline(),
        },
        "CAR-REPO-002" => clone.map_or_else(no_clone, |c| repo::pinned_actions(c, rec)),
        "CAR-REPO-003" => match sources.github {
            Some(t) => ci_import::session_lines(t, &full, rec),
            None => offline(),
        },
        "CAR-REPO-004" => clone.map_or_else(no_clone, |c| repo::structure(c, rec)),
        "CAR-REPO-005" => match (sources.github, clone) {
            (Some(t), Some(c)) => {
                let parent = c.same_tree_parent();
                let commits: Vec<&str> = std::iter::once(c.head.as_str()).chain(parent.as_deref()).collect();
                ci_import::jobs_passed(t, &full, &commits, &config.quality_jobs, "quality jobs", rec)
            }
            (None, _) => offline(),
            (_, None) => no_clone(),
        },
        "CAR-REPO-006" => {
            let Some(c) = clone else { return no_clone() };
            match (sources.sarif.get(&config.name), sources.github) {
                (Some(files), _) => sarif_result(files, &c.head, rec),
                (None, Some(t)) => ci_import::scanning_alerts(t, &full, &c.head, rec),
                (None, None) => offline(),
            }
        }
        "CAR-REPO-007" => clone.map_or_else(no_clone, |c| repo::ffmpeg_pin(c, rec)),
        "CAR-REPO-008" => match sources.github {
            Some(t) => ci_import::gazda_issues(t, &full, rec),
            None => offline(),
        },
        "CAR-REPO-009" => Ok(not_tested(Reason::ManualReview, "which workflows may compile on a pull request is judged by a person (R6.2)")),
        "CAR-REPO-010" if config.structure_only => match sources.github {
            Some(t) => ci_import::private_visibility(t, &full, rec),
            None => offline(),
        },
        "CAR-REPO-010" => Ok(not_applicable("not a private repository")),
        "CAR-DOC-001" => clone.map_or_else(no_clone, |c| repo::dead_links(c, rec)),
        "CAR-DOC-002" if config.plans => Ok(not_applicable("this is the plans repository")),
        "CAR-DOC-002" => clone.map_or_else(no_clone, |c| repo::plans_elsewhere(c, rec)),
        "CAR-DOC-003" if config.plans => clone.map_or_else(no_clone, |c| repo::one_plan_per_project(c, rec)),
        "CAR-DOC-003" => Ok(not_applicable("plan files live in the plans repository")),
        "CAR-ARCH-001" => ci_rule(&full, clone, sources, &config.layer_jobs, "layers", rec),
        "CAR-API-001" => ci_rule(&full, clone, sources, &config.human_only_jobs, "human_only tests", rec),
        "CAR-ARCH-002" => Ok(not_tested(Reason::ManualReview, "agreement with VISION.md is judged by a person")),
        "CAR-INT-001" => Ok(not_tested(Reason::ManualReview, "the R8.1–R8.7 evidence of the integration plans is judged by a person")),
        "CAR-QT-002" => Ok(not_tested(Reason::ManualReview, "that every interactive widget has an automation id is judged by a person")),
        "CAR-MOD-001" => clone.map_or_else(no_clone, |c| modules::described_and_tested(c, rec)),
        "CAR-MOD-002" => clone.map_or_else(no_clone, |c| modules::no_orphans(c, rec)),
        "CAR-API-002" => clone.map_or_else(no_clone, |c| interfaces::protocol_version(c, sdk, rec)),
        "CAR-DB-001" => clone.map_or_else(no_clone, |c| database::one_engine(c, rec)),
        "CAR-DB-002" => clone.map_or_else(no_clone, |c| database::schema_map(c, plans, rec)),
        "CAR-DB-003" => clone.map_or_else(no_clone, |c| database::devtool_engines(c, rec)),
        "CAR-QT-001" => clone.map_or_else(no_clone, |c| qt::qt6_only(c, rec)),
        "CAR-AI-002" => clone.map_or_else(no_clone, |c| ai::excluded(c, rec)),
        "CAR-MEDIA-001" => clone.map_or_else(no_clone, media::route_only),
        "CAR-MEDIA-002" => clone.map_or_else(no_clone, |c| media::capability_status(c, rec)),
        "CAR-MODEL-001" => clone.map_or_else(no_clone, |c| models::no_weights(c, rec)),
        "CAR-MODEL-002" => clone.map_or_else(no_clone, |c| models::pinned(c, rec)),
        "CAR-GPU-001" => clone.map_or_else(no_clone, hardware::vendor_neutral),
        "CAR-GPU-002" => Ok(not_tested(Reason::NotRun, "device detection has to run on the reference machine")),
        "CAR-PERF-001" => Ok(not_tested(Reason::NotRun, "performance measurements come from the reference machine")),
        "CAR-PERF-002" => clone.map_or_else(no_clone, |c| hardware::deferred_tests(c, rec)),
        "CAR-SEC-001" => vulnerabilities(&full, clone, sources, &config.advisory_jobs, rec),
        "CAR-SEC-002" => clone.map_or_else(no_clone, |c| security::no_secrets(c, rec)),
        "CAR-SEC-003" => match clone {
            Some(c) if !c.has("Cargo.toml") => Ok(not_applicable("no Rust code")),
            _ if config.clippy_jobs.is_empty() => Ok(not_tested(Reason::NotImplemented, "no Clippy job is configured for this repository")),
            _ => ci_rule(&full, clone, sources, &config.clippy_jobs, "Clippy", rec).map(security::no_panics),
        },
        "CAR-SEC-004" => clone.map_or_else(no_clone, |c| security::suppressions(c, rec)),
        "CAR-LIC-001" => match clone {
            Some(c) if !c.has("Cargo.lock") && !license::has_python_dependencies(c) => Ok(not_applicable("no dependency")),
            _ if config.licence_jobs.is_empty() => Ok(not_tested(Reason::NotImplemented, "no licence job is configured for this repository")),
            _ => ci_rule(&full, clone, sources, &config.licence_jobs, "dependency licences", rec)
                .map(|o| license::dependency_licences(o, clone.is_some_and(license::has_python_dependencies))),
        },
        "CAR-LIC-002" => ci_rule(&full, clone, sources, &config.asset_jobs, "assets", rec),
        "CAR-LIC-003" => clone.map_or_else(no_clone, |c| license::patent_register(c, rec)),
        "CAR-TEST-001" => ci_rule(&full, clone, sources, &config.test_jobs, "gates", rec),
        "CAR-TEST-002" => Ok(testing::coverage()),
        "CAR-TEST-003" => clone.map_or_else(no_clone, |c| repro::pinned_inputs(c, rec)),
        "CAR-PKG-001" => clone.map_or_else(no_clone, |c| packaging::formats(c, rec)),
        "CAR-PKG-002" => Ok(clone.map_or_else(|| blocked(Reason::NoAccess, "there is no local clone"), packaging::install)),
        "CAR-REL-001" => clone.map_or_else(no_clone, |c| release::f9_gate(c, owner, rec)),
        "CAR-REL-002" => match sources.github {
            Some(t) => release::published(t, &full, rec),
            None => offline(),
        },
        _ => Ok(not_tested(Reason::NotImplemented, "no collector for this rule yet")),
    }
}

/// A rule whose evidence is a CI job on the examined content; nothing is built here.
fn ci_rule(
    full: &str,
    clone: Option<&repo::Clone>,
    sources: &Sources<'_>,
    jobs: &[String],
    location: &str,
    rec: Recorder<'_>,
) -> Result<Outcome, AssuranceError> {
    if jobs.is_empty() {
        return Ok(not_applicable("no CI job is configured for this repository"));
    }
    let Some(transport) = sources.github else {
        return Ok(blocked(Reason::NoAccess, "the run has no GitHub access"));
    };
    let Some(clone) = clone else {
        return Ok(blocked(Reason::NoAccess, "there is no local clone"));
    };
    let parent = clone.same_tree_parent();
    let commits: Vec<&str> = std::iter::once(clone.head.as_str()).chain(parent.as_deref()).collect();
    ci_import::jobs_passed(transport, full, &commits, jobs, location, rec)
}

/// CAR-SEC-001: no open alert with a fix, and the advisory check of `cargo deny` where there is one.
fn vulnerabilities(full: &str, clone: Option<&repo::Clone>, sources: &Sources<'_>, jobs: &[String], rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let Some(c) = clone else {
        return Ok(blocked(Reason::NoAccess, "there is no local clone"));
    };
    if !c.has("Cargo.lock") && !license::has_python_dependencies(c) {
        return Ok(not_applicable("no dependency"));
    }
    let Some(transport) = sources.github else {
        return Ok(blocked(Reason::NoAccess, "the run has no GitHub access"));
    };
    let advisories = if jobs.is_empty() { None } else { Some(ci_rule(full, clone, sources, jobs, "advisories", rec)?) };
    // A failed advisory check stays a failure whether or not the alerts can be read.
    if let Some(failed @ Outcome::Fail { .. }) = advisories {
        return Ok(failed);
    }
    let alerts = match security::fixable_alerts(transport, full) {
        Ok(v) => v,
        Err(o) => return Ok(o),
    };
    if alerts.is_empty()
        && let Some(other) = advisories.filter(|o| !matches!(o, Outcome::Pass { .. }))
    {
        return Ok(other);
    }
    rec.verdict("report", &format!("{full} dependabot alerts"), "open alerts with a fixed version", &alerts, "vulnerabilities")
}

fn sarif_result(files: &[String], commit: &str, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let mut all = sarif::Sarif::default();
    for text in files {
        match sarif::parse(text) {
            Ok(one) => {
                all.tools.extend(one.tools);
                all.errors = all.errors.saturating_add(one.errors);
                all.others = all.others.saturating_add(one.others);
            }
            Err(e) => return Ok(blocked(Reason::Partial, e.to_string())),
        }
    }
    let checked = format!("SARIF of {commit}: tools {:?}, {} error(s), {} other result(s)", all.tools, all.errors, all.others);
    let problems: Vec<String> = if all.errors == 0 { Vec::new() } else { vec![format!("{} result(s) of level error", all.errors)] };
    rec.verdict("sarif", "SARIF files", &checked, &problems, "SARIF")
}
