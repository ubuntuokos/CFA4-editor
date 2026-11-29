//! Read-only access to the file registry (plan, section 2.4):
//! `<root>/<input_sha256>/{manifest.json, state.jsonl, reports/<report_id>.json}`. Never written from here.
//! Layout per the approved P1 sheet (F2) and the D1 intake: `state.jsonl` is append-only, one JSON
//! transition per line (`seq`, `from`, `to`, `at`, `actor_kind`, `reason`); a damaged line is skipped.
//! The display name is the optional top-level `name` of `manifest.json`.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{Gate, Report, State};
use crate::{Result, SkillError, is_skill_id};

const MAX_FILE: u64 = 4 * 1024 * 1024;
const MAX_SKILLS: usize = 10_000;
const MAX_REPORTS: usize = 200;
const MAX_TRANSITIONS: usize = 10_000;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Transition {
    pub seq: u64,
    #[serde(default)]
    pub from: Option<State>,
    pub to: State,
    pub at: String,
    #[serde(default)]
    pub actor_kind: String,
    #[serde(default)]
    pub reason: String,
}

/// One row of the skill list.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub state: State,
    pub gate: Option<Gate>,
    pub last_report: Option<String>,
    pub last_scan_at: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Filter {
    pub state: Option<State>,
    pub gate: Option<Gate>,
    /// Case-insensitive substring of the name.
    pub text: Option<String>,
}

pub struct Registry {
    root: PathBuf,
}

fn bad(msg: impl Into<String>) -> SkillError {
    SkillError::RegistryInvalid(msg.into())
}

/// A regular file (never a symlink) of at most [`MAX_FILE`] bytes.
fn read_small(path: &Path) -> Result<Vec<u8>> {
    let md = fs::symlink_metadata(path).map_err(|e| bad(format!("{}: {e}", path.display())))?;
    if !md.file_type().is_file() || md.len() > MAX_FILE {
        return Err(bad(format!("{} is not a plain small file", path.display())));
    }
    let mut buf = Vec::new();
    fs::File::open(path).and_then(|f| f.take(MAX_FILE + 1).read_to_end(&mut buf)).map_err(|e| bad(format!("{}: {e}", path.display())))?;
    if buf.len() as u64 > MAX_FILE {
        return Err(bad("file grew while reading"));
    }
    Ok(buf)
}

fn is_plain_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_dir())
}

impl Registry {
    pub fn new(root: impl Into<PathBuf>) -> Registry {
        Registry { root: root.into() }
    }

    fn skill_dir(&self, id: &str) -> Result<PathBuf> {
        if !is_skill_id(id) {
            return Err(SkillError::SkillNotFound);
        }
        let d = self.root.join(id);
        if is_plain_dir(&d) { Ok(d) } else { Err(SkillError::SkillNotFound) }
    }

    /// The transitions of a skill from `state.jsonl`, oldest first; damaged lines are skipped.
    fn transitions(dir: &Path) -> Result<Vec<Transition>> {
        let bytes = read_small(&dir.join("state.jsonl"))?;
        let text = String::from_utf8_lossy(&bytes);
        let mut t: Vec<Transition> = text.lines().filter(|l| !l.trim().is_empty()).take(MAX_TRANSITIONS).filter_map(|l| serde_json::from_str(l).ok()).collect();
        if t.is_empty() {
            return Err(bad("state.jsonl has no valid transitions"));
        }
        t.sort_by_key(|x| x.seq);
        Ok(t)
    }

    fn state(&self, dir: &Path) -> Result<(String, State)> {
        let t = Self::transitions(dir)?;
        let last = t.last().ok_or_else(|| bad("state.jsonl has no transitions"))?;
        let name = read_small(&dir.join("manifest.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
            .and_then(|v| v.get("name").and_then(|n| n.as_str()).map(|n| n.chars().filter(|c| !c.is_control()).take(256).collect::<String>()))
            .unwrap_or_default();
        Ok((name, last.to))
    }

    /// Every valid report of a skill, newest first.
    fn reports(&self, dir: &Path) -> Result<Vec<Report>> {
        let rd = dir.join("reports");
        if !is_plain_dir(&rd) {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for (n, entry) in fs::read_dir(&rd).map_err(|e| bad(format!("reports: {e}")))?.enumerate() {
            if n >= MAX_REPORTS {
                break;
            }
            let Ok(entry) = entry else { continue };
            let p = entry.path();
            if p.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            // A bad report is skipped, never trusted and never fatal for the list.
            let Ok(bytes) = read_small(&p) else { continue };
            let Ok(v) = serde_json::from_slice(&bytes) else { continue };
            if let Ok(r) = Report::from_value(&v) {
                out.push(r);
            }
        }
        out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then_with(|| b.report_id.cmp(&a.report_id)));
        Ok(out)
    }

    /// The skill list; a broken entry is left out, not an error.
    pub fn list(&self, filter: &Filter) -> Result<Vec<Summary>> {
        let rd = match fs::read_dir(&self.root) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(bad(format!("registry root: {e}"))),
        };
        let needle = filter.text.as_deref().map(str::to_lowercase);
        let mut out = Vec::new();
        for (n, entry) in rd.enumerate() {
            if n >= MAX_SKILLS {
                break;
            }
            let Ok(entry) = entry else { continue };
            let Some(id) = entry.file_name().to_str().map(str::to_owned) else { continue };
            if !is_skill_id(&id) || !is_plain_dir(&entry.path()) {
                continue;
            }
            let dir = entry.path();
            let Ok((name, state)) = self.state(&dir) else { continue };
            let latest = self.reports(&dir).ok().and_then(|mut r| if r.is_empty() { None } else { Some(r.swap_remove(0)) });
            let s = Summary {
                id,
                name,
                state,
                gate: latest.as_ref().map(|r| r.gate),
                last_report: latest.as_ref().map(|r| r.report_id.clone()),
                last_scan_at: latest.as_ref().map(|r| r.created_at.clone()),
            };
            let keep = filter.state.is_none_or(|x| x == s.state)
                && filter.gate.is_none_or(|g| Some(g) == s.gate)
                && needle.as_ref().is_none_or(|t| s.name.to_lowercase().contains(t.as_str()));
            if keep {
                out.push(s);
            }
        }
        out.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
        Ok(out)
    }

    /// The newest valid report of a skill.
    pub fn latest_report(&self, id: &str) -> Result<Report> {
        let dir = self.skill_dir(id)?;
        let mut r = self.reports(&dir)?;
        if r.is_empty() { Err(SkillError::SkillNotFound) } else { Ok(r.swap_remove(0)) }
    }

    /// The transitions of a skill, oldest first.
    pub fn history(&self, id: &str) -> Result<Vec<Transition>> {
        Self::transitions(&self.skill_dir(id)?)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use serde_json::json;

    use super::*;

    pub(crate) fn temp_dir(tag: &str) -> PathBuf {
        static N: AtomicU32 = AtomicU32::new(0);
        let d = std::env::temp_dir().join(format!("cfa4-skills-{tag}-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed)));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).expect("temp dir");
        d
    }

    fn put(root: &Path, id: &str, name: &str, to: &str, gate: &str, at: &str) {
        let dir = root.join(id);
        fs::create_dir_all(dir.join("reports")).expect("dirs");
        let st = format!(
            "{}\n{}\nnot a json line\n",
            json!({"seq": 1, "from": null, "to": "imported", "at": "2026-11-28T19:00:00Z"}),
            json!({"seq": 2, "from": "imported", "to": to, "at": "2026-11-28T19:05:00Z"})
        );
        fs::write(dir.join("state.jsonl"), st).expect("state");
        fs::write(dir.join("manifest.json"), json!({"name": name}).to_string()).expect("manifest");
        let mut r = crate::model::tests::report_json();
        r["input_sha256"] = json!(id);
        r["gate"] = json!(gate);
        r["created_at"] = json!(at);
        r["report_id"] = json!(format!("r-{at}"));
        r["incomplete"] = json!(gate == "REVIEW");
        fs::write(dir.join("reports").join(format!("{at}.json")), r.to_string()).expect("report");
    }

    #[test]
    fn list_filter_and_latest() {
        let root = temp_dir("list");
        let (a, b) = ("a".repeat(64), "b".repeat(64));
        put(&root, &a, "alpha", "approved", "PASS", "2026-11-28T20:00:00Z");
        put(&root, &a, "alpha", "approved", "WARN", "2026-11-28T21:00:00Z");
        put(&root, &b, "beta", "review", "REVIEW", "2026-11-28T20:00:00Z");
        let reg = Registry::new(&root);
        let all = reg.list(&Filter::default()).expect("list");
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].name, "alpha");
        assert_eq!(all[0].gate, Some(Gate::Warn), "newest report wins");
        let f = Filter { state: Some(State::Review), ..Filter::default() };
        assert_eq!(reg.list(&f).expect("list").len(), 1);
        let f = Filter { text: Some("ALP".into()), ..Filter::default() };
        assert_eq!(reg.list(&f).expect("list")[0].id, a);
        assert_eq!(reg.latest_report(&b).expect("report").gate, Gate::Review);
        assert_eq!(reg.history(&a).expect("history").len(), 2);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn hostile_registry_is_survived() {
        let root = temp_dir("hostile");
        assert!(Registry::new(root.join("missing")).list(&Filter::default()).expect("empty").is_empty());
        let id = "c".repeat(64);
        fs::create_dir_all(root.join(&id)).expect("dir");
        fs::write(root.join(&id).join("state.jsonl"), b"not json\n").expect("state");
        fs::create_dir_all(root.join("not-an-id")).expect("dir");
        let reg = Registry::new(&root);
        assert!(reg.list(&Filter::default()).expect("list").is_empty(), "a broken entry is left out");
        for bad_id in ["../etc", "", &"C".repeat(64), "abc"] {
            assert_eq!(reg.latest_report(bad_id).unwrap_err(), SkillError::SkillNotFound);
        }
        let _ = fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_entry_is_not_followed() {
        let root = temp_dir("link");
        let outside = temp_dir("link-out");
        let id = "d".repeat(64);
        put(&outside, &id, "evil", "approved", "PASS", "2026-11-28T20:00:00Z");
        std::os::unix::fs::symlink(outside.join(&id), root.join(&id)).expect("symlink");
        let reg = Registry::new(&root);
        assert!(reg.list(&Filter::default()).expect("list").is_empty());
        assert_eq!(reg.latest_report(&id).unwrap_err(), SkillError::SkillNotFound);
        let _ = fs::remove_dir_all(&root);
        let _ = fs::remove_dir_all(&outside);
    }
}
