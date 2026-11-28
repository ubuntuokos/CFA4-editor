//! Agent-skill management commands (`skill.*`), CFA4-DEV-NVIDIA-SKILLEVALUATOR-001 work package P1.
//!
//! A thin facade over [`cfa4_skills`]: `skill.list` and `skill.report` read the file registry
//! directly (so they work without Python); every other command calls the Python `skillqa` entry point
//! through the supervised runner. The policy and the gate live only there. Mutating commands that
//! change what a skill may do (`activate`, `quarantine`, `release`) need `confirm: true`, so neither
//! an agent nor the MCP can do them unnoticed (FINAL 1.1, 5.7). Runtime failures come back as
//! `{"ok":false,"code":…,"detail":…}` (the shape of `cfa4_audit`), never as a panic.
//!
//! Configuration (environment): `CFA4_SKILLS_DIR` (registry root; default
//! `$XDG_DATA_HOME/cfa4/skills` or `~/.local/share/cfa4/skills`) and `CFA4_SKILLQA_CMD` (program and
//! leading arguments, whitespace separated; default `python3 -m cfa4_devtools.skillqa`).
//! Known limit: a command blocks until the entry point returns or its timeout passes; running it as a
//! background task belongs to the Qt6 integration (P3).

use std::path::PathBuf;

use cfa4_skills::model::{Gate, State};
use cfa4_skills::registry::{Filter, Registry};
use cfa4_skills::runner::Runner;
use cfa4_skills::{SkillError, is_skill_id};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p};
use crate::{EngineError, Result};

pub struct Config {
    pub root: PathBuf,
    pub runner: Runner,
}

impl Config {
    pub fn from_env() -> Result<Config> {
        let root = match (std::env::var_os("CFA4_SKILLS_DIR"), std::env::var_os("XDG_DATA_HOME"), std::env::var_os("HOME")) {
            (Some(d), _, _) if !d.is_empty() => PathBuf::from(d),
            (_, Some(x), _) if !x.is_empty() => PathBuf::from(x).join("cfa4/skills"),
            (_, _, Some(h)) if !h.is_empty() => PathBuf::from(h).join(".local/share/cfa4/skills"),
            _ => return Err(EngineError::Other("the skill registry folder is unknown: set CFA4_SKILLS_DIR".into())),
        };
        let runner = match std::env::var("CFA4_SKILLQA_CMD") {
            Ok(c) if !c.trim().is_empty() => {
                let mut parts = c.split_whitespace().map(str::to_owned);
                match parts.next() {
                    Some(prog) => Runner::new(prog, parts.collect()),
                    None => Runner::default_entry(),
                }
            }
            _ => Runner::default_entry(),
        };
        Ok(Config { root, runner })
    }
}

fn fail(e: &SkillError) -> Value {
    json!({"ok": false, "code": e.code(), "detail": e.to_string()})
}

fn id_p(cmd: &str, p: &Value) -> Result<String> {
    match str_p(p, "id") {
        Some(i) if is_skill_id(i) => Ok(i.to_owned()),
        _ => Err(bad(cmd, "`id` must be the 64-character lower-case SHA-256 id of a skill")),
    }
}

fn confirmed(cmd: &str, p: &Value) -> Result<()> {
    if bool_p(p, "confirm") == Some(true) { Ok(()) } else { Err(bad(cmd, "this changes what a skill may do: pass `confirm: true`")) }
}

fn text_p(cmd: &str, p: &Value, k: &str, max: usize) -> Result<Option<String>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if !s.is_empty() && s.len() <= max && !s.contains('\0') => Ok(Some(s.clone())),
        _ => Err(bad(cmd, format!("`{k}` must be a non-empty string of at most {max} bytes"))),
    }
}

fn enum_p<T: serde::de::DeserializeOwned>(cmd: &str, p: &Value, k: &str) -> Result<Option<T>> {
    match p.get(k) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => serde_json::from_value(v.clone()).map(Some).map_err(|_| bad(cmd, format!("`{k}` has an unknown value"))),
    }
}

fn via_runner(cfg: &Config, verb: &str, args: Vec<String>) -> Value {
    match cfg.runner.run(verb, &args) {
        Ok(env) => json!({"ok": env.ok, "code": env.code, "detail": env.detail, "data": env.data}),
        Err(e) => fail(&e),
    }
}

/// Run one `skill.*` command against a configuration (the testable core).
pub fn dispatch(cfg: &Config, cmd: &str, p: &Value) -> Result<Value> {
    let reg = Registry::new(&cfg.root);
    let flag = |k: &str, v: String| vec![format!("--{k}"), v];
    match cmd {
        "skill.list" => {
            let f = Filter { state: enum_p::<State>(cmd, p, "state")?, gate: enum_p::<Gate>(cmd, p, "gate")?, text: text_p(cmd, p, "text", 256)? };
            Ok(match reg.list(&f) {
                Ok(l) => json!({"ok": true, "data": {"skills": l}}),
                Err(e) => fail(&e),
            })
        }
        "skill.report" => {
            let id = id_p(cmd, p)?;
            let fmt = text_p(cmd, p, "format", 8)?.unwrap_or_else(|| "json".into());
            match fmt.as_str() {
                "json" => Ok(match reg.latest_report(&id) {
                    Ok(r) => json!({"ok": true, "data": {"report": r}}),
                    Err(e) => fail(&e),
                }),
                "md" => Ok(via_runner(cfg, "report", [flag("id", id), flag("format", "md".into())].concat())),
                _ => Err(bad(cmd, "`format` must be `json` or `md`")),
            }
        }
        "skill.import" => {
            let path = text_p(cmd, p, "path", 4096)?.ok_or_else(|| bad(cmd, "`path` is required"))?;
            let mut a = flag("path", path);
            if let Some(o) = text_p(cmd, p, "origin", 1024)? {
                a.extend(flag("origin", o));
            }
            Ok(via_runner(cfg, "import", a))
        }
        "skill.validate" => {
            let mode = text_p(cmd, p, "mode", 16)?.unwrap_or_else(|| "quick".into());
            if !["quick", "full", "security", "compat", "revalidate"].contains(&mode.as_str()) {
                return Err(bad(cmd, "`mode` must be quick, full, security, compat or revalidate"));
            }
            Ok(via_runner(cfg, "validate", [flag("id", id_p(cmd, p)?), flag("mode", mode)].concat()))
        }
        "skill.scan" => Ok(via_runner(cfg, "scan", flag("id", id_p(cmd, p)?))),
        "skill.gate" => Ok(via_runner(cfg, "gate", flag("id", id_p(cmd, p)?))),
        "skill.activate" => {
            let id = id_p(cmd, p)?;
            confirmed(cmd, p)?;
            let mut a = [flag("id", id), vec!["--confirm".into()]].concat();
            if let Some(r) = text_p(cmd, p, "override_reason", 2048)? {
                a.extend(flag("override-reason", r));
            }
            Ok(via_runner(cfg, "activate", a))
        }
        "skill.deactivate" => Ok(via_runner(cfg, "deactivate", flag("id", id_p(cmd, p)?))),
        "skill.quarantine" => {
            let id = id_p(cmd, p)?;
            confirmed(cmd, p)?;
            let reason = text_p(cmd, p, "reason", 2048)?.ok_or_else(|| bad(cmd, "`reason` is required"))?;
            Ok(via_runner(cfg, "quarantine", [flag("id", id), vec!["--confirm".into()], flag("reason", reason)].concat()))
        }
        "skill.release" => {
            let id = id_p(cmd, p)?;
            confirmed(cmd, p)?;
            Ok(via_runner(cfg, "release", [flag("id", id), vec!["--confirm".into()]].concat()))
        }
        other => Err(EngineError::UnknownCommand(other.into())),
    }
}

fn run(cmd: &'static str, p: &Value) -> Result<Value> {
    dispatch(&Config::from_env()?, cmd, p)
}

macro_rules! skill_cmd {
    ($id:literal, $label:literal, $params:literal) => {
        CommandSpec { id: $id, label: $label, menu: &[], shortcut: None, params: $params, enabled: always, run: |_s, p| run($id, p), journal: false }
    };
}

/// The commands of plan section 4 (the menu path is data decided with the Qt6 panel, P3).
pub fn commands() -> Vec<CommandSpec> {
    vec![
        skill_cmd!(
            "skill.list",
            "List Skills",
            r#"{"state":imported|validated|approved|review|blocked|quarantined|active|disabled?,"gate":PASS|WARN|REVIEW|BLOCK?,"text":str?}"#
        ),
        skill_cmd!("skill.report", "Skill Report", r#"{"id":sha256,"format":json|md?}"#),
        skill_cmd!("skill.import", "Import Skill…", r#"{"path":str,"origin":str?}"#),
        skill_cmd!("skill.validate", "Validate Skill", r#"{"id":sha256,"mode":quick|full|security|compat|revalidate?}"#),
        skill_cmd!("skill.scan", "Scan Skill", r#"{"id":sha256}"#),
        skill_cmd!("skill.gate", "Skill Quality Gate", r#"{"id":sha256}"#),
        skill_cmd!("skill.activate", "Activate Skill", r#"{"id":sha256,"confirm":true,"override_reason":str?}"#),
        skill_cmd!("skill.deactivate", "Deactivate Skill", r#"{"id":sha256}"#),
        skill_cmd!("skill.quarantine", "Quarantine Skill", r#"{"id":sha256,"confirm":true,"reason":str}"#),
        skill_cmd!("skill.release", "Release Skill From Quarantine", r#"{"id":sha256,"confirm":true}"#),
    ]
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn cfg(script: &str, root: &str) -> Config {
        Config { root: PathBuf::from(root), runner: Runner::new("sh", vec!["-c".into(), script.into(), "fake".into()]) }
    }

    const ID: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn every_command_is_registered_and_dispatchable() {
        for c in commands() {
            assert!(crate::commands::find(c.id).is_some(), "{} missing from the registry", c.id);
        }
        assert_eq!(commands().len(), 10);
    }

    #[test]
    fn dangerous_commands_need_confirm() {
        let c = cfg("exit 9", "/nonexistent");
        for (cmd, p) in [("skill.activate", json!({"id": ID})), ("skill.quarantine", json!({"id": ID, "reason": "x"})), ("skill.release", json!({"id": ID}))] {
            assert!(matches!(dispatch(&c, cmd, &p), Err(EngineError::BadParams { .. })), "{cmd}");
        }
        assert!(matches!(dispatch(&c, "skill.quarantine", &json!({"id": ID, "confirm": true})), Err(EngineError::BadParams { .. })), "reason is required");
    }

    #[test]
    fn bad_params_are_refused_before_anything_runs() {
        let c = cfg("exit 9", "/nonexistent");
        for (cmd, p) in [
            ("skill.scan", json!({"id": "../etc/passwd"})),
            ("skill.scan", json!({})),
            ("skill.validate", json!({"id": ID, "mode": "everything"})),
            ("skill.import", json!({})),
            ("skill.import", json!({"path": ""})),
            ("skill.list", json!({"state": "bogus"})),
            ("skill.report", json!({"id": ID, "format": "pdf"})),
        ] {
            assert!(matches!(dispatch(&c, cmd, &p), Err(EngineError::BadParams { .. })), "{cmd} {p}");
        }
    }

    #[test]
    fn runner_commands_pass_flags_and_return_the_envelope() {
        let c = cfg(r#"printf '{"schema":"cfa4.skillqa.result/1","ok":true,"data":{"argv":"%s"}}' "$*""#, "/nonexistent");
        let r = dispatch(&c, "skill.activate", &json!({"id": ID, "confirm": true, "override_reason": "ok"})).expect("result");
        assert_eq!(r["ok"], true);
        let argv = r["data"]["argv"].as_str().expect("argv");
        assert!(argv.starts_with(&format!("activate --id {ID} --confirm --override-reason ok")), "{argv}");
        assert!(argv.ends_with("--json"));
    }

    #[test]
    fn a_crashing_entry_point_is_a_result_not_an_error() {
        let r = dispatch(&cfg("exit 2", "/nonexistent"), "skill.scan", &json!({"id": ID})).expect("result");
        assert_eq!(r["ok"], false);
        assert_eq!(r["code"], "SKILLQA_CRASHED");
        let r = dispatch(&cfg("echo {}", "/nonexistent"), "skill.gate", &json!({"id": ID})).expect("result");
        assert_eq!(r["code"], "SKILLQA_OUTPUT_INVALID");
    }

    #[test]
    fn list_and_report_read_the_registry_without_the_runner() {
        let root = std::env::temp_dir().join(format!("cfa4-engine-skills-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let dir = root.join(ID);
        fs::create_dir_all(dir.join("reports")).expect("dirs");
        fs::write(
            dir.join("state.json"),
            json!({"schema": "cfa4.skillqa.state/1", "name": "demo", "transitions": [{"seq": 1, "to": "validated", "at": "2026-11-28T20:00:00Z"}]}).to_string(),
        )
        .expect("state");
        let rep = json!({"schema": "cfa4.skillqa.report/1", "report_id": "r1", "input_sha256": ID, "origin": "local", "policy_version": "1", "scanner_version": "2.13.2", "coverage": "partial", "incomplete": true, "gate": "REVIEW", "state": "review", "created_at": "2026-11-28T20:00:00Z"});
        fs::write(dir.join("reports/r1.json"), rep.to_string()).expect("report");
        let c = cfg("exit 9", root.to_str().expect("utf8"));
        let l = dispatch(&c, "skill.list", &json!({"text": "dem"})).expect("list");
        assert_eq!(l["data"]["skills"][0]["name"], "demo");
        let r = dispatch(&c, "skill.report", &json!({"id": ID})).expect("report");
        assert_eq!(r["data"]["report"]["gate"], "REVIEW");
        let r = dispatch(&c, "skill.report", &json!({"id": "f".repeat(64)})).expect("report");
        assert_eq!(r["code"], "SKILL_NOT_FOUND");
        let _ = fs::remove_dir_all(&root);
    }
}
