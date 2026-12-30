//! The repository audit: which check gives the result of which rule, for the configured
//! repositories (`config/assurance/repos.json`, plan 6.1).

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;

use crate::collect::{Recorder, blocked, not_applicable, not_tested};
use crate::github::Transport;
use crate::{AssuranceError, Outcome, Reason, RuleSet, Run, RunBuilder, RunMeta, ci_import, repo, sarif};

/// The profile that selects the repository rules.
pub const PROFILE: &str = "repo";

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RepoConfig {
    pub name: String,
    #[serde(default)]
    pub required_checks: Vec<String>,
    #[serde(default)]
    pub quality_jobs: Vec<String>,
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

/// What a run looks at.
#[derive(Default)]
pub struct Sources<'a> {
    /// Repository name to its local clone.
    pub clones: BTreeMap<String, PathBuf>,
    /// `None` runs without the network.
    pub github: Option<&'a dyn Transport>,
    /// Repository name to the text of SARIF files of its `HEAD`.
    pub sarif: BTreeMap<String, Vec<String>>,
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
    let selected = rules.selected(PROFILE)?;
    let mut builder = RunBuilder::new(rules, meta, selected.clone())?;
    for repo_config in chosen {
        for id in &selected {
            let outcome = check(id, &config.owner, repo_config, clones.get(&repo_config.name), sources, rec)?;
            let fingerprint = None;
            builder.add(id, &repo_config.name, outcome, fingerprint)?;
        }
    }
    builder.finish()
}

fn check(id: &str, owner: &str, config: &RepoConfig, clone: Option<&repo::Clone>, sources: &Sources<'_>, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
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
                ci_import::quality_jobs(t, &full, &commits, &config.quality_jobs, rec)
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
        _ => Ok(not_tested(Reason::NotImplemented, "no collector for this rule yet")),
    }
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
