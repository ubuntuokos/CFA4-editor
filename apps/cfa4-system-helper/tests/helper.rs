//! The helper on a fake root: checks, plans, the digest binding approval to execution, rollback,
//! undo of its own changes only, and the closed command list. No real `gpasswd` or `apt-get` runs:
//! the scripted runner edits the fake `/etc/group` and dpkg list as the real commands would.

use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
use std::path::Path;

use cfa4_system_helper::components::{Action, State};
use cfa4_system_helper::{Options, Runner, allowed, parse_args, run, run_actions, state};
use serde_json::Value;

const ALICE: u32 = 5000;

struct Fake {
    dir: tempfile::TempDir,
}

impl Fake {
    fn new() -> Fake {
        let f = Fake { dir: tempfile::tempdir().unwrap() };
        f.write("etc/passwd", &format!("root:x:0:0::/root:/bin/bash\nalice:x:{ALICE}:{ALICE}::/home/alice:/bin/bash\n"));
        f
    }
    fn root(&self) -> &Path {
        self.dir.path()
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.root().join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    /// A render node with mode 0660 owned by the test's own uid/gid; `/etc/group` names that gid `render`.
    fn render_node(&self, members: &str) -> u32 {
        self.write("dev/dri/renderD128", "");
        let p = self.root().join("dev/dri/renderD128");
        fs::set_permissions(&p, fs::Permissions::from_mode(0o660)).unwrap();
        let gid = fs::metadata(&p).unwrap().gid();
        self.write("etc/group", &format!("render:x:{gid}:{members}\nalice:x:{ALICE}:\n"));
        gid
    }
    fn gpu(&self, vendor: &str, driver: &str) {
        let dev = self.root().join("sys/class/drm/renderD128/device");
        fs::create_dir_all(&dev).unwrap();
        fs::write(dev.join("vendor"), vendor).unwrap();
        fs::write(dev.join("device"), "0x1234").unwrap();
        let target = self.root().join("sys/bus/pci/drivers").join(driver);
        fs::create_dir_all(&target).unwrap();
        symlink(&target, dev.join("driver")).unwrap();
    }
    fn opts(&self, args: &[&str]) -> Options {
        let mut a: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        a.push("--root".into());
        a.push(self.root().display().to_string());
        parse_args(&a).unwrap()
    }
}

/// Does what gpasswd / apt-get would do to the fake root, and can be told to fail a command.
struct Scripted<'a> {
    root: &'a Path,
    ran: Vec<String>,
    fail_on: Option<&'a str>,
}

impl Runner for Scripted<'_> {
    fn run(&mut self, argv: &[String]) -> Result<(), String> {
        assert!(allowed(argv), "not allowed: {argv:?}");
        let line = argv.join(" ");
        self.ran.push(line.clone());
        if self.fail_on.is_some_and(|f| line.contains(f)) {
            return Err(format!("{line}: simulated failure"));
        }
        let a: Vec<&str> = argv.iter().map(String::as_str).collect();
        match a.as_slice() {
            ["gpasswd", op, user, group] => {
                let p = self.root.join("etc/group");
                let text = fs::read_to_string(&p).unwrap();
                let out: Vec<String> = text
                    .lines()
                    .map(|l| {
                        let mut f: Vec<String> = l.split(':').map(str::to_string).collect();
                        if f[0] == *group {
                            let mut m: Vec<String> = f[3].split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
                            m.retain(|x| x != user);
                            if *op == "-a" {
                                m.push(user.to_string());
                            }
                            f[3] = m.join(",");
                        }
                        f.join(":")
                    })
                    .collect();
                fs::write(p, out.join("\n") + "\n").unwrap();
            }
            ["apt-get", "install", _, _, pkgs @ ..] => {
                for p in pkgs {
                    let list = self.root.join(format!("var/lib/dpkg/info/{p}.list"));
                    fs::create_dir_all(list.parent().unwrap()).unwrap();
                    fs::write(list, "").unwrap();
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn ok(r: (u8, Value)) -> Value {
    assert_eq!(r.0, 0, "{}", r.1);
    r.1
}

fn state_of(v: &Value) -> State {
    serde_json::from_value(v["components"][0]["check"]["state"].clone()).unwrap()
}

fn plan(fake: &Fake, component: &str, undo: bool, euid: u32) -> (String, String) {
    let mut args = vec!["plan", "--component", component];
    if undo {
        args.push("--undo");
    }
    let mut none = cfa4_system_helper::NoRunner;
    let v = ok(run(&fake.opts(&args), Some(&ALICE.to_string()), Some(euid), &mut none));
    let text = v["text"].as_str().unwrap().to_string();
    let file = fake.root().join(format!("plan-{component}-{undo}.json"));
    fs::write(&file, &text).unwrap();
    (file.display().to_string(), v["digest"].as_str().unwrap().to_string())
}

#[test]
fn gpu_access_missing_group_is_planned_applied_and_undone() {
    let fake = Fake::new();
    fake.render_node("");
    let mut none = cfa4_system_helper::NoRunner;
    let v = ok(run(&fake.opts(&["check", "--component", "gpu-access"]), Some("5000"), Some(0), &mut none));
    assert_eq!(state_of(&v), State::Missing);
    assert_eq!(v["components"][0]["check"]["details"][0], "/dev/dri/renderD128: needs group render");

    let (file, digest) = plan(&fake, "gpu-access", false, 0);
    let mut runner = Scripted { root: fake.root(), ran: Vec::new(), fail_on: None };
    let v = ok(run(&fake.opts(&["apply", "--component", "gpu-access", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(runner.ran, ["gpasswd -a alice render"]);
    assert_eq!(v["logoutNeeded"], true);
    assert_eq!(v["check"]["state"], "ok");
    assert_eq!(state::load(fake.root()).applied.len(), 1);

    // the user's session still lacks the group: pending logout
    fake.write("proc/self/status", "Name:\tx\nGroups:\t5000\n");
    let v = ok(run(&fake.opts(&["check", "--component", "gpu-access"]), None, Some(ALICE), &mut none));
    assert_eq!(state_of(&v), State::PendingLogout);

    // undo takes back exactly what the helper did; uninstall is not gpu-access's undo
    let (file, digest) = plan(&fake, "gpu-access", true, 0);
    let wrong = run(&fake.opts(&["uninstall", "--component", "gpu-access", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner);
    assert_eq!(wrong.0, 1);
    ok(run(&fake.opts(&["disable", "--component", "gpu-access", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(runner.ran.last().unwrap(), "gpasswd -d alice render");
    assert!(state::load(fake.root()).applied.is_empty());
    let v = ok(run(&fake.opts(&["check", "--component", "gpu-access"]), Some("5000"), Some(0), &mut none));
    assert_eq!(state_of(&v), State::Missing);
}

#[test]
fn a_changed_plan_is_refused() {
    let fake = Fake::new();
    fake.render_node("");
    let (file, digest) = plan(&fake, "gpu-access", false, 0);
    let tampered = fs::read_to_string(&file).unwrap().replace(r#""-a","alice","render""#, r#""-a","alice","video""#);
    assert!(tampered.contains("video"), "the tamper took: {tampered}");
    fs::write(&file, tampered).unwrap();
    let mut runner = Scripted { root: fake.root(), ran: Vec::new(), fail_on: None };
    let (code, v) = run(&fake.opts(&["apply", "--component", "gpu-access", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner);
    assert_eq!(code, 1);
    assert!(v["error"].as_str().unwrap().contains("changed since it was approved"), "{v}");
    assert!(runner.ran.is_empty());

    // the system changed between plan and apply: refused as well
    let (file, digest) = plan(&fake, "gpu-access", false, 0);
    fake.render_node("alice");
    let (code, _) = run(&fake.opts(&["apply", "--component", "gpu-access", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner);
    assert_eq!(code, 1);
    assert!(runner.ran.is_empty());
    assert_eq!(state::load(fake.root()).log.last().unwrap().event, "refused");
}

#[test]
fn a_failed_step_rolls_back_the_steps_before_it() {
    let fake = Fake::new();
    fake.write("etc/group", "render:x:900:\nvideo:x:901:\n");
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    let actions = vec![
        Action { describe: "render".into(), argv: s(&["gpasswd", "-a", "alice", "render"]), undo: Some(s(&["gpasswd", "-d", "alice", "render"])) },
        Action { describe: "video".into(), argv: s(&["gpasswd", "-a", "alice", "video"]), undo: Some(s(&["gpasswd", "-d", "alice", "video"])) },
    ];
    let mut runner = Scripted { root: fake.root(), ran: Vec::new(), fail_on: Some("-a alice video") };
    let mut st = state::StateFile::default();
    let (err, rolled) = run_actions("gpu-access", &actions, false, &mut runner, &mut st, "t").unwrap_err();
    assert!(err.contains("simulated failure"));
    assert_eq!(rolled, ["gpasswd -d alice render"]);
    assert_eq!(runner.ran, ["gpasswd -a alice render", "gpasswd -a alice video", "gpasswd -d alice render"]);
    assert_eq!(fs::read_to_string(fake.root().join("etc/group")).unwrap(), "render:x:900:\nvideo:x:901:\n");
    let events: Vec<&str> = st.log.iter().map(|l| l.event.as_str()).collect();
    assert_eq!(events, ["apply", "failed", "rollback"]);
}

#[test]
fn a_failed_apply_records_nothing_as_applied() {
    let fake = Fake::new();
    fake.render_node("");
    let (file, digest) = plan(&fake, "gpu-access", false, 0);
    let mut runner = Scripted { root: fake.root(), ran: Vec::new(), fail_on: Some("gpasswd -a") };
    let v = ok(run(&fake.opts(&["apply", "--component", "gpu-access", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(v["ok"], false);
    assert!(state::load(fake.root()).applied.is_empty());
    assert_eq!(state::load(fake.root()).log.last().unwrap().event, "failed");
}

#[test]
fn vaapi_plans_the_vendor_package_and_skips_nvidia() {
    let fake = Fake::new();
    fake.gpu("0x8086", "i915");
    let mut none = cfa4_system_helper::NoRunner;
    let v = ok(run(&fake.opts(&["check", "--component", "vaapi-drivers"]), Some("5000"), Some(0), &mut none));
    assert_eq!(state_of(&v), State::Missing);
    let (file, digest) = plan(&fake, "vaapi-drivers", false, 0);
    let mut runner = Scripted { root: fake.root(), ran: Vec::new(), fail_on: None };
    ok(run(&fake.opts(&["apply", "--component", "vaapi-drivers", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(runner.ran, ["apt-get install -y --no-install-recommends intel-media-va-driver"]);
    let (file, digest) = plan(&fake, "vaapi-drivers", true, 0);
    assert!(fs::read_to_string(&file).unwrap().contains("apt-get\",\"remove\",\"-y\",\"intel-media-va-driver"));
    let _ = digest;

    let nv = Fake::new();
    nv.gpu("0x10de", "nvidia");
    let v = ok(run(&nv.opts(&["check", "--component", "vaapi-drivers"]), Some("5000"), Some(0), &mut none));
    assert_eq!(state_of(&v), State::NotNeeded);
}

#[test]
fn npu_check_only_guides() {
    let fake = Fake::new();
    let dev = fake.root().join("sys/class/accel/accel0/device");
    fs::create_dir_all(&dev).unwrap();
    fs::write(dev.join("vendor"), "0x8086").unwrap();
    fs::write(dev.join("device"), "0x7d1d").unwrap();
    let target = fake.root().join("sys/bus/pci/drivers/intel_vpu");
    fs::create_dir_all(&target).unwrap();
    symlink(&target, dev.join("driver")).unwrap();
    fs::create_dir_all(fake.root().join("sys/module/intel_vpu")).unwrap();
    let mut none = cfa4_system_helper::NoRunner;
    let v = ok(run(&fake.opts(&["check", "--component", "npu-check"]), Some("5000"), Some(0), &mut none));
    assert_eq!(state_of(&v), State::Missing, "{v}");
    assert!(v["components"][0]["check"]["guidance"][0].as_str().unwrap().contains("linux-firmware"));
    let (code, _) = run(&fake.opts(&["plan", "--component", "npu-check"]), Some("5000"), Some(0), &mut none);
    assert_eq!(code, 1, "npu-check has no plan");
    fake.write("lib/firmware/intel/vpu/vpu_37xx_v1.bin", "x");
    let v = ok(run(&fake.opts(&["check", "--component", "npu-check"]), Some("5000"), Some(0), &mut none));
    assert_eq!(state_of(&v), State::Ok);
}

#[test]
fn the_real_system_needs_pkexec_and_the_list_is_closed() {
    let o = parse_args(&["apply".into(), "--component".into(), "gpu-access".into(), "--plan".into(), "/nonexistent".into(), "--digest".into(), "00".into()])
        .unwrap();
    let mut none = cfa4_system_helper::NoRunner;
    let me = fs::metadata("/proc/self").unwrap().uid();
    let (code, v) = run(&o, None, Some(me), &mut none);
    assert_eq!(code, 1);
    if me != 0 || std::env::var("PKEXEC_UID").is_err() {
        let e = v["error"].as_str().unwrap_or_default();
        assert!(e.contains("pkexec") || e.contains("not in /etc/passwd"), "{v}");
    }
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(allowed(&s(&["gpasswd", "-a", "alice", "render"])));
    assert!(!allowed(&s(&["gpasswd", "-a", "alice", "sudo"])));
    assert!(!allowed(&s(&["gpasswd", "-a", "-r", "render"])));
    assert!(!allowed(&s(&["apt-get", "install", "-y", "--no-install-recommends", "openssh-server"])));
    assert!(!allowed(&s(&["sh", "-c", "id"])));
    assert!(parse_args(&["apply".into(), "--component".into(), "gpu-unlock".into()]).is_err());
    assert!(parse_args(&["reboot".into()]).is_err());
}

#[test]
fn status_lists_every_component_without_root() {
    let fake = Fake::new();
    let mut none = cfa4_system_helper::NoRunner;
    let v = ok(run(&fake.opts(&["status"]), None, Some(ALICE), &mut none));
    let ids: Vec<&str> = v["components"].as_array().unwrap().iter().map(|c| c["check"]["component"].as_str().unwrap()).collect();
    assert_eq!(ids, ["gpu-access", "vaapi-drivers", "npu-check"]);
    assert_eq!(v["user"], "alice");
}

// --- AC-12: the udev rule of the adapter-driven decks ---

use cfa4_system_helper::deck_rule::{self, ETC_PATH, PACKAGE_PATH, RULE_TEXT, Status};

/// Does the helper's own file steps on the fake root; records the reloads.
struct DeckRunner<'a> {
    root: &'a Path,
    ran: Vec<String>,
}

impl Runner for DeckRunner<'_> {
    fn run(&mut self, argv: &[String]) -> Result<(), String> {
        assert!(allowed(argv), "not allowed: {argv:?}");
        self.ran.push(argv.join(" "));
        match argv.get(1).map(String::as_str) {
            Some("install") if argv[0] == "udev-rule" => deck_rule::install(self.root),
            Some("remove") if argv[0] == "udev-rule" => deck_rule::remove(self.root),
            _ => Ok(()),
        }
    }
}

fn etc(fake: &Fake) -> std::path::PathBuf {
    fake.root().join(ETC_PATH.trim_start_matches('/'))
}

#[test]
fn deck_rule_is_planned_written_and_undone() {
    let fake = Fake::new();
    assert_eq!(deck_rule::status(fake.root()), Status::Missing);
    let mut none = cfa4_system_helper::NoRunner;
    let v = ok(run(&fake.opts(&["check", "--component", "deck-udev-rule"]), Some("5000"), Some(0), &mut none));
    assert_eq!(state_of(&v), State::Missing);

    let (file, digest) = plan(&fake, "deck-udev-rule", false, 0);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#"["udev-rule","install"]"#) && text.contains("--reload-rules") && text.contains("idVendor"), "{text}");

    let mut runner = DeckRunner { root: fake.root(), ran: Vec::new() };
    let v = ok(run(&fake.opts(&["apply", "--component", "deck-udev-rule", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(runner.ran[0], "udev-rule install");
    assert_eq!(runner.ran.len(), 3);
    assert_eq!(v["check"]["state"], "ok");
    assert_eq!(fs::read_to_string(etc(&fake)).unwrap(), RULE_TEXT);
    assert_eq!(fs::metadata(etc(&fake)).unwrap().permissions().mode() & 0o777, 0o644);
    assert_eq!(deck_rule::status(fake.root()), Status::Installed);
    assert!(!etc(&fake).parent().unwrap().join(".71-cfa4-deck-adapters.rules.cfa4-tmp").exists());

    // nothing left to do now
    let (file2, _) = plan(&fake, "deck-udev-rule", false, 0);
    assert!(fs::read_to_string(file2).unwrap().contains("Nothing to do."));

    // undo removes the file first, then reloads udev; disable is its verb
    let (file, digest) = plan(&fake, "deck-udev-rule", true, 0);
    runner.ran.clear();
    ok(run(&fake.opts(&["disable", "--component", "deck-udev-rule", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(runner.ran[0], "udev-rule remove");
    assert!(runner.ran[1].contains("--reload-rules"));
    assert!(!etc(&fake).exists());
    assert!(state::load(fake.root()).applied.is_empty());
}

#[test]
fn deck_rule_is_not_written_when_the_package_has_it() {
    let fake = Fake::new();
    fake.write(PACKAGE_PATH.trim_start_matches('/'), RULE_TEXT);
    assert_eq!(deck_rule::status(fake.root()), Status::Packaged);
    let (file, _) = plan(&fake, "deck-udev-rule", false, 0);
    let text = fs::read_to_string(file).unwrap();
    assert!(text.contains(r#""actions":[]"#), "{text}");
}

#[test]
fn deck_rule_never_touches_a_file_that_is_not_cfa4s() {
    let fake = Fake::new();
    fake.write(ETC_PATH.trim_start_matches('/'), "# my own rule\n");
    assert_eq!(deck_rule::status(fake.root()), Status::Foreign);
    assert!(deck_rule::install(fake.root()).is_err());
    assert!(deck_rule::remove(fake.root()).is_err());
    assert_eq!(fs::read_to_string(etc(&fake)).unwrap(), "# my own rule\n");
    let mut none = cfa4_system_helper::NoRunner;
    let (code, v) = run(&fake.opts(&["plan", "--component", "deck-udev-rule"]), Some("5000"), Some(0), &mut none);
    assert_eq!(code, 1, "{v}");

    // a link is never followed or replaced
    let other = Fake::new();
    let secret = other.root().join("secret");
    fs::write(&secret, "keep").unwrap();
    let link = etc(&other);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&secret, &link).unwrap();
    assert_eq!(deck_rule::status(other.root()), Status::Foreign);
    assert!(deck_rule::install(other.root()).is_err());
    assert!(deck_rule::remove(other.root()).is_err());
    assert_eq!(fs::read_to_string(&secret).unwrap(), "keep");
}

#[test]
fn deck_rule_replaces_cfa4s_older_copy_only() {
    let fake = Fake::new();
    fake.write(ETC_PATH.trim_start_matches('/'), &format!("{}\nold line\n", deck_rule::MARKER));
    assert_eq!(deck_rule::status(fake.root()), Status::Outdated);
    deck_rule::install(fake.root()).unwrap();
    assert_eq!(fs::read_to_string(etc(&fake)).unwrap(), RULE_TEXT);
}

#[test]
fn deck_rule_steps_are_a_closed_list() {
    let a = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(allowed(&a(&["udev-rule", "install"])) && allowed(&a(&["udev-rule", "remove"])));
    assert!(!allowed(&a(&["udev-rule", "install", "/etc/passwd"])));
    assert!(!allowed(&a(&["udev-rule", "write", "x"])));
    assert!(allowed(&a(&["udevadm", "control", "--reload-rules"])));
    assert!(allowed(&a(&["udevadm", "trigger", "--subsystem-match=hidraw", "--action=add"])));
    assert!(!allowed(&a(&["udevadm", "trigger", "--action=add"])));
    assert!(!allowed(&a(&["udevadm", "control", "--reload-rules", "--debug"])));
    // the rule's content is fixed: the generated file with only uaccess rules for listed ids
    assert!(RULE_TEXT.lines().filter(|l| !l.starts_with('#') && !l.is_empty()).all(|l| l.contains("idProduct") && l.ends_with(r#"TAG+="uaccess""#)));
    let rules: String = RULE_TEXT.lines().filter(|l| !l.starts_with('#')).collect();
    assert!(!rules.contains("MODE") && !rules.contains("GROUP") && !rules.contains("OWNER"));
}

// --- ADR-0018 §9 / D-SB2: optional LUKS2 + systemd-creds secret-vault hardening ---

use cfa4_system_helper::secret_vault::{
    self, CONFIG_MODE, CONFIG_PATH, CONFIG_TEXT, CRED_DIR, DIR_MODE, KEY_CRED_PATH, LUKS_IMAGE_PATH, MOUNT_DIR, SERVICE_UNIT_PATH, SERVICE_UNIT_TEXT,
    Status as VaultStatus, TARGET_UNIT_PATH, TARGET_UNIT_TEXT, UNIT_MODE, VAULT_DIR,
};

struct VaultRunner<'a> {
    root: &'a Path,
    ran: Vec<String>,
}

impl Runner for VaultRunner<'_> {
    fn run(&mut self, argv: &[String]) -> Result<(), String> {
        assert!(allowed(argv), "not allowed: {argv:?}");
        self.ran.push(argv.join(" "));
        match (argv.first().map(String::as_str), argv.get(1).map(String::as_str)) {
            (Some("secret-vault"), Some("install")) => secret_vault::install(self.root),
            (Some("secret-vault"), Some("remove")) => secret_vault::remove(self.root),
            _ => Ok(()),
        }
    }
}

fn under_fake(fake: &Fake, rel: &str) -> std::path::PathBuf {
    fake.root().join(rel.trim_start_matches('/'))
}

#[test]
fn secret_vault_is_planned_installed_idempotent_and_uninstalled() {
    let fake = Fake::new();
    assert_eq!(secret_vault::status(fake.root()), VaultStatus::Missing);
    let mut none = cfa4_system_helper::NoRunner;
    let v = ok(run(&fake.opts(&["check", "--component", "secret-vault"]), Some("5000"), Some(0), &mut none));
    assert_eq!(state_of(&v), State::Missing);
    assert_eq!(v["components"][0]["check"]["can_apply"], true);

    let (file, digest) = plan(&fake, "secret-vault", false, 0);
    let text = fs::read_to_string(&file).unwrap();
    assert!(text.contains(r#"["secret-vault","install"]"#), "{text}");
    assert!(text.contains(r#"["systemctl","daemon-reload"]"#), "{text}");

    let mut runner = VaultRunner { root: fake.root(), ran: Vec::new() };
    let v = ok(run(&fake.opts(&["apply", "--component", "secret-vault", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(runner.ran, ["secret-vault install", "systemctl daemon-reload"]);
    assert_eq!(v["check"]["state"], "ok");
    assert_eq!(secret_vault::status(fake.root()), VaultStatus::Installed);

    // Strict permissions: 0700 on vault/mount/cred dirs, 0600 on vault.conf, 0644 on systemd units
    for d in [VAULT_DIR, MOUNT_DIR, CRED_DIR] {
        let m = fs::metadata(under_fake(&fake, d)).unwrap();
        assert!(m.is_dir(), "{d}");
        assert_eq!(m.permissions().mode() & 0o777, DIR_MODE, "{d}");
    }
    assert_eq!(fs::read_to_string(under_fake(&fake, CONFIG_PATH)).unwrap(), CONFIG_TEXT);
    assert_eq!(fs::metadata(under_fake(&fake, CONFIG_PATH)).unwrap().permissions().mode() & 0o777, CONFIG_MODE);
    assert_eq!(fs::read_to_string(under_fake(&fake, SERVICE_UNIT_PATH)).unwrap(), SERVICE_UNIT_TEXT);
    assert_eq!(fs::metadata(under_fake(&fake, SERVICE_UNIT_PATH)).unwrap().permissions().mode() & 0o777, UNIT_MODE);
    assert_eq!(fs::read_to_string(under_fake(&fake, TARGET_UNIT_PATH)).unwrap(), TARGET_UNIT_TEXT);
    assert_eq!(fs::metadata(under_fake(&fake, TARGET_UNIT_PATH)).unwrap().permissions().mode() & 0o777, UNIT_MODE);

    // status --component secret-vault shows ok and applied entry
    let st_v = ok(run(&fake.opts(&["status", "--component", "secret-vault"]), None, Some(ALICE), &mut none));
    assert_eq!(state_of(&st_v), State::Ok);
    assert_eq!(st_v["components"][0]["applied"].as_array().unwrap().len(), 2);

    // Idempotent: second plan has nothing to do, direct install() is also idempotent
    let (file2, _) = plan(&fake, "secret-vault", false, 0);
    assert!(fs::read_to_string(file2).unwrap().contains("Nothing to do."));
    secret_vault::install(fake.root()).unwrap();
    assert_eq!(secret_vault::status(fake.root()), VaultStatus::Installed);

    // Undo uses uninstall (not disable)
    let (file, digest) = plan(&fake, "secret-vault", true, 0);
    let wrong = run(&fake.opts(&["disable", "--component", "secret-vault", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner);
    assert_eq!(wrong.0, 1);

    runner.ran.clear();
    let v = ok(run(&fake.opts(&["uninstall", "--component", "secret-vault", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(runner.ran, ["secret-vault remove", "systemctl daemon-reload"]);
    assert_eq!(v["check"]["state"], "missing");
    assert_eq!(secret_vault::status(fake.root()), VaultStatus::Missing);
    assert!(!under_fake(&fake, CONFIG_PATH).exists());
    assert!(!under_fake(&fake, SERVICE_UNIT_PATH).exists());
    assert!(!under_fake(&fake, TARGET_UNIT_PATH).exists());
    assert!(!under_fake(&fake, VAULT_DIR).exists());
    assert!(!under_fake(&fake, CRED_DIR).exists());
    assert!(state::load(fake.root()).applied.is_empty());

    // Idempotent remove when already missing
    secret_vault::remove(fake.root()).unwrap();
}

#[test]
fn secret_vault_preserves_existing_container_and_key_on_remove() {
    let fake = Fake::new();
    secret_vault::install(fake.root()).unwrap();
    fs::write(under_fake(&fake, LUKS_IMAGE_PATH), b"fake-luks2-header").unwrap();
    fs::write(under_fake(&fake, KEY_CRED_PATH), b"fake-systemd-cred").unwrap();

    secret_vault::remove(fake.root()).unwrap();
    assert!(!under_fake(&fake, CONFIG_PATH).exists());
    assert!(!under_fake(&fake, SERVICE_UNIT_PATH).exists());
    assert!(!under_fake(&fake, TARGET_UNIT_PATH).exists());
    // User's encrypted vault image and credential remain untouched
    assert_eq!(fs::read(under_fake(&fake, LUKS_IMAGE_PATH)).unwrap(), b"fake-luks2-header");
    assert_eq!(fs::read(under_fake(&fake, KEY_CRED_PATH)).unwrap(), b"fake-systemd-cred");
}

#[test]
fn secret_vault_never_touches_foreign_file_or_symlink() {
    let fake = Fake::new();
    fake.write(CONFIG_PATH.trim_start_matches('/'), "# custom admin vault config\n");
    assert_eq!(secret_vault::status(fake.root()), VaultStatus::Foreign);
    assert!(secret_vault::install(fake.root()).is_err());
    assert!(secret_vault::remove(fake.root()).is_err());
    assert_eq!(fs::read_to_string(under_fake(&fake, CONFIG_PATH)).unwrap(), "# custom admin vault config\n");
    let mut none = cfa4_system_helper::NoRunner;
    let check_v = ok(run(&fake.opts(&["check", "--component", "secret-vault"]), Some("5000"), Some(0), &mut none));
    assert_eq!(check_v["components"][0]["check"]["can_apply"], false);
    let (code, v) = run(&fake.opts(&["plan", "--component", "secret-vault"]), Some("5000"), Some(0), &mut none);
    assert_eq!(code, 1, "{v}");

    // Symlink at a managed file path is refused and target is untouched
    let linked = Fake::new();
    let target = linked.root().join("outside-file");
    fs::write(&target, "keep-me").unwrap();
    let link = under_fake(&linked, SERVICE_UNIT_PATH);
    fs::create_dir_all(link.parent().unwrap()).unwrap();
    symlink(&target, &link).unwrap();
    assert_eq!(secret_vault::status(linked.root()), VaultStatus::Foreign);
    assert!(secret_vault::install(linked.root()).is_err());
    assert!(secret_vault::remove(linked.root()).is_err());
    assert_eq!(fs::read_to_string(&target).unwrap(), "keep-me");
}

#[test]
fn secret_vault_replaces_outdated_copy_and_tightens_permissions() {
    let fake = Fake::new();
    secret_vault::install(fake.root()).unwrap();
    // Simulate older CFA4 config and drifted permissions
    fs::write(under_fake(&fake, CONFIG_PATH), format!("{}\nschema = 0\n", secret_vault::MARKER)).unwrap();
    fs::set_permissions(under_fake(&fake, CONFIG_PATH), fs::Permissions::from_mode(0o644)).unwrap();
    fs::set_permissions(under_fake(&fake, CRED_DIR), fs::Permissions::from_mode(0o755)).unwrap();
    assert_eq!(secret_vault::status(fake.root()), VaultStatus::Outdated);

    secret_vault::install(fake.root()).unwrap();
    assert_eq!(secret_vault::status(fake.root()), VaultStatus::Installed);
    assert_eq!(fs::read_to_string(under_fake(&fake, CONFIG_PATH)).unwrap(), CONFIG_TEXT);
    assert_eq!(fs::metadata(under_fake(&fake, CONFIG_PATH)).unwrap().permissions().mode() & 0o777, CONFIG_MODE);
    assert_eq!(fs::metadata(under_fake(&fake, CRED_DIR)).unwrap().permissions().mode() & 0o777, DIR_MODE);
}

#[test]
fn secret_vault_host_tools_dry_run_and_closed_command_list() {
    let fake = Fake::new();
    assert!(!secret_vault::host_tools(fake.root()).cryptsetup);
    assert!(!secret_vault::host_tools(fake.root()).systemd_creds);
    fake.write("usr/sbin/cryptsetup", "");
    fake.write("usr/bin/systemd-creds", "");
    assert!(secret_vault::host_tools(fake.root()).cryptsetup);
    assert!(secret_vault::host_tools(fake.root()).systemd_creds);

    // Dry run writes nothing
    let (file, digest) = plan(&fake, "secret-vault", false, 0);
    let mut none = cfa4_system_helper::NoRunner;
    let v = ok(run(&fake.opts(&["apply", "--component", "secret-vault", "--plan", &file, "--digest", &digest, "--dry-run"]), Some("5000"), Some(0), &mut none));
    assert_eq!(v["dryRun"], true);
    assert_eq!(secret_vault::status(fake.root()), VaultStatus::Missing);

    // Closed command list
    let a = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(allowed(&a(&["secret-vault", "install"])));
    assert!(allowed(&a(&["secret-vault", "remove"])));
    assert!(allowed(&a(&["systemctl", "daemon-reload"])));
    assert!(!allowed(&a(&["secret-vault", "install", "/etc/passwd"])));
    assert!(!allowed(&a(&["secret-vault", "format"])));
    assert!(!allowed(&a(&["systemctl", "start", "cfa4-secret-vault.service"])));
    assert!(!allowed(&a(&["systemctl", "daemon-reload", "--user"])));
}

// --- PG-V3: the postgresql component (CFA4-DATA-PG-001 §2.8) ---

use cfa4_system_helper::components::{Ctx, Plan};
use cfa4_system_helper::postgres;

impl Fake {
    /// A server of this PostgreSQL major version (`/usr/lib/postgresql/<N>/bin/initdb`).
    fn pg_server(&self, major: u32) {
        self.write(&format!("usr/lib/postgresql/{major}/bin/initdb"), "");
    }
    /// alice's `~/.config/cfa4/db.toml`, which `cfa4-db-setup` writes.
    fn db_toml(&self) {
        self.write("home/alice/.config/cfa4/db.toml", "port = 5433\n");
    }
}

/// Records the commands and writes `db.toml` when `cfa4-db-setup` runs, as the real one does.
struct PgRunner<'a> {
    fake: &'a Fake,
    ran: Vec<String>,
}

impl Runner for PgRunner<'_> {
    fn run(&mut self, argv: &[String]) -> Result<(), String> {
        assert!(allowed(argv), "not allowed: {argv:?}");
        self.ran.push(argv.join(" "));
        if argv[0] == "cfa4-db-setup" {
            self.fake.db_toml();
        }
        Ok(())
    }
}

fn pg_check(fake: &Fake) -> Value {
    let mut none = cfa4_system_helper::NoRunner;
    ok(run(&fake.opts(&["check", "--component", "postgresql"]), Some("5000"), Some(0), &mut none))["components"][0]["check"].clone()
}

fn pg_plan_with(fake: &Fake, distributed: Result<u32, String>) -> Result<Plan, String> {
    let ctx: Ctx<'_> = cfa4_system_helper::context(fake.root(), Some("5000"), Some(0))?;
    let mut plan =
        Plan { component: "postgresql".into(), user: ctx.user.name.clone(), kind: "apply".into(), actions: vec![], notes: vec![], logout_needed: false };
    postgres::plan_with(&ctx, &mut plan, || distributed)?;
    Ok(plan)
}

#[test]
fn pg_without_a_server_installs_the_distributed_version_and_pgvector_then_sets_up() {
    let fake = Fake::new();
    let c = pg_check(&fake);
    assert_eq!(c["state"], "missing");
    assert_eq!(c["can_apply"], true);
    let plan = pg_plan_with(&fake, Ok(19)).unwrap();
    let argv: Vec<String> = plan.actions.iter().map(|a| a.argv.join(" ")).collect();
    assert_eq!(argv, ["apt-get install -y --no-install-recommends postgresql postgresql-19-pgvector", "cfa4-db-setup --os-user alice"]);
    assert!(plan.actions.iter().all(|a| a.undo.is_none()), "no undo: a database server is never removed");
    // below 18 there is nothing to install
    assert!(pg_plan_with(&fake, Ok(17)).unwrap_err().contains("18 or newer"));
    // a fake root has no apt to ask
    assert!(pg_plan_with(&fake, Err("no apt".into())).is_err());
    let mut none = cfa4_system_helper::NoRunner;
    let (code, v) = run(&fake.opts(&["plan", "--component", "postgresql"]), Some("5000"), Some(0), &mut none);
    assert_eq!(code, 1, "{v}");
}

#[test]
fn pg_with_a_new_enough_server_installs_nothing_and_only_sets_up() {
    let fake = Fake::new();
    fake.pg_server(18);
    fake.pg_server(19);
    let c = pg_check(&fake);
    assert_eq!(c["state"], "missing");
    assert!(c["details"][0].as_str().unwrap().contains("PostgreSQL 19"), "{c}");
    let plan = pg_plan_with(&fake, Err("apt must not be asked".into())).unwrap();
    let argv: Vec<String> = plan.actions.iter().map(|a| a.argv.join(" ")).collect();
    assert_eq!(argv, ["cfa4-db-setup --os-user alice"]);

    // approve and apply through the real flow: the digest binds approval to execution
    let (file, digest) = plan_file(&fake);
    let mut runner = PgRunner { fake: &fake, ran: vec![] };
    let v = ok(run(&fake.opts(&["apply", "--component", "postgresql", "--plan", &file, "--digest", &digest]), Some("5000"), Some(0), &mut runner));
    assert_eq!(runner.ran, ["cfa4-db-setup --os-user alice"]);
    assert_eq!(v["check"]["state"], "ok");
    // the second run changes nothing
    let plan = pg_plan_with(&fake, Err("apt must not be asked".into())).unwrap();
    assert!(plan.actions.is_empty());
}

fn plan_file(fake: &Fake) -> (String, String) {
    plan(fake, "postgresql", false, 0)
}

#[test]
fn pg_older_than_18_is_left_alone() {
    let fake = Fake::new();
    fake.pg_server(16);
    fake.pg_server(17);
    let c = pg_check(&fake);
    assert_eq!(c["state"], "missing");
    assert_eq!(c["can_apply"], false);
    assert!(c["details"][0].as_str().unwrap().contains("DB_SERVER_TOO_OLD"), "{c}");
    let e = pg_plan_with(&fake, Ok(18)).unwrap_err();
    assert!(e.contains("installs nothing") && e.contains("never upgrades"), "{e}");
}

#[test]
fn pg_set_up_and_installed_is_ok_and_has_no_undo() {
    let fake = Fake::new();
    fake.pg_server(18);
    fake.db_toml();
    assert_eq!(pg_check(&fake)["state"], "ok");
    let mut none = cfa4_system_helper::NoRunner;
    for verb in ["uninstall", "disable"] {
        let (code, v) = run(&fake.opts(&[verb, "--component", "postgresql"]), Some("5000"), Some(0), &mut none);
        assert_eq!(code, 1);
        assert!(v["error"].as_str().unwrap().contains("does not apply"), "{v}");
    }
}

#[test]
fn pg_command_list_is_closed() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    assert!(allowed(&s(&["apt-get", "install", "-y", "--no-install-recommends", "postgresql", "postgresql-18-pgvector"])));
    assert!(allowed(&s(&["apt-get", "install", "-y", "--no-install-recommends", "postgresql", "postgresql-20-pgvector"])));
    assert!(!allowed(&s(&["apt-get", "install", "-y", "--no-install-recommends", "postgresql-17-pgvector"])));
    assert!(!allowed(&s(&["apt-get", "install", "-y", "--no-install-recommends", "postgresql-common", "openssh-server"])));
    assert!(!allowed(&s(&["apt-get", "remove", "-y", "postgresql"])), "the helper never removes a database server");
    assert!(allowed(&s(&["cfa4-db-setup", "--os-user", "alice"])));
    assert!(!allowed(&s(&["cfa4-db-setup", "--os-user", "root"])));
    assert!(!allowed(&s(&["cfa4-db-setup", "--os-user", "postgres"])));
    assert!(!allowed(&s(&["cfa4-db-setup", "--os-user", "-x"])));
    assert!(!allowed(&s(&["cfa4-db-setup", "--config-dir", "/etc", "--os-user", "alice"])));
}
