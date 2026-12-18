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
