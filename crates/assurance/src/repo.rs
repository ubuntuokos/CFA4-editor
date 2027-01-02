//! Checks of a local clone, read from the commit `HEAD` through `git` object commands only: no
//! file of the clone is run, and uncommitted changes are not examined.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use crate::collect::{Recorder, blocked, not_applicable};
use crate::{AssuranceError, Outcome, Reason};

/// The largest file of a clone that is read.
const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;

/// A clone at its `HEAD` commit.
#[derive(Debug)]
pub struct Clone {
    dir: PathBuf,
    pub head: String,
    /// Path to the object of `HEAD` that holds it.
    files: BTreeMap<String, String>,
}

fn git(dir: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let output = Command::new("git").arg("-C").arg(dir).args(args).output().ok()?;
    output.status.success().then_some(output.stdout)
}

fn line(dir: &Path, args: &[&str]) -> Option<String> {
    Some(String::from_utf8(git(dir, args)?).ok()?.trim().to_owned()).filter(|s| !s.is_empty())
}

impl Clone {
    pub fn open(dir: &Path) -> Option<Clone> {
        let head = line(dir, &["rev-parse", "--verify", "HEAD^{commit}"])?;
        let list = git(dir, &["ls-tree", "-r", "-z", "--full-tree", &head])?;
        // `<mode> <type> <object>\t<path>`
        let files = list
            .split(|b| *b == 0)
            .filter_map(|row| {
                let row = String::from_utf8_lossy(row);
                let (entry, path) = row.split_once('\t')?;
                Some((path.to_owned(), entry.split(' ').nth(2)?.to_owned()))
            })
            .collect();
        Some(Clone { dir: dir.to_path_buf(), head, files })
    }

    /// The second parent of a merge commit whose content is the same as `HEAD`: CI results of
    /// that commit are results for this content.
    pub fn same_tree_parent(&self) -> Option<String> {
        let parent = line(&self.dir, &["rev-parse", "--verify", "--quiet", &format!("{}^2", self.head)])?;
        let tree = |commit: &str| line(&self.dir, &["rev-parse", "--verify", &format!("{commit}^{{tree}}")]);
        (tree(&parent)? == tree(&self.head)?).then_some(parent)
    }

    pub fn has(&self, path: &str) -> bool {
        self.files.contains_key(path)
    }

    pub fn files(&self) -> impl Iterator<Item = &str> {
        self.files.keys().map(String::as_str)
    }

    /// Every committed path with the id of its content.
    pub fn objects(&self) -> impl Iterator<Item = (&str, &str)> {
        self.files.iter().map(|(path, id)| (path.as_str(), id.as_str()))
    }

    /// The text of a committed file; `None` when it is missing, too large or not UTF-8.
    pub fn text(&self, path: &str) -> Option<String> {
        if !self.has(path) {
            return None;
        }
        let object = format!("{}:{path}", self.head);
        let size: u64 = line(&self.dir, &["cat-file", "-s", &object])?.parse().ok()?;
        if size > MAX_FILE_BYTES {
            return None;
        }
        String::from_utf8(git(&self.dir, &["cat-file", "blob", &object])?).ok()
    }

    /// The lines of committed files under `paths` that match the extended regular expression,
    /// as `(path, line number, text)`; `None` when `git` could not search.
    pub fn grep(&self, pattern: &str, paths: &[&str]) -> Option<Vec<(String, u64, String)>> {
        let mut command = Command::new("git");
        command.arg("-C").arg(&self.dir).args(["grep", "-I", "-n", "-z", "-E", "-e", pattern, &self.head, "--"]).args(paths);
        let output = command.output().ok()?;
        // Status 1 means that nothing matched.
        if !matches!(output.status.code(), Some(0 | 1)) {
            return None;
        }
        let prefix = format!("{}:", self.head);
        let found = String::from_utf8_lossy(&output.stdout)
            .lines()
            .filter_map(|row| {
                let mut parts = row.strip_prefix(&prefix)?.splitn(3, '\0');
                Some((parts.next()?.to_owned(), parts.next()?.parse().ok()?, parts.next()?.to_owned()))
            })
            .collect();
        Some(found)
    }

    /// The first committed file under `paths` that names `term` as a whole word, in any case;
    /// `None` when `git` could not search.
    pub fn mentions(&self, term: &str, paths: &[&str]) -> Option<Option<String>> {
        let mut command = Command::new("git");
        command.arg("-C").arg(&self.dir).args(["grep", "-I", "-l", "-i", "-w", "-F", "-e", term, &self.head, "--"]).args(paths);
        let output = command.output().ok()?;
        // Status 1 means that nothing matched.
        if !matches!(output.status.code(), Some(0 | 1)) {
            return None;
        }
        let first = String::from_utf8_lossy(&output.stdout).lines().next().and_then(|l| l.split_once(':')).map(|(_, path)| path.to_owned());
        Some(first)
    }

    /// Names the commit in evidence.
    pub(crate) fn source(&self) -> String {
        format!("git {}", self.head)
    }
}

/// CAR-REPO-004: the files every repository must have.
pub fn structure(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let mut problems: Vec<String> = ["AGENTS.md", "CLAUDE.md", "README.md"].iter().filter(|f| !clone.has(f)).map(|f| format!("missing {f}")).collect();
    if !clone.files().any(|f| f.starts_with("LICENSE") || f.starts_with("COPYING")) {
        problems.push("missing a licence file".into());
    }
    rec.verdict("report", &clone.source(), "required root files", &problems, "root")
}

fn workflow(path: &str) -> bool {
    path.starts_with(".github/workflows/") && (path.ends_with(".yml") || path.ends_with(".yaml"))
}

/// Whether a `uses:` value names one fixed content.
fn pinned(action: &str) -> bool {
    if action.starts_with("./") {
        return true;
    }
    if action.starts_with("docker://") {
        return action.contains("@sha256:");
    }
    action.rsplit_once('@').is_some_and(|(_, r)| r.len() == 40 && r.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// CAR-REPO-002: every action a workflow uses is pinned to a commit SHA.
pub fn pinned_actions(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let mut problems = Vec::new();
    let mut read = 0usize;
    for path in clone.files().filter(|f| workflow(f)) {
        let Some(text) = clone.text(path) else {
            return Ok(blocked(Reason::Partial, format!("cannot read {path}")));
        };
        read += 1;
        for (number, row) in text.lines().enumerate() {
            let row = row.trim_start().trim_start_matches("- ");
            let Some(value) = row.strip_prefix("uses:") else { continue };
            let action = value.split('#').next().unwrap_or_default().trim().trim_matches(['"', '\'']);
            if !pinned(action) {
                problems.push(format!("{path}:{}: {action}", number + 1));
            }
        }
    }
    if read == 0 {
        return Ok(not_applicable("the repository has no workflow"));
    }
    rec.verdict("report", &clone.source(), &format!("{read} workflow file(s)"), &problems, ".github/workflows")
}

/// CAR-REPO-007: a pinned FFmpeg archive is named with a fixed tag and its SHA-256 (R5.11).
pub fn ffmpeg_pin(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    const PATH: &str = "packaging/ffmpeg-version.env";
    if !clone.has(PATH) {
        return Ok(not_applicable("the repository pins no FFmpeg archive"));
    }
    let Some(text) = clone.text(PATH) else {
        return Ok(blocked(Reason::Partial, format!("cannot read {PATH}")));
    };
    let values: Vec<(&str, &str)> = text.lines().filter(|l| !l.trim_start().starts_with('#')).filter_map(|l| l.split_once('=')).collect();
    let mut problems = Vec::new();
    if values.iter().any(|(_, v)| v.to_ascii_lowercase().contains("latest")) {
        problems.push("a value refers to `latest`".to_owned());
    }
    let hash = |v: &str| v.trim().trim_matches('"').len() == 64 && v.trim().trim_matches('"').bytes().all(|b| b.is_ascii_hexdigit());
    if !values.iter().any(|(k, v)| k.contains("SHA256") && hash(v)) {
        problems.push("no SHA-256 value".to_owned());
    }
    rec.verdict("report", &clone.source(), PATH, &problems, PATH)
}

/// The relative link targets of a Markdown text (`[..](target)`), outside code blocks.
fn links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut fenced = false;
    for row in text.lines() {
        if row.trim_start().starts_with("```") {
            fenced = !fenced;
        }
        if fenced {
            continue;
        }
        // Text between backticks is code, not a link.
        for (index, part) in row.split('`').enumerate() {
            if index % 2 == 1 {
                continue;
            }
            for tail in part.split("](").skip(1) {
                let Some((target, _)) = tail.split_once(')') else { continue };
                let target = target.split(['#', ' ']).next().unwrap_or_default();
                if !target.is_empty() && !target.contains(':') {
                    out.push(target.to_owned());
                }
            }
        }
    }
    out
}

/// `target` seen from the folder of `from`; `None` when it leaves the repository.
fn resolve(from: &str, target: &str) -> Option<String> {
    let mut parts: Vec<String> = match target.strip_prefix('/') {
        Some(_) => Vec::new(),
        None => Path::new(from).parent()?.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect(),
    };
    for component in Path::new(target.trim_start_matches('/')).components() {
        match component {
            Component::Normal(name) => parts.push(name.to_string_lossy().into_owned()),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(parts.join("/"))
}

/// The documents that carry the rules of a repository.
fn rule_document(path: &str) -> bool {
    matches!(path, "AGENTS.md" | "CLAUDE.md" | "VISION.md" | "README.md" | "docs/coordination.md" | "docs/licensing.md" | "docs/architecture.md")
        || (path.starts_with("docs/rules/") && path.ends_with(".md"))
}

/// CAR-DOC-001: no dead relative link in the rule documents.
pub fn dead_links(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let mut problems = Vec::new();
    let mut read = 0usize;
    for path in clone.files().filter(|f| rule_document(f)) {
        let Some(text) = clone.text(path) else {
            return Ok(blocked(Reason::Partial, format!("cannot read {path}")));
        };
        read += 1;
        for target in links(&text) {
            let found = resolve(path, &target)
                .is_some_and(|t| t.is_empty() || clone.has(&t) || clone.files().any(|f| f.strip_prefix(t.as_str()).is_some_and(|r| r.starts_with('/'))));
            if !found {
                problems.push(format!("{path} -> {target}"));
            }
        }
    }
    if read == 0 {
        return Ok(not_applicable("the repository has no rule document"));
    }
    // The same dead target linked twice in a document is one problem.
    problems.sort();
    problems.dedup();
    rec.verdict("report", &clone.source(), &format!("{read} rule document(s)"), &problems, "rule documents")
}

fn plan_like(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    let numbered = name.starts_with("CFA4-")
        && name.ends_with(".md")
        && name.bytes().collect::<Vec<_>>().windows(4).any(|w| matches!(w, [b'-', a, b, c] if a.is_ascii_digit() && b.is_ascii_digit() && c.is_ascii_digit()));
    path.starts_with("docs/plans/") || path.starts_with("plan/") || numbered
}

/// CAR-DOC-002: plans and reports live only in the plans repository (R1.14d).
pub fn plans_elsewhere(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let problems: Vec<String> = clone.files().filter(|f| plan_like(f)).map(str::to_owned).collect();
    rec.verdict("report", &clone.source(), "tracked file names", &problems, "plan files")
}

/// CAR-DOC-003, for the plans repository: every root plan is in the index and has a change log.
pub fn one_plan_per_project(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let Some(index) = clone.text("README.md") else {
        return Ok(blocked(Reason::Partial, "cannot read README.md"));
    };
    let mut problems = Vec::new();
    let mut read = 0usize;
    for path in clone.files().filter(|f| !f.contains('/') && f.starts_with("CFA4-") && f.ends_with(".md")) {
        let Some(text) = clone.text(path) else {
            return Ok(blocked(Reason::Partial, format!("cannot read {path}")));
        };
        read += 1;
        if !index.contains(path) {
            problems.push(format!("{path}: not in the index"));
        }
        if !text.lines().any(|l| l.starts_with('#') && l.contains("Változásnapló")) {
            problems.push(format!("{path}: no change log chapter"));
        }
    }
    if read == 0 {
        return Ok(not_applicable("no plan file"));
    }
    rec.verdict("report", &clone.source(), &format!("{read} plan file(s)"), &problems, "plan index")
}

#[cfg(test)]
mod tests {
    use super::{links, pinned, plan_like, resolve};

    #[test]
    fn links_pins_and_plan_names() {
        assert_eq!(links("[a](docs/x.md#s) [w](https://e.org) `[c](no.md)`\n```\n[b](no.md)\n```"), ["docs/x.md"]);
        assert_eq!(resolve("docs/rules/a.md", "../licensing.md").as_deref(), Some("docs/licensing.md"));
        assert_eq!(resolve("README.md", "../other"), None);
        assert!(pinned("actions/checkout@0123456789012345678901234567890123456789") && !pinned("actions/checkout@v4"));
        assert!(plan_like("docs/plans/x.json") && plan_like("CFA4-AUDIT-001.md") && !plan_like("docs/rules/platform.md"));
    }
}
