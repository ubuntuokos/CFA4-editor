//! What the helper reads from the system: users and groups (`/etc/passwd`, `/etc/group`), the
//! groups of the running process (`/proc/self/status`), device nodes, dpkg's package list and
//! kernel modules. Every path is under a root directory (`/` on a real system, a fake tree in
//! tests), every read is bounded, and a missing or unreadable file is "not there", never a panic.

use std::fs;
use std::io::Read;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};

/// Largest text file read (`/etc/group` on a large directory server stays far below this).
pub const MAX_TEXT_BYTES: u64 = 4 * 1024 * 1024;
/// Most device nodes looked at per class.
pub const MAX_NODES: usize = 64;

/// A text file under `root`, at most [`MAX_TEXT_BYTES`].
pub fn read_text(root: &Path, rel: &str) -> Option<String> {
    let file = fs::File::open(under(root, rel)).ok()?;
    let mut text = String::new();
    file.take(MAX_TEXT_BYTES).read_to_string(&mut text).ok()?;
    Some(text)
}

/// `rel` (absolute or relative) joined below `root`.
pub fn under(root: &Path, rel: &str) -> PathBuf {
    root.join(rel.trim_start_matches('/'))
}

/// A user from `/etc/passwd`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct User {
    pub name: String,
    pub uid: u32,
    pub gid: u32,
}

/// A group from `/etc/group`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub name: String,
    pub gid: u32,
    pub members: Vec<String>,
}

/// A valid POSIX-ish user or group name: what `gpasswd` will accept from us.
pub fn valid_name(name: &str) -> bool {
    !name.is_empty() && name.len() <= 32 && !name.starts_with('-') && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
}

pub fn users(root: &Path) -> Vec<User> {
    read_text(root, "/etc/passwd")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            let name = f.first()?;
            let uid = f.get(2)?.parse().ok()?;
            let gid = f.get(3)?.parse().ok()?;
            valid_name(name).then(|| User { name: (*name).to_string(), uid, gid })
        })
        .collect()
}

pub fn groups(root: &Path) -> Vec<Group> {
    read_text(root, "/etc/group")
        .unwrap_or_default()
        .lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split(':').collect();
            let name = f.first()?;
            let gid = f.get(2)?.parse().ok()?;
            let members = f.get(3).map(|m| m.split(',').filter(|s| !s.is_empty()).map(str::to_string).collect()).unwrap_or_default();
            valid_name(name).then(|| Group { name: (*name).to_string(), gid, members })
        })
        .collect()
}

/// The home directory of a user from `/etc/passwd` (an absolute path), if the user is there.
pub fn home_dir(root: &Path, name: &str) -> Option<String> {
    read_text(root, "/etc/passwd")?.lines().find_map(|line| {
        let f: Vec<&str> = line.split(':').collect();
        (f.first() == Some(&name)).then(|| f.get(5).filter(|h| h.starts_with('/')).map(|h| (*h).to_string())).flatten()
    })
}

pub fn user_by_uid(root: &Path, uid: u32) -> Option<User> {
    users(root).into_iter().find(|u| u.uid == uid)
}

pub fn group_by_gid(root: &Path, gid: u32) -> Option<Group> {
    groups(root).into_iter().find(|g| g.gid == gid)
}

/// The groups `user` belongs to in `/etc/group` (its primary group included).
pub fn listed_gids(root: &Path, user: &User) -> Vec<u32> {
    let mut gids = vec![user.gid];
    gids.extend(groups(root).iter().filter(|g| g.members.iter().any(|m| m == &user.name)).map(|g| g.gid));
    gids
}

/// The supplementary groups of the running process (`Groups:` in `/proc/self/status` under
/// `root`). None when it cannot be read.
pub fn process_gids(root: &Path) -> Option<Vec<u32>> {
    let status = read_text(root, "/proc/self/status")?;
    let line = status.lines().find(|l| l.starts_with("Groups:"))?;
    Some(line.trim_start_matches("Groups:").split_whitespace().filter_map(|g| g.parse().ok()).collect())
}

/// The effective user id of this process, from the owner of `/proc/self` (no libc call).
pub fn effective_uid() -> Option<u32> {
    fs::metadata("/proc/self").ok().map(|m| m.uid())
}

/// A device node: path (as on the real system), owner, group and mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub path: String,
    pub uid: u32,
    pub gid: u32,
    pub mode: u32,
}

/// `/dev/dri/renderD*` and `/dev/accel/accel*` under `root`, in numeric order.
pub fn device_nodes(root: &Path) -> Vec<Node> {
    let mut out = Vec::new();
    for (dir, prefix) in [("/dev/dri", "renderD"), ("/dev/accel", "accel")] {
        let Ok(rd) = fs::read_dir(under(root, dir)) else { continue };
        let mut names: Vec<String> = rd
            .flatten()
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|n| n.len() <= 32 && n.strip_prefix(prefix).is_some_and(|r| !r.is_empty() && r.bytes().all(|b| b.is_ascii_digit())))
            .take(MAX_NODES)
            .collect();
        names.sort_by(|a, b| (a.len(), a).cmp(&(b.len(), b)));
        for name in names {
            let path = format!("{dir}/{name}");
            if let Ok(m) = fs::metadata(under(root, &path)) {
                out.push(Node { path, uid: m.uid(), gid: m.gid(), mode: m.permissions().mode() & 0o7777 });
            }
        }
    }
    out
}

/// Whether a dpkg package is installed (its file list exists).
pub fn package_installed(root: &Path, package: &str) -> bool {
    ["", ":amd64"].iter().any(|arch| under(root, &format!("/var/lib/dpkg/info/{package}{arch}.list")).is_file())
}

/// Whether a kernel module is loaded (`/sys/module/<name>`).
pub fn module_loaded(root: &Path, module: &str) -> bool {
    under(root, &format!("/sys/module/{module}")).is_dir()
}

/// Whether a directory exists and holds at least one entry.
pub fn dir_has_files(root: &Path, rel: &str) -> bool {
    fs::read_dir(under(root, rel)).map(|mut rd| rd.next().is_some()).unwrap_or(false)
}
