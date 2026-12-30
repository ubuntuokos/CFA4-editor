//! `cfa4-system-helper`: the only way CFA4 changes the system (ADR-0018, CFA4-SETTINGS-HW-003 R1).
//!
//! ```text
//! cfa4-system-helper status|check [--component ID] [--root DIR]
//! cfa4-system-helper plan --component ID [--undo] [--root DIR]
//! cfa4-system-helper apply|disable|uninstall --component ID --plan FILE --digest SHA256 [--root DIR] [--dry-run]
//! ```
//!
//! `status`, `check` and `plan` run without root. `apply` (and `disable` / `uninstall`, which
//! apply an undo plan) run as root through `pkexec` only: the helper takes the user from
//! `PKEXEC_UID`, never from its caller, makes the plan again itself and runs it only when it is
//! byte for byte the plan the user approved and its SHA-256 matches. Every command comes from a
//! closed table ([`allowed`]); a failed step rolls back the steps before it. Each step goes to the
//! journal (`logger -t cfa4-system-helper`) and the state file ([`state`]). Output is one JSON
//! object; errors are JSON too, never a panic.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod components;
pub mod deck_rule;
pub mod postgres;
pub mod secret_vault;
pub mod state;
pub mod sys;

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use components::{Ctx, GPU_ACCESS, Plan, VAAPI_DRIVERS};

/// Largest plan file read.
pub const MAX_PLAN_BYTES: u64 = 64 * 1024;

/// The packages the helper may install or remove.
pub const PACKAGES: &[&str] = &["intel-media-va-driver", "mesa-va-drivers"];
/// The groups the helper may add a user to.
pub const GROUPS: &[&str] = &["render", "video"];

/// The program behind each command name: absolute paths only, nothing from `PATH`.
pub fn program(name: &str) -> Option<&'static str> {
    match name {
        "gpasswd" => Some("/usr/bin/gpasswd"),
        "apt-get" => Some("/usr/bin/apt-get"),
        "udevadm" => Some("/usr/bin/udevadm"),
        "systemctl" => Some("/usr/bin/systemctl"),
        "cfa4-db-setup" => Some(postgres::DB_SETUP),
        _ => None,
    }
}

/// Whether `argv` is one of the commands the helper may run (the closed list of ADR-0018 §3).
pub fn allowed(argv: &[String]) -> bool {
    let a: Vec<&str> = argv.iter().map(String::as_str).collect();
    match a.as_slice() {
        ["gpasswd", "-a" | "-d", user, group] => sys::valid_name(user) && GROUPS.contains(group),
        // the PostgreSQL component may install `postgresql` and `postgresql-<N>-pgvector` (N >= 18), never remove them
        ["apt-get", "install", "-y", "--no-install-recommends", pkgs @ ..] => {
            !pkgs.is_empty() && pkgs.iter().all(|p| PACKAGES.contains(p) || postgres::package_allowed(p))
        }
        ["apt-get", "remove", "-y", pkgs @ ..] => !pkgs.is_empty() && pkgs.iter().all(|p| PACKAGES.contains(p)),
        // the PostgreSQL cluster setup, for the user who approved the plan (never root or postgres)
        ["cfa4-db-setup", "--os-user", user] => sys::valid_name(user) && !matches!(*user, "root" | "postgres"),
        // the deck udev rule (AC-12): internal steps with a fixed file and content, and the reloads
        ["udev-rule", "install" | "remove"] => true,
        ["udevadm", "control", "--reload-rules"] | ["udevadm", "trigger", "--subsystem-match=hidraw", "--action=add"] => true,
        // optional LUKS2 + systemd-creds secret-vault hardening (ADR-0018 §9, D-SB2)
        ["secret-vault", "install" | "remove"] => true,
        ["systemctl", "daemon-reload"] => true,
        _ => false,
    }
}

/// Runs the commands of a plan. The real one starts programs; tests record.
pub trait Runner {
    fn run(&mut self, argv: &[String]) -> Result<(), String>;
    /// A line for the system journal (best effort).
    fn journal(&mut self, _text: &str) {}
}

/// Starts the program from [`program`] with a clean environment.
pub struct SystemRunner;

impl Runner for SystemRunner {
    fn run(&mut self, argv: &[String]) -> Result<(), String> {
        if !allowed(argv) {
            return Err(format!("command not on the helper's list: {}", argv.join(" ")));
        }
        let name = argv.first().ok_or("empty command")?;
        if name == "udev-rule" {
            let root = Path::new("/");
            return match argv.get(1).map(String::as_str) {
                Some("install") => deck_rule::install(root),
                Some("remove") => deck_rule::remove(root),
                _ => Err("unknown udev-rule step".into()),
            };
        }
        if name == "secret-vault" {
            let root = Path::new("/");
            return match argv.get(1).map(String::as_str) {
                Some("install") => secret_vault::install(root),
                Some("remove") => secret_vault::remove(root),
                _ => Err("unknown secret-vault step".into()),
            };
        }
        let prog = program(name).ok_or_else(|| format!("unknown program {name}"))?;
        let out = std::process::Command::new(prog)
            .args(argv.iter().skip(1))
            .env_clear()
            .env("PATH", "/usr/sbin:/usr/bin:/sbin:/bin")
            .env("LC_ALL", "C")
            .env("DEBIAN_FRONTEND", "noninteractive")
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("{prog}: {e}"))?;
        if out.status.success() {
            Ok(())
        } else {
            let err = String::from_utf8_lossy(&out.stderr);
            let tail: String = err.chars().rev().take(400).collect::<Vec<_>>().into_iter().rev().collect();
            Err(format!("{} failed ({}): {}", argv.join(" "), out.status, tail.trim()))
        }
    }

    fn journal(&mut self, text: &str) {
        let _ = std::process::Command::new("/usr/bin/logger")
            .args(["-t", "cfa4-system-helper", "--", text])
            .env_clear()
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}

/// Runs nothing (dry run, or tests that do not need file mutations).
pub struct NoRunner;

impl Runner for NoRunner {
    fn run(&mut self, argv: &[String]) -> Result<(), String> {
        if allowed(argv) { Ok(()) } else { Err(format!("command not on the helper's list: {}", argv.join(" "))) }
    }
}

/// Runs only the helper's internal file steps against a fake `--root` directory, never spawning
/// external host programs.
pub struct FakeRootRunner {
    root: PathBuf,
}

impl FakeRootRunner {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }
}

impl Runner for FakeRootRunner {
    fn run(&mut self, argv: &[String]) -> Result<(), String> {
        if !allowed(argv) {
            return Err(format!("command not on the helper's list: {}", argv.join(" ")));
        }
        match (argv.first().map(String::as_str), argv.get(1).map(String::as_str)) {
            (Some("udev-rule"), Some("install")) => deck_rule::install(&self.root),
            (Some("udev-rule"), Some("remove")) => deck_rule::remove(&self.root),
            (Some("secret-vault"), Some("install")) => secret_vault::install(&self.root),
            (Some("secret-vault"), Some("remove")) => secret_vault::remove(&self.root),
            _ => Ok(()),
        }
    }
}

/// The parsed command line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub verb: String,
    pub component: Option<String>,
    pub root: PathBuf,
    pub dry_run: bool,
    pub undo: bool,
    pub plan_file: Option<PathBuf>,
    pub digest: Option<String>,
}

pub const VERBS: &[&str] = &["status", "check", "plan", "apply", "disable", "uninstall"];

pub fn parse_args(args: &[String]) -> Result<Options, String> {
    let mut it = args.iter();
    let verb = it.next().ok_or("missing verb (status, check, plan, apply, disable, uninstall)")?.clone();
    if !VERBS.contains(&verb.as_str()) {
        return Err(format!("unknown verb: {verb}"));
    }
    let mut o = Options { verb, component: None, root: PathBuf::from("/"), dry_run: false, undo: false, plan_file: None, digest: None };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--component" => o.component = Some(it.next().ok_or("--component needs an id")?.clone()),
            "--root" => o.root = PathBuf::from(it.next().ok_or("--root needs a directory")?),
            "--plan" => o.plan_file = Some(PathBuf::from(it.next().ok_or("--plan needs a file")?)),
            "--digest" => o.digest = Some(it.next().ok_or("--digest needs a SHA-256")?.to_ascii_lowercase()),
            "--dry-run" => o.dry_run = true,
            "--undo" => o.undo = true,
            _ => return Err(format!("unknown argument: {a}")),
        }
    }
    if let Some(c) = &o.component
        && !components::known(c)
    {
        return Err(format!("unknown component: {c}"));
    }
    Ok(o)
}

/// Whether `root` is the real system.
pub fn real_root(root: &Path) -> bool {
    root == Path::new("/")
}

pub fn sha256_hex(text: &str) -> String {
    Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn now() -> String {
    chrono::DateTime::<chrono::Utc>::from(SystemTime::now()).to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// The user the helper acts for: `PKEXEC_UID` under pkexec, else the effective user.
pub fn context<'a>(root: &'a Path, pkexec_uid: Option<&str>, euid: Option<u32>) -> Result<Ctx<'a>, String> {
    let uid = match pkexec_uid {
        Some(v) => v.trim().parse::<u32>().map_err(|_| format!("PKEXEC_UID is not a user id: {v}"))?,
        None => euid.ok_or("cannot tell the user id of this process")?,
    };
    let user = sys::user_by_uid(root, uid).ok_or_else(|| format!("user id {uid} is not in /etc/passwd"))?;
    let session_gids = if euid == Some(uid) { sys::process_gids(root) } else { None };
    Ok(Ctx { root, user, session_gids })
}

fn component_list(o: &Options) -> Vec<String> {
    match &o.component {
        Some(c) => vec![c.clone()],
        None => components::COMPONENTS.iter().map(|c| c.to_string()).collect(),
    }
}

fn need_component(o: &Options) -> Result<String, String> {
    o.component.clone().ok_or_else(|| format!("{} needs --component", o.verb))
}

/// The undo verb of each component (ADR-0018 §5).
fn undo_verb(component: &str) -> Option<&'static str> {
    match component {
        GPU_ACCESS => Some("disable"),
        VAAPI_DRIVERS => Some("uninstall"),
        components::DECK_RULE => Some("disable"),
        components::SECRET_VAULT => Some("uninstall"),
        _ => None,
    }
}

/// The plan a verb runs: the apply plan, or the undo plan of what the helper did.
fn plan_for(ctx: &Ctx<'_>, component: &str, undo: bool) -> Result<Plan, String> {
    if undo {
        let st = state::load(ctx.root);
        components::undo_plan(ctx, component, &st.applied_for(component))
    } else {
        components::plan(ctx, component)
    }
}

/// Run one command line. Returns the exit status (0 ok, 1 error, 2 usage) and the JSON answer.
pub fn run(o: &Options, pkexec_uid: Option<&str>, euid: Option<u32>, runner: &mut dyn Runner) -> (u8, Value) {
    match run_inner(o, pkexec_uid, euid, runner) {
        Ok(v) => (0, v),
        Err(e) => (1, json!({"ok": false, "verb": o.verb, "error": e})),
    }
}

fn run_inner(o: &Options, pkexec_uid: Option<&str>, euid: Option<u32>, runner: &mut dyn Runner) -> Result<Value, String> {
    let ctx = context(&o.root, pkexec_uid, euid)?;
    match o.verb.as_str() {
        "check" | "status" => {
            let st = (o.verb == "status").then(|| state::load(&o.root));
            let mut out = Vec::new();
            for c in component_list(o) {
                let check = components::check(&ctx, &c)?;
                let mut v = json!({"check": check});
                if let Some(st) = &st {
                    v["applied"] = json!(st.applied.iter().filter(|a| a.component == c).collect::<Vec<_>>());
                    v["log"] = json!(st.log.iter().filter(|l| l.component == c).rev().take(20).collect::<Vec<_>>());
                }
                out.push(v);
            }
            Ok(json!({"ok": true, "verb": o.verb, "user": ctx.user.name, "components": out}))
        }
        "plan" => {
            let c = need_component(o)?;
            let plan = plan_for(&ctx, &c, o.undo)?;
            let text = plan.text();
            Ok(json!({"ok": true, "verb": "plan", "plan": plan, "text": text, "digest": sha256_hex(&text)}))
        }
        "apply" | "disable" | "uninstall" => execute(o, &ctx, euid, pkexec_uid.is_some(), runner),
        v => Err(format!("unknown verb: {v}")),
    }
}

fn execute(o: &Options, ctx: &Ctx<'_>, euid: Option<u32>, under_pkexec: bool, runner: &mut dyn Runner) -> Result<Value, String> {
    let c = need_component(o)?;
    let undo = o.verb != "apply";
    if undo && undo_verb(&c) != Some(o.verb.as_str()) {
        return Err(format!("{} does not apply to {c}", o.verb));
    }
    if real_root(&o.root) && !o.dry_run && (euid != Some(0) || !under_pkexec) {
        return Err("changing the system needs root through pkexec (cfa4-system-helper is started by CFA4 after your approval)".into());
    }
    let approved = read_plan(o)?;
    let digest = o.digest.clone().ok_or("--digest is missing")?;
    let fresh = plan_for(ctx, &c, undo)?;
    let fresh_text = fresh.text();
    let mut st = state::load(&o.root);
    let at = now();
    if sha256_hex(&approved) != digest || approved != fresh_text {
        st.log(&at, &c, "refused", "the plan changed since it was approved");
        if !o.dry_run {
            state::save(&o.root, &st)?;
        }
        return Err("the plan changed since it was approved: check and plan again".into());
    }
    if fresh.actions.iter().any(|a| !allowed(&a.argv)) {
        return Err("the plan holds a command that is not on the helper's list".into());
    }
    if o.dry_run {
        let would: Vec<String> = fresh.actions.iter().map(|a| a.argv.join(" ")).collect();
        return Ok(json!({"ok": true, "verb": o.verb, "component": c, "dryRun": true, "wouldRun": would}));
    }
    let done = match run_actions(&c, &fresh.actions, undo, runner, &mut st, &at) {
        Ok(done) => done,
        Err((e, rolled)) => {
            state::save(&o.root, &st)?;
            return Ok(json!({"ok": false, "verb": o.verb, "component": c, "error": e, "rolledBack": rolled}));
        }
    };
    if undo {
        st.applied.retain(|a| a.component != c);
    } else {
        st.applied.extend(done.iter().map(|a| state::Applied { component: c.clone(), at: at.clone(), action: a.clone() }));
    }
    state::save(&o.root, &st)?;
    let after = components::check(ctx, &c)?;
    Ok(json!({
        "ok": true, "verb": o.verb, "component": c,
        "done": done.iter().map(|a| a.describe.clone()).collect::<Vec<_>>(),
        "logoutNeeded": fresh.logout_needed, "check": after,
    }))
}

/// Run `actions` in order, logging each into `st`. On a failure the steps already done are undone
/// in reverse order; the error comes back with the undo commands that ran.
pub fn run_actions(
    component: &str,
    actions: &[components::Action],
    undo: bool,
    runner: &mut dyn Runner,
    st: &mut state::StateFile,
    at: &str,
) -> Result<Vec<components::Action>, (String, Vec<String>)> {
    let mut done: Vec<components::Action> = Vec::new();
    for action in actions {
        runner.journal(&format!("{component}: {} ({})", action.describe, action.argv.join(" ")));
        if let Err(e) = runner.run(&action.argv) {
            st.log(at, component, "failed", e.clone());
            let mut rolled = Vec::new();
            for d in done.iter().rev() {
                if let Some(u) = &d.undo {
                    let r = runner.run(u);
                    st.log(at, component, "rollback", format!("{} ({})", u.join(" "), if r.is_ok() { "ok" } else { "failed" }));
                    rolled.push(u.join(" "));
                }
            }
            runner.journal(&format!("{component}: failed, rolled back: {e}"));
            return Err((e, rolled));
        }
        st.log(at, component, if undo { "undo" } else { "apply" }, action.argv.join(" "));
        done.push(action.clone());
    }
    Ok(done)
}

fn read_plan(o: &Options) -> Result<String, String> {
    use std::io::Read;
    let p = o.plan_file.as_ref().ok_or("--plan is missing")?;
    let f = std::fs::File::open(p).map_err(|e| format!("{}: {e}", p.display()))?;
    let mut text = String::new();
    f.take(MAX_PLAN_BYTES).read_to_string(&mut text).map_err(|e| format!("{}: {e}", p.display()))?;
    Ok(text.trim_end().to_string())
}
