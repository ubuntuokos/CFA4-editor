//! The closed component list (ADR-0018 §3, CFA4-SETTINGS-HW-003 R1): what each component checks
//! without root, the plan of changes it proposes, and how that plan is undone.
//!
//! - `gpu-access`: can the user open every `/dev/dri/renderD*` and `/dev/accel/accel*`? If a
//!   group is missing, the plan adds the user to it (`gpasswd -a`); logging out and in is needed.
//! - `vaapi-drivers`: the VA-API driver package for each Intel / AMD GPU (`intel-media-va-driver`,
//!   `mesa-va-drivers`); the plan installs the missing ones with `apt-get`. NVIDIA: not needed
//!   (NVDEC is the hardware path there, ADR 0003 §5).
//! - `npu-check`: for an NPU, is its kernel module loaded and its firmware present? Check only.

use std::path::Path;

use cfa4_route::{DeviceKind, Vendor};
use serde::{Deserialize, Serialize};

use crate::sys::{self, Node, User};

pub const GPU_ACCESS: &str = "gpu-access";
pub const VAAPI_DRIVERS: &str = "vaapi-drivers";
pub const NPU_CHECK: &str = "npu-check";
/// The udev rule of the adapter-driven decks (AC-12). Not on the Settings page: the Controllers page shows it.
pub const DECK_RULE: &str = "deck-udev-rule";
/// Optional LUKS2 + systemd-creds hardening for the Secret Broker (ADR-0018 §9, D-SB2).
pub const SECRET_VAULT: &str = "secret-vault";
/// The PostgreSQL server and the CFA4 cluster (CFA4-DATA-PG-001 §2.8 PG-V3). Not on the Settings root page: a client asks for it by id.
pub const POSTGRESQL: &str = crate::postgres::POSTGRESQL;
/// Every component of the Settings page, in the order it lists them.
pub const COMPONENTS: &[&str] = &[GPU_ACCESS, VAAPI_DRIVERS, NPU_CHECK];

/// Where Ubuntu's VA-API drivers live (Linux x86_64 only).
pub const DRI_DIR: &str = "/usr/lib/x86_64-linux-gnu/dri";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    /// Nothing on this machine needs the component.
    NotNeeded,
    Ok,
    Missing,
    /// The change is made but takes effect only after logging out and in.
    PendingLogout,
    NotChecked,
}

/// The result of `check`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub component: String,
    pub state: State,
    /// One line per finding (`/dev/dri/renderD128: needs group render`).
    pub details: Vec<String>,
    /// What the user can do when the helper cannot (`npu-check`, a node no group opens).
    pub guidance: Vec<String>,
    /// Whether `plan` / `apply` exist for this component.
    pub can_apply: bool,
}

/// One change: the exact command and the command that undoes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Action {
    pub describe: String,
    pub argv: Vec<String>,
    pub undo: Option<Vec<String>>,
}

/// The plan the user approves. Its SHA-256 (over [`Plan::text`]) binds approval to execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    pub component: String,
    pub user: String,
    /// `apply` (make the change) or `undo` (take back what the helper did).
    pub kind: String,
    pub actions: Vec<Action>,
    pub notes: Vec<String>,
    pub logout_needed: bool,
}

impl Plan {
    /// The canonical text of the plan (compact JSON, field order fixed by the struct).
    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

/// The user the check and the plan are for, and the system they look at.
pub struct Ctx<'a> {
    pub root: &'a Path,
    pub user: User,
    /// The groups of the user's running session, when the helper runs as that user (None as root).
    pub session_gids: Option<Vec<u32>>,
}

fn s(x: &str) -> String {
    x.to_string()
}

pub fn known(component: &str) -> bool {
    COMPONENTS.contains(&component) || component == DECK_RULE || component == SECRET_VAULT || component == POSTGRESQL
}

fn systemd_reload_actions() -> Vec<Action> {
    vec![Action { describe: s("Reload systemd unit definitions"), argv: vec![s("systemctl"), s("daemon-reload")], undo: None }]
}

fn secret_vault_check(root: &Path) -> Check {
    use crate::secret_vault::{CONFIG_PATH, SERVICE_UNIT_PATH, Status, TARGET_UNIT_PATH, host_tools};
    let mut check = Check { component: s(SECRET_VAULT), state: State::Ok, details: Vec::new(), guidance: Vec::new(), can_apply: true };
    match crate::secret_vault::status(root) {
        Status::Installed => {
            check.details.push(format!("{CONFIG_PATH}, {SERVICE_UNIT_PATH}, {TARGET_UNIT_PATH}: installed"));
        }
        Status::Outdated => {
            check.state = State::Missing;
            check.details.push(format!("{CONFIG_PATH}: older or incomplete secret-vault configuration/units"));
        }
        Status::Missing => {
            check.state = State::Missing;
            check.details.push(s(
                "Optional LUKS2 + systemd-creds secret-vault hardening is not installed (cfa4-secret-broker works without it in pure-Rust Argon2id + AES-256-GCM mode).",
            ));
        }
        Status::Foreign => {
            check.state = State::Missing;
            check.can_apply = false;
            check.details.push(s("A foreign file or symbolic link occupies a managed secret-vault path."));
            check.guidance.push(format!("Move or inspect {CONFIG_PATH}, {SERVICE_UNIT_PATH} and {TARGET_UNIT_PATH} yourself."));
        }
    }
    let tools = host_tools(root);
    if !tools.cryptsetup || !tools.systemd_creds {
        let mut missing = Vec::new();
        if !tools.cryptsetup {
            missing.push("cryptsetup");
        }
        if !tools.systemd_creds {
            missing.push("systemd-creds");
        }
        check
            .guidance
            .push(format!("Runtime tool(s) not present on this root: {}. Needed when creating or unlocking the LUKS2 container.", missing.join(", ")));
    }
    check
}

fn reload_actions() -> Vec<Action> {
    vec![
        Action { describe: s("Reload the udev rules"), argv: vec![s("udevadm"), s("control"), s("--reload-rules")], undo: None },
        Action {
            describe: s("Apply the rules to the connected HID devices"),
            argv: vec![s("udevadm"), s("trigger"), s("--subsystem-match=hidraw"), s("--action=add")],
            undo: None,
        },
    ]
}

/// The check of the deck udev rule.
fn deck_rule(root: &Path) -> Check {
    use crate::deck_rule::{ETC_PATH, Status};
    let mut check = Check { component: s(DECK_RULE), state: State::Ok, details: Vec::new(), guidance: Vec::new(), can_apply: true };
    match crate::deck_rule::status(root) {
        Status::Packaged => check.details.push(s("The package installs the rule.")),
        Status::Installed => check.details.push(format!("{ETC_PATH}: installed")),
        Status::Outdated => {
            check.state = State::Missing;
            check.details.push(format!("{ETC_PATH}: older than this CFA4's rule"));
        }
        Status::Missing => {
            check.state = State::Missing;
            check.details.push(s("The rule for the AJAZZ / MiraBox decks is not installed."));
        }
        Status::Foreign => {
            check.state = State::Missing;
            check.can_apply = false;
            check.details.push(format!("{ETC_PATH}: a file that is not CFA4's is in the way"));
            check.guidance.push(format!("Move or delete {ETC_PATH} yourself, or add the rule lines by hand."));
        }
    }
    check
}

pub fn check(ctx: &Ctx<'_>, component: &str) -> Result<Check, String> {
    match component {
        GPU_ACCESS => Ok(gpu_access(ctx).0),
        VAAPI_DRIVERS => Ok(vaapi(ctx.root).0),
        NPU_CHECK => Ok(npu(ctx.root)),
        DECK_RULE => Ok(deck_rule(ctx.root)),
        SECRET_VAULT => Ok(secret_vault_check(ctx.root)),
        POSTGRESQL => Ok(crate::postgres::check(ctx)),
        _ => Err(format!("unknown component: {component}")),
    }
}

/// The apply plan of a component (empty actions: nothing to do).
pub fn plan(ctx: &Ctx<'_>, component: &str) -> Result<Plan, String> {
    let mut plan =
        Plan { component: s(component), user: ctx.user.name.clone(), kind: s("apply"), actions: Vec::new(), notes: Vec::new(), logout_needed: false };
    match component {
        GPU_ACCESS => {
            let (_, missing) = gpu_access(ctx);
            for group in missing {
                plan.actions.push(Action {
                    describe: format!("Add user {} to group {group}", ctx.user.name),
                    argv: vec![s("gpasswd"), s("-a"), ctx.user.name.clone(), group.clone()],
                    undo: Some(vec![s("gpasswd"), s("-d"), ctx.user.name.clone(), group]),
                });
            }
            plan.logout_needed = !plan.actions.is_empty();
            if plan.logout_needed {
                plan.notes.push(s("Log out and in again afterwards: group membership applies to new sessions only."));
            }
        }
        VAAPI_DRIVERS => {
            let (_, missing) = vaapi(ctx.root);
            if !missing.is_empty() {
                let mut argv = vec![s("apt-get"), s("install"), s("-y"), s("--no-install-recommends")];
                argv.extend(missing.iter().cloned());
                let mut undo = vec![s("apt-get"), s("remove"), s("-y")];
                undo.extend(missing.iter().cloned());
                plan.actions.push(Action { describe: format!("Install {}", missing.join(", ")), argv, undo: Some(undo) });
            }
        }
        NPU_CHECK => return Err(s("npu-check only checks: the page shows what to install")),
        DECK_RULE => {
            use crate::deck_rule::{ETC_PATH, Status, status};
            match status(ctx.root) {
                Status::Missing | Status::Outdated => {
                    plan.actions.push(Action {
                        describe: format!("Write {ETC_PATH} (the udev rule of the AJAZZ / MiraBox decks, TAG uaccess for listed USB ids only)"),
                        argv: vec![s("udev-rule"), s("install")],
                        undo: Some(vec![s("udev-rule"), s("remove")]),
                    });
                    plan.actions.extend(reload_actions());
                    plan.notes.push(s("Plug the device in again afterwards."));
                    plan.notes.push(format!("The file content:\n{}", crate::deck_rule::RULE_TEXT.trim_end()));
                }
                Status::Foreign => return Err(format!("{ETC_PATH} is not CFA4's file: the helper does not touch it")),
                Status::Packaged | Status::Installed => {}
            }
        }
        SECRET_VAULT => {
            use crate::secret_vault::{CONFIG_PATH, CRED_DIR, SERVICE_UNIT_PATH, Status, TARGET_UNIT_PATH, VAULT_DIR, status};
            match status(ctx.root) {
                Status::Missing | Status::Outdated => {
                    plan.actions.push(Action {
                        describe: format!(
                            "Install optional LUKS2 + systemd-creds secret-vault layout ({VAULT_DIR}, {CRED_DIR} 0700; {CONFIG_PATH} 0600; {SERVICE_UNIT_PATH}, {TARGET_UNIT_PATH} 0644)"
                        ),
                        argv: vec![s("secret-vault"), s("install")],
                        undo: Some(vec![s("secret-vault"), s("remove")]),
                    });
                    plan.actions.extend(systemd_reload_actions());
                    plan.notes.push(s("Optional hardening (D-SB2): cfa4-secret-broker works without this component in pure-Rust Argon2id + AES-256-GCM mode."));
                    plan.notes.push(s("Uninstalling removes only CFA4's units and vault.conf; any existing container.img or vault.key.cred is preserved."));
                }
                Status::Foreign => return Err(s("a foreign file or symbolic link occupies a secret-vault path: the helper does not touch it")),
                Status::Installed => {}
            }
        }
        POSTGRESQL => crate::postgres::plan(ctx, &mut plan)?,
        _ => return Err(format!("unknown component: {component}")),
    }
    if plan.actions.is_empty() {
        plan.notes.push(s("Nothing to do."));
    }
    Ok(plan)
}

/// The undo plan: the undo commands of what the helper applied for `component` (latest first).
pub fn undo_plan(ctx: &Ctx<'_>, component: &str, applied: &[Action]) -> Result<Plan, String> {
    if !known(component) {
        return Err(format!("unknown component: {component}"));
    }
    let mut plan = Plan { component: s(component), user: ctx.user.name.clone(), kind: s("undo"), actions: Vec::new(), notes: Vec::new(), logout_needed: false };
    for a in applied.iter().rev() {
        if let Some(undo) = &a.undo {
            plan.actions.push(Action { describe: format!("Undo: {}", a.describe), argv: undo.clone(), undo: None });
        }
    }
    plan.logout_needed = component == GPU_ACCESS && !plan.actions.is_empty();
    if component == DECK_RULE && !plan.actions.is_empty() {
        // the file is gone: let udev forget the rule
        plan.actions.extend(reload_actions());
    }
    if component == SECRET_VAULT && !plan.actions.is_empty() {
        // the unit files are gone: let systemd forget them
        plan.actions.extend(systemd_reload_actions());
    }
    if plan.actions.is_empty() {
        plan.notes.push(s("Nothing to undo: the helper changed nothing for this component."));
    }
    Ok(plan)
}

fn rw(mode: u32, shift: u32) -> bool {
    (mode >> shift) & 0o6 == 0o6
}

/// The check, and the groups the user must join.
fn gpu_access(ctx: &Ctx<'_>) -> (Check, Vec<String>) {
    let nodes = sys::device_nodes(ctx.root);
    let mut check = Check { component: s(GPU_ACCESS), state: State::Ok, details: Vec::new(), guidance: Vec::new(), can_apply: true };
    if nodes.is_empty() {
        check.state = State::NotNeeded;
        check.details.push(s("No GPU or NPU device node (/dev/dri/renderD*, /dev/accel/accel*)."));
        return (check, Vec::new());
    }
    let listed = sys::listed_gids(ctx.root, &ctx.user);
    let mut missing: Vec<String> = Vec::new();
    let mut pending = false;
    let mut blocked = false;
    for node in &nodes {
        match node_access(ctx, node, &listed) {
            Access::Open => {}
            Access::AfterLogout(group) => {
                pending = true;
                check.details.push(format!("{}: group {group} applies after logging out and in", node.path));
            }
            Access::NeedsGroup(group) => {
                check.details.push(format!("{}: needs group {group}", node.path));
                if !missing.contains(&group) {
                    missing.push(group);
                }
            }
            Access::Closed => {
                blocked = true;
                check.details.push(format!("{}: no group can open it (mode {:o})", node.path, node.mode));
            }
        }
    }
    if blocked {
        check.guidance.push(s("A device node is closed to every group: check the udev rules of its driver."));
    }
    missing.sort();
    check.state = if !missing.is_empty() || blocked {
        State::Missing
    } else if pending {
        State::PendingLogout
    } else {
        State::Ok
    };
    (check, missing)
}

enum Access {
    Open,
    AfterLogout(String),
    NeedsGroup(String),
    Closed,
}

fn node_access(ctx: &Ctx<'_>, node: &Node, listed: &[u32]) -> Access {
    if rw(node.mode, 0) || (node.uid == ctx.user.uid && rw(node.mode, 6)) {
        return Access::Open;
    }
    if !rw(node.mode, 3) {
        return Access::Closed;
    }
    let group = sys::group_by_gid(ctx.root, node.gid).map(|g| g.name).unwrap_or_else(|| node.gid.to_string());
    if !listed.contains(&node.gid) {
        return Access::NeedsGroup(group);
    }
    match &ctx.session_gids {
        Some(gids) if !gids.contains(&node.gid) && node.gid != ctx.user.gid => Access::AfterLogout(group),
        _ => Access::Open,
    }
}

/// The VA-API package and driver file per GPU vendor.
fn vaapi_package(vendor: Vendor) -> Option<(&'static str, &'static str)> {
    match vendor {
        Vendor::Intel => Some(("intel-media-va-driver", "iHD_drv_video.so")),
        Vendor::Amd => Some(("mesa-va-drivers", "radeonsi_drv_video.so")),
        Vendor::Nvidia | Vendor::Other => None,
    }
}

/// The check, and the packages to install.
fn vaapi(root: &Path) -> (Check, Vec<String>) {
    let inv = cfa4_route::probe::probe(root);
    let mut check = Check { component: s(VAAPI_DRIVERS), state: State::NotNeeded, details: Vec::new(), guidance: Vec::new(), can_apply: true };
    let mut missing = Vec::new();
    let mut wanted = Vec::new();
    for gpu in inv.devices().iter().filter(|d| d.kind == DeviceKind::Gpu) {
        match vaapi_package(gpu.vendor) {
            Some(p) if !wanted.contains(&p) => wanted.push(p),
            Some(_) => {}
            None if gpu.vendor == Vendor::Nvidia => check.details.push(format!("{}: NVIDIA uses NVDEC, VA-API is not needed", gpu.name)),
            None => {}
        }
    }
    if wanted.is_empty() {
        if check.details.is_empty() {
            check.details.push(s("No Intel or AMD GPU."));
        }
        return (check, missing);
    }
    check.state = State::Ok;
    for (package, driver) in wanted {
        let installed = sys::package_installed(root, package);
        let present = sys::under(root, &format!("{DRI_DIR}/{driver}")).is_file();
        if installed && present {
            check.details.push(format!("{package}: installed"));
        } else if present {
            check.details.push(format!("{package}: not installed, but {driver} is present"));
        } else {
            check.details.push(format!("{package}: missing"));
            missing.push(package.to_string());
        }
    }
    if !missing.is_empty() {
        check.state = State::Missing;
    }
    (check, missing)
}

/// The kernel module and firmware directory per NPU vendor.
fn npu_needs(vendor: Vendor) -> Option<(&'static str, &'static str, &'static str)> {
    match vendor {
        Vendor::Intel => Some(("intel_vpu", "/lib/firmware/intel/vpu", "linux-firmware (Intel NPU firmware) and a kernel with intel_vpu")),
        Vendor::Amd => Some(("amdxdna", "/lib/firmware/amdnpu", "linux-firmware (AMD NPU firmware) and a kernel with amdxdna (6.14 or newer)")),
        Vendor::Nvidia | Vendor::Other => None,
    }
}

fn npu(root: &Path) -> Check {
    let inv = cfa4_route::probe::probe(root);
    let mut check = Check { component: s(NPU_CHECK), state: State::NotNeeded, details: Vec::new(), guidance: Vec::new(), can_apply: false };
    for dev in inv.devices().iter().filter(|d| d.kind == DeviceKind::Npu) {
        if check.state == State::NotNeeded {
            check.state = State::Ok;
        }
        let Some((module, firmware, package)) = npu_needs(dev.vendor) else {
            check.details.push(format!("{}: vendor not known to CFA4, not checked", dev.name));
            continue;
        };
        let loaded = sys::module_loaded(root, module);
        let has_fw = sys::dir_has_files(root, firmware);
        check.details.push(format!(
            "{}: module {module} {}, firmware {}",
            dev.name,
            if loaded { "loaded" } else { "not loaded" },
            if has_fw { "present" } else { "missing" }
        ));
        if !loaded || !has_fw {
            check.state = State::Missing;
            check.guidance.push(format!("Install {package}."));
        }
    }
    if check.state == State::NotNeeded {
        check.details.push(s("No NPU."));
    }
    check
}
