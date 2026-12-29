//! Settings ▸ Hardware & Devices ▸ System Settings (root) (CFA4-SETTINGS-HW-003 R2, ADR-0018):
//! the serve side of `cfa4-system-helper`.
//!
//! - `system.components` – every component's check and what the helper applied (`status`, no root).
//! - `system.plan` `{component, undo?}` – the plan, its text and SHA-256 (`plan`, no root). The
//!   text is kept here; `system.apply` runs only the plan the user saw.
//! - `system.apply` / `system.disable` / `system.uninstall` `{component, digest}` – start
//!   `pkexec /usr/libexec/cfa4/cfa4-system-helper <verb> …` on its own thread (the password dialog
//!   must not stop the editor) and answer `{"started": true, "job": n}` at once; the helper's JSON
//!   arrives later as the event `systemHelperDone` `{job, component, verb, result}`. Without pkexec,
//!   the installed helper or its polkit action (a developer build) the answer says so and nothing runs.
//!
//! The editor never runs as root and never passes a user name: the helper takes it from `PKEXEC_UID`.

use std::collections::HashMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use serde_json::{Value, json};
use sha2::Digest;

/// Where the package installs the helper; pkexec runs only this path (the polkit action names it).
pub const INSTALLED_HELPER: &str = "/usr/libexec/cfa4/cfa4-system-helper";
pub const PKEXEC: &str = "/usr/bin/pkexec";
pub const POLKIT_ACTION: &str = "/usr/share/polkit-1/actions/org.cfa4.system-helper.policy";
/// Largest helper answer read.
const MAX_ANSWER: usize = 1024 * 1024;
/// Component ids the helper knows (its own list decides; this only keeps junk out of the argv).
const COMPONENTS: &[&str] = &["gpu-access", "vaapi-drivers", "npu-check"];
/// Components that are not on the Settings root page: a client asks for one by id (`system.components`
/// with `component`, `system.plan`, `system.apply`, `system.disable`). The deck udev rule (AC-12,
/// AC-09) belongs to the Controller Devices page. The `postgresql` component (CFA4-DATA-PG-001 §2.8 PG-V3):
/// the server the task queue and the AI features need, asked for by id.
const ON_DEMAND: &[&str] = &["deck-udev-rule", "postgresql"];

/// The plans shown to the user, by `component` + `undo`: (text, digest).
static PLANS: Mutex<Option<HashMap<String, (String, String)>>> = Mutex::new(None);
/// Finished helper runs waiting to be sent as events.
static DONE: Mutex<Vec<Value>> = Mutex::new(Vec::new());
static NEXT_JOB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// The helper used without root: next to this program (a checkout's target dir), else installed.
pub fn helper_path() -> Option<PathBuf> {
    if let Ok(p) = std::env::var("CFA4_SYSTEM_HELPER")
        && Path::new(&p).is_file()
    {
        return Some(PathBuf::from(p));
    }
    let beside = std::env::current_exe().ok().and_then(|e| e.parent().map(|d| d.join("cfa4-system-helper")));
    beside.filter(|p| p.is_file()).or_else(|| Path::new(INSTALLED_HELPER).is_file().then(|| PathBuf::from(INSTALLED_HELPER)))
}

fn component(params: &Value) -> Result<String, String> {
    let c = params.get("component").and_then(Value::as_str).ok_or("component is missing")?;
    if COMPONENTS.contains(&c) || ON_DEMAND.contains(&c) { Ok(c.to_string()) } else { Err(format!("unknown component: {c}")) }
}

fn key(component: &str, undo: bool) -> String {
    format!("{component}:{}", if undo { "undo" } else { "apply" })
}

/// Run the helper without root and parse its JSON answer.
fn helper(helper: &Path, args: &[&str]) -> Result<Value, String> {
    let out = Command::new(helper).args(args).stdin(Stdio::null()).output().map_err(|e| format!("{}: {e}", helper.display()))?;
    parse_answer(&out.stdout)
}

fn parse_answer(stdout: &[u8]) -> Result<Value, String> {
    let bytes = stdout.get(..stdout.len().min(MAX_ANSWER)).unwrap_or_default();
    serde_json::from_slice::<Value>(bytes).map_err(|e| format!("the helper's answer is not JSON: {e}"))
}

/// `system.components`. With `component` (an on-demand id) only that component is checked.
pub fn components(params: &Value) -> Value {
    let wanted = params.get("component").and_then(Value::as_str).filter(|c| ON_DEMAND.contains(c));
    let Some(h) = helper_path() else {
        return wanted.map_or_else(not_found, not_found_one);
    };
    let args: Vec<&str> = match wanted {
        Some(c) => vec!["status", "--component", c],
        None => vec!["status"],
    };
    match helper(&h, &args) {
        Ok(v) => with_install(v),
        Err(e) => json!({"ok": false, "error": e, "components": [], "install": install_state()}),
    }
}

fn not_found() -> Value {
    let components: Vec<Value> = COMPONENTS
        .iter()
        .map(|c| json!({"check": {"component": c, "state": "not_checked", "details": ["cfa4-system-helper is not installed"], "guidance": [], "can_apply": false}}))
        .collect();
    json!({"ok": false, "error": "cfa4-system-helper is not installed", "components": components, "install": install_state()})
}

fn not_found_one(component: &str) -> Value {
    let check = json!({"component": component, "state": "not_checked", "details": ["cfa4-system-helper is not installed"], "guidance": [], "can_apply": false});
    json!({"ok": false, "error": "cfa4-system-helper is not installed", "components": [{"check": check}], "install": install_state()})
}

/// Whether changes can run here: pkexec, the installed helper and its polkit action.
pub fn install_state() -> Value {
    let missing: Vec<&str> = [(PKEXEC, "pkexec"), (INSTALLED_HELPER, "cfa4-system-helper"), (POLKIT_ACTION, "polkit action")]
        .iter()
        .filter(|(p, _)| !Path::new(p).is_file())
        .map(|(_, n)| *n)
        .collect();
    json!({"canApply": missing.is_empty(), "missing": missing})
}

fn with_install(mut v: Value) -> Value {
    if let Some(o) = v.as_object_mut() {
        o.insert("install".into(), install_state());
    }
    v
}

/// `system.plan`.
pub fn plan(params: &Value) -> Result<Value, String> {
    let c = component(params)?;
    let undo = params.get("undo").and_then(Value::as_bool).unwrap_or(false);
    let h = helper_path().ok_or("cfa4-system-helper is not installed")?;
    let mut args = vec!["plan", "--component", c.as_str()];
    if undo {
        args.push("--undo");
    }
    let v = helper(&h, &args)?;
    if v.get("ok") != Some(&Value::Bool(true)) {
        return Err(v.get("error").and_then(Value::as_str).unwrap_or("the helper refused").to_string());
    }
    let text = v.get("text").and_then(Value::as_str).ok_or("the plan has no text")?.to_string();
    let digest = sha256_hex(&text);
    if v.get("digest").and_then(Value::as_str) != Some(digest.as_str()) {
        return Err("the helper's digest does not match its plan".into());
    }
    let mut plans = PLANS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    plans.get_or_insert_with(HashMap::new).insert(key(&c, undo), (text, digest));
    Ok(v)
}

pub fn sha256_hex(text: &str) -> String {
    sha2::Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

/// `system.apply`, `system.disable`, `system.uninstall`.
pub fn start(verb: &str, params: &Value) -> Result<Value, String> {
    let c = component(params)?;
    let undo = verb != "apply";
    let digest = params.get("digest").and_then(Value::as_str).ok_or("digest is missing: show the plan first")?.to_ascii_lowercase();
    let text = {
        let plans = PLANS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        match plans.as_ref().and_then(|p| p.get(&key(&c, undo))) {
            Some((text, d)) if *d == digest => text.clone(),
            Some(_) => return Err("this is not the plan you were shown: show the plan again".into()),
            None => return Err("show the plan first".into()),
        }
    };
    let install = install_state();
    if install["canApply"] != Value::Bool(true) {
        let missing: Vec<&str> = install["missing"].as_array().map(|a| a.iter().filter_map(Value::as_str).collect()).unwrap_or_default();
        return Err(format!("system changes are not available in this build (missing: {}); nothing was run", missing.join(", ")));
    }
    let file = write_plan(&text)?;
    let job = NEXT_JOB.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    let verb = verb.to_string();
    let spawned = std::thread::Builder::new().name("cfa4-system-helper".into()).spawn(move || {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run_pkexec(&verb, &c, &file, &digest)))
            .unwrap_or_else(|_| json!({"ok": false, "error": "internal error"}));
        let _ = std::fs::remove_file(&file);
        DONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push(json!({
            "event": "systemHelperDone", "job": job, "component": c, "verb": verb, "result": result,
        }));
    });
    spawned.map_err(|e| format!("cannot start the helper: {e}"))?;
    Ok(json!({"started": true, "job": job}))
}

fn run_pkexec(verb: &str, component: &str, file: &Path, digest: &str) -> Value {
    let plan = file.display().to_string();
    let out = Command::new(PKEXEC).args([INSTALLED_HELPER, verb, "--component", component, "--plan", &plan, "--digest", digest]).stdin(Stdio::null()).output();
    match out {
        // 126: the user dismissed the password dialog; 127: not authorized
        Ok(o) if matches!(o.status.code(), Some(126 | 127)) => {
            json!({"ok": false, "cancelled": true, "error": "not authorized: the password dialog was cancelled or refused"})
        }
        Ok(o) => parse_answer(&o.stdout).unwrap_or_else(|e| json!({"ok": false, "error": e})),
        Err(e) => json!({"ok": false, "error": format!("{PKEXEC}: {e}")}),
    }
}

/// The approved plan in a private file the helper reads (as root) and compares.
fn write_plan(text: &str) -> Result<PathBuf, String> {
    use std::os::unix::fs::OpenOptionsExt;
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(std::env::temp_dir);
    let n = NEXT_JOB.load(std::sync::atomic::Ordering::SeqCst);
    let path = dir.join(format!("cfa4-system-plan-{}-{n}.json", std::process::id()));
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    f.write_all(text.as_bytes()).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(path)
}

/// Finished helper runs, as events (the serve loop sends them).
pub fn upkeep() -> Vec<Value> {
    std::mem::take(&mut *DONE.lock().unwrap_or_else(std::sync::PoisonError::into_inner))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_needs_the_plan_the_user_saw() {
        assert!(start("apply", &json!({"component": "gpu-access"})).unwrap_err().contains("digest"));
        assert!(start("apply", &json!({"component": "gpu-access", "digest": "00"})).unwrap_err().contains("show the plan first"));
        assert!(start("apply", &json!({"component": "rm -rf", "digest": "00"})).unwrap_err().contains("unknown component"));
        let text = r#"{"component":"vaapi-drivers"}"#;
        PLANS.lock().unwrap().get_or_insert_with(HashMap::new).insert(key("vaapi-drivers", false), (text.into(), sha256_hex(text)));
        assert!(start("apply", &json!({"component": "vaapi-drivers", "digest": "ff"})).unwrap_err().contains("not the plan you were shown"));
        // the right plan: on a machine without the installed helper nothing runs and the answer says why
        if install_state()["canApply"] != json!(true) {
            let e = start("apply", &json!({"component": "vaapi-drivers", "digest": sha256_hex(text)})).unwrap_err();
            assert!(e.contains("not available in this build") && e.contains("nothing was run"), "{e}");
        }
    }

    #[test]
    fn components_always_answers_every_component() {
        let v = components(&json!({}));
        let ids: Vec<&str> = v["components"].as_array().unwrap().iter().filter_map(|c| c["check"]["component"].as_str()).collect();
        assert_eq!(ids, COMPONENTS);
        assert!(v["install"]["canApply"].is_boolean());
    }

    #[test]
    fn the_deck_rule_is_known_but_not_on_the_root_page() {
        assert_eq!(component(&json!({"component": "deck-udev-rule"})).unwrap(), "deck-udev-rule");
        assert!(component(&json!({"component": "deck-udev-rule; rm"})).is_err());
        let one = components(&json!({"component": "deck-udev-rule"}));
        let ids: Vec<&str> = one["components"].as_array().unwrap().iter().filter_map(|c| c["check"]["component"].as_str()).collect();
        assert_eq!(ids, ["deck-udev-rule"]);
        // a component that is not on demand is not selectable: the root page's list stays whole
        let all = components(&json!({"component": "gpu-access"}));
        assert_eq!(all["components"].as_array().unwrap().len(), COMPONENTS.len());
        assert!(start("apply", &json!({"component": "deck-udev-rule"})).unwrap_err().contains("digest"));
    }

    #[test]
    fn answers_are_parsed_or_refused() {
        assert_eq!(parse_answer(br#"{"ok":true}"#).unwrap(), json!({"ok": true}));
        assert!(parse_answer(b"pkexec: not found").is_err());
    }
}
