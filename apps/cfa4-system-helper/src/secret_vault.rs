//! Optional LUKS2 + `systemd-creds` root hardening for the Secret Broker
//!
//! (ADR-0018 §9, CFA4-SETTINGS-MENU-001, D-SB2).
//!
//! `cfa4-secret-broker` works without this component in its default pure-Rust Argon2id +
//! AES-256-GCM vault mode. Installing `secret-vault` writes a closed, compile-time-fixed set of
//! files and strict-permission directories (`0700` / `0600`) under `root`:
//!
//! - `/var/lib/cfa4/vault` (0700) — holds the neutral-named LUKS2 container (`container.img`).
//! - `/var/lib/cfa4/vault/mnt` (0700) — mountpoint for the unlocked LUKS2 volume.
//! - `/etc/cfa4/vault-cred` (0700) — holds the `systemd-creds` encrypted unlock key outside the vault.
//! - `/etc/cfa4/vault-cred/vault.conf` (0600) — fixed vault layout and LUKS2 parameters.
//! - `/etc/systemd/system/cfa4-secret-vault.service` (0644) — opens and mounts the container using
//!   `LoadCredentialEncrypted`, and unmounts/closes it on stop.
//! - `/etc/systemd/system/cfa4-secret-vault.target` (0644) — lifecycle target for the mounted vault.
//!
//! The caller passes neither paths nor file contents. A foreign file (without [`MARKER`]) or a
//! symbolic link at any managed path is never overwritten or removed. Removing the component
//! deletes only CFA4's configuration and systemd units; any existing encrypted container image
//! (`container.img`) or encrypted key credential (`vault.key.cred`) is preserved.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::Path;

use crate::sys::under;

/// First line of every file created and owned by the helper's `secret-vault` component.
pub const MARKER: &str = "# Managed by cfa4-system-helper (secret-vault)";

pub const VAULT_DIR: &str = "/var/lib/cfa4/vault";
pub const MOUNT_DIR: &str = "/var/lib/cfa4/vault/mnt";
pub const CRED_DIR: &str = "/etc/cfa4/vault-cred";

pub const CONFIG_PATH: &str = "/etc/cfa4/vault-cred/vault.conf";
pub const SERVICE_UNIT_PATH: &str = "/etc/systemd/system/cfa4-secret-vault.service";
pub const TARGET_UNIT_PATH: &str = "/etc/systemd/system/cfa4-secret-vault.target";

pub const LUKS_IMAGE_PATH: &str = "/var/lib/cfa4/vault/container.img";
pub const KEY_CRED_PATH: &str = "/etc/cfa4/vault-cred/vault.key.cred";
pub const MAPPER_NAME: &str = "cfa4-vault";

pub const DIR_MODE: u32 = 0o700;
pub const CONFIG_MODE: u32 = 0o600;
pub const UNIT_MODE: u32 = 0o644;

const MANAGED_DIRS: &[&str] = &[VAULT_DIR, MOUNT_DIR, CRED_DIR];

pub const CONFIG_TEXT: &str = "\
# Managed by cfa4-system-helper (secret-vault)
# Optional LUKS2 + systemd-creds hardening for cfa4-secret-broker (D-SB2, ADR-0018).
# cfa4-secret-broker also operates without this component in pure-Rust Argon2id + AES-256-GCM mode.
schema = 1
container = /var/lib/cfa4/vault/container.img
mapper = cfa4-vault
mountpoint = /var/lib/cfa4/vault/mnt
credential = /etc/cfa4/vault-cred/vault.key.cred
cipher = aes-xts-plain64
key_size = 512
pbkdf = argon2id
tpm2 = optional
";

pub const SERVICE_UNIT_TEXT: &str = "\
# Managed by cfa4-system-helper (secret-vault)
[Unit]
Description=CFA4 encrypted secret vault (LUKS2 + systemd-creds)
DefaultDependencies=no
After=local-fs.target
Conflicts=shutdown.target
Before=shutdown.target
ConditionPathExists=/var/lib/cfa4/vault/container.img
ConditionPathExists=/etc/cfa4/vault-cred/vault.key.cred

[Service]
Type=oneshot
RemainAfterExit=yes
UMask=0077
LimitCORE=0
PrivateTmp=yes
ProtectHome=yes
LoadCredentialEncrypted=vault-key:/etc/cfa4/vault-cred/vault.key.cred
ExecStart=/usr/sbin/cryptsetup open --type luks2 --key-file=%d/vault-key /var/lib/cfa4/vault/container.img cfa4-vault
ExecStartPost=/usr/bin/mount -o nodev,nosuid,noexec /dev/mapper/cfa4-vault /var/lib/cfa4/vault/mnt
ExecStop=/usr/bin/umount /var/lib/cfa4/vault/mnt
ExecStopPost=/usr/sbin/cryptsetup close cfa4-vault
";

pub const TARGET_UNIT_TEXT: &str = "\
# Managed by cfa4-system-helper (secret-vault)
[Unit]
Description=CFA4 encrypted secret vault lifecycle target
Requires=cfa4-secret-vault.service
After=cfa4-secret-vault.service
StopWhenUnneeded=yes
";

struct ManagedFile {
    path: &'static str,
    file_name: &'static str,
    content: &'static str,
    mode: u32,
}

const MANAGED_FILES: &[ManagedFile] = &[
    ManagedFile { path: CONFIG_PATH, file_name: "vault.conf", content: CONFIG_TEXT, mode: CONFIG_MODE },
    ManagedFile { path: SERVICE_UNIT_PATH, file_name: "cfa4-secret-vault.service", content: SERVICE_UNIT_TEXT, mode: UNIT_MODE },
    ManagedFile { path: TARGET_UNIT_PATH, file_name: "cfa4-secret-vault.target", content: TARGET_UNIT_TEXT, mode: UNIT_MODE },
];

/// What `root` holds now for `secret-vault`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Every managed directory and file is present with exact content and permissions.
    Installed,
    /// CFA4's own files or directories exist, but are outdated, incomplete, or have drifted permissions.
    Outdated,
    /// Nothing managed by `secret-vault` is installed yet.
    Missing,
    /// A file not created by CFA4, a wrong file type, or a symbolic link occupies a managed path.
    Foreign,
}

/// Optional host tools required at runtime to format and unlock the LUKS2 container.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostTools {
    pub cryptsetup: bool,
    pub systemd_creds: bool,
}

pub fn host_tools(root: &Path) -> HostTools {
    let has = |paths: &[&str]| paths.iter().any(|p| fs::metadata(under(root, p)).is_ok_and(|m| m.is_file()));
    HostTools { cryptsetup: has(&["/usr/sbin/cryptsetup", "/sbin/cryptsetup"]), systemd_creds: has(&["/usr/bin/systemd-creds", "/bin/systemd-creds"]) }
}

fn read_small(path: &Path) -> Option<String> {
    use std::io::Read;
    let f = fs::File::open(path).ok()?;
    let mut text = String::new();
    f.take(64 * 1024).read_to_string(&mut text).ok()?;
    Some(text)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FileState {
    Current,
    Outdated,
    Missing,
    Foreign,
}

fn file_state(root: &Path, spec: &ManagedFile) -> FileState {
    let p = under(root, spec.path);
    match fs::symlink_metadata(&p) {
        Err(_) => FileState::Missing,
        Ok(m) if !m.is_file() => FileState::Foreign,
        Ok(m) => {
            let mode = m.permissions().mode() & 0o777;
            match read_small(&p) {
                Some(t) if t == spec.content && mode == spec.mode => FileState::Current,
                Some(t) if t.starts_with(MARKER) => FileState::Outdated,
                _ => FileState::Foreign,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DirState {
    Current,
    DriftedMode,
    Missing,
    Foreign,
}

fn dir_state(root: &Path, rel: &str) -> DirState {
    let p = under(root, rel);
    match fs::symlink_metadata(&p) {
        Err(_) => DirState::Missing,
        Ok(m) if !m.is_dir() => DirState::Foreign,
        Ok(m) if (m.permissions().mode() & 0o777) == DIR_MODE => DirState::Current,
        Ok(_) => DirState::DriftedMode,
    }
}

/// Inspects every managed directory and file under `root`.
pub fn status(root: &Path) -> Status {
    let mut any_file_present = false;
    let mut all_files_current = true;
    for spec in MANAGED_FILES {
        match file_state(root, spec) {
            FileState::Foreign => return Status::Foreign,
            FileState::Current => any_file_present = true,
            FileState::Outdated => {
                any_file_present = true;
                all_files_current = false;
            }
            FileState::Missing => all_files_current = false,
        }
    }

    let mut all_dirs_current = true;
    let mut any_dir_drifted = false;
    for dir in MANAGED_DIRS {
        match dir_state(root, dir) {
            DirState::Foreign => return Status::Foreign,
            DirState::Current => {}
            DirState::DriftedMode => {
                all_dirs_current = false;
                any_dir_drifted = true;
            }
            DirState::Missing => all_dirs_current = false,
        }
    }

    if all_files_current && all_dirs_current {
        Status::Installed
    } else if any_file_present || any_dir_drifted {
        Status::Outdated
    } else {
        Status::Missing
    }
}

fn ensure_dir_0700(root: &Path, rel: &str) -> Result<(), String> {
    let p = under(root, rel);
    if let Ok(m) = fs::symlink_metadata(&p) {
        if !m.is_dir() {
            return Err(format!("{rel} exists and is not a directory: not touched"));
        }
    } else {
        fs::create_dir_all(&p).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    fs::set_permissions(&p, PermissionsExt::from_mode(DIR_MODE)).map_err(|e| format!("{}: {e}", p.display()))
}

fn write_managed_file(root: &Path, spec: &ManagedFile) -> Result<(), String> {
    let target = under(root, spec.path);
    let dir = target.parent().ok_or("managed file has no parent directory")?;
    if let Ok(m) = fs::symlink_metadata(dir) {
        if !m.is_dir() {
            return Err(format!("{} is not a directory: not touched", dir.display()));
        }
    } else {
        fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    }
    let tmp = dir.join(format!(".{}.cfa4-tmp", spec.file_name));
    if fs::symlink_metadata(&tmp).is_ok() {
        fs::remove_file(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    }
    // create_new: never follows a link and never reuses an existing file
    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(spec.mode).open(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
    f.write_all(spec.content.as_bytes()).and_then(|()| f.sync_all()).map_err(|e| format!("{}: {e}", tmp.display()))?;
    drop(f);
    // umask may have restricted the mode on open: enforce the exact target mode before rename
    fs::set_permissions(&tmp, PermissionsExt::from_mode(spec.mode)).map_err(|e| format!("{}: {e}", tmp.display()))?;
    fs::rename(&tmp, &target).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("{}: {e}", target.display())
    })
}

/// Installs or updates the `secret-vault` directories (`0700`), configuration (`0600`) and
/// systemd units (`0644`) under `root`. Idempotent; refuses foreign files and symbolic links.
pub fn install(root: &Path) -> Result<(), String> {
    if matches!(status(root), Status::Foreign) {
        return Err("a foreign file or symbolic link occupies a secret-vault path: not touched".into());
    }
    for dir in MANAGED_DIRS {
        ensure_dir_0700(root, dir)?;
    }
    for spec in MANAGED_FILES {
        write_managed_file(root, spec)?;
    }
    Ok(())
}

/// Removes CFA4's `secret-vault` configuration and systemd units under `root`.
/// Empty managed directories are cleaned up; non-empty directories (for example holding
/// `container.img` or `vault.key.cred`) are preserved. Refuses foreign files and symbolic links.
pub fn remove(root: &Path) -> Result<(), String> {
    if matches!(status(root), Status::Foreign) {
        return Err("a foreign file or symbolic link occupies a secret-vault path: not removed".into());
    }
    for spec in MANAGED_FILES.iter().rev() {
        let p = under(root, spec.path);
        if fs::symlink_metadata(&p).is_ok() {
            fs::remove_file(&p).map_err(|e| format!("{}: {e}", spec.path))?;
        }
    }
    // Remove deepest managed directories first, only when empty (never delete user vault data).
    for dir in [MOUNT_DIR, VAULT_DIR, CRED_DIR] {
        let p = under(root, dir);
        if fs::symlink_metadata(&p).is_ok_and(|m| m.is_dir()) {
            let _ = fs::remove_dir(&p);
        }
    }
    Ok(())
}
