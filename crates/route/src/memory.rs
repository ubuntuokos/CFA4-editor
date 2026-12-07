//! The machine's memory as Linux shows it, for Settings ▸ Hardware & Devices ▸ Memory
//! (`hardware.memory`, CFA4-SETTINGS-HW-008 N, `docs/plans/CFA4-SETTINGS-HW-008.md`).
//!
//! It reads only small text files: `/proc/meminfo` (`MemTotal`, `MemAvailable`, `SwapTotal`,
//! `SwapFree`), every `/sys/block/zram*` device (`disksize`, `mm_stat`) and the memory limit of the
//! process's own cgroup (v2: `/proc/self/cgroup` names the group, `memory.max` of that group and its
//! parents under `/sys/fs/cgroup`; the smallest one counts). Every read is bounded
//! ([`MAX_TEXT_BYTES`], [`MAX_ZRAM`], [`MAX_CGROUP_DEPTH`]) and every number is treated as hostile:
//! a missing, damaged or overflowing value is "not known" (`None`) with a note, never an error or a
//! panic. It changes nothing. The root directory is a parameter so tests use a fake tree; production
//! passes `/`.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Largest file read (bytes); `/proc/meminfo` is about 1.5 KB.
pub const MAX_TEXT_BYTES: u64 = 16 * 1024;
/// Most zram devices looked at.
pub const MAX_ZRAM: usize = 64;
/// Most cgroup levels walked up from the process's own group.
pub const MAX_CGROUP_DEPTH: usize = 32;
/// Longest `/sys/block` entry name considered.
const MAX_NAME_LEN: usize = 32;
/// Most `/sys/block` entries looked at.
const MAX_BLOCK_ENTRIES: usize = 4096;

/// One compressed RAM swap device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Zram {
    /// `zram0`, …
    pub name: String,
    /// Its size as a disk (bytes, `disksize`).
    pub size_bytes: Option<u64>,
    /// Data stored in it, before compression (bytes, `mm_stat` field 1).
    pub stored_bytes: Option<u64>,
    /// The same data compressed (bytes, `mm_stat` field 2).
    pub compressed_bytes: Option<u64>,
}

/// What `hardware.memory` answers.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Memory {
    pub total_bytes: Option<u64>,
    /// Memory that can be given to programs without swapping (`MemAvailable`).
    pub available_bytes: Option<u64>,
    pub swap_total_bytes: Option<u64>,
    pub swap_free_bytes: Option<u64>,
    pub zram: Vec<Zram>,
    /// The smallest `memory.max` of the process's cgroup and its parents; `None` without a limit.
    pub cgroup_limit_bytes: Option<u64>,
    /// The cgroup that sets that limit (`/user.slice/…`).
    pub cgroup: Option<String>,
    pub notes: Vec<String>,
}

fn read_text(path: &Path) -> std::io::Result<String> {
    let file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.take(MAX_TEXT_BYTES).read_to_end(&mut bytes)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// A `/proc/meminfo` value in bytes (`MemTotal:  16318412 kB`); `None` when absent or unusable.
fn meminfo_bytes(text: &str, key: &str, notes: &mut Vec<String>) -> Option<u64> {
    let line = text.lines().find(|l| l.split(':').next().map(str::trim) == Some(key))?;
    let rest = line.split_once(':').map(|(_, r)| r.trim()).unwrap_or_default();
    let mut parts = rest.split_whitespace();
    let value = parts.next().and_then(|v| v.parse::<u64>().ok());
    let unit = parts.next().unwrap_or("");
    let bytes = match (value, unit) {
        (Some(v), "kB") => v.checked_mul(1024),
        (Some(v), "") => Some(v),
        _ => None,
    };
    if bytes.is_none() {
        notes.push(format!("/proc/meminfo: {key} is not a number: {rest}"));
    }
    bytes
}

fn number(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok()
}

fn read_meminfo(root: &Path, out: &mut Memory) {
    let path = root.join("proc/meminfo");
    let text = match read_text(&path) {
        Ok(t) => t,
        Err(err) => {
            out.notes.push(format!("{}: {err}", path.display()));
            return;
        }
    };
    let notes = &mut out.notes;
    out.total_bytes = meminfo_bytes(&text, "MemTotal", notes);
    out.available_bytes = meminfo_bytes(&text, "MemAvailable", notes);
    out.swap_total_bytes = meminfo_bytes(&text, "SwapTotal", notes);
    out.swap_free_bytes = meminfo_bytes(&text, "SwapFree", notes);
}

fn read_zram(root: &Path, out: &mut Memory) {
    let dir = root.join("sys/block");
    let Ok(rd) = fs::read_dir(&dir) else { return };
    let mut names: Vec<String> = rd
        .take(MAX_BLOCK_ENTRIES)
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.len() <= MAX_NAME_LEN && n.strip_prefix("zram").is_some_and(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit())))
        .collect();
    names.sort_by_key(|n| (n.len(), n.clone()));
    if names.len() > MAX_ZRAM {
        out.notes.push(format!("more than {MAX_ZRAM} zram devices; the first {MAX_ZRAM} are listed"));
        names.truncate(MAX_ZRAM);
    }
    for name in names {
        let d = dir.join(&name);
        let size_bytes = read_text(&d.join("disksize")).ok().and_then(|t| number(&t));
        let stat = read_text(&d.join("mm_stat")).unwrap_or_default();
        let mut fields = stat.split_whitespace().map(|f| f.parse::<u64>().ok());
        let stored_bytes = fields.next().flatten();
        let compressed_bytes = fields.next().flatten();
        // a zram device that was never set up has size 0: it holds nothing and is no swap
        if size_bytes == Some(0) {
            continue;
        }
        out.zram.push(Zram { name, size_bytes, stored_bytes, compressed_bytes });
    }
}

/// The cgroup v2 path of this process (`0::/user.slice/…`), when it has one.
fn own_cgroup(root: &Path) -> Option<String> {
    let text = read_text(&root.join("proc/self/cgroup")).ok()?;
    let path = text.lines().find_map(|l| l.strip_prefix("0::"))?.trim();
    path.starts_with('/').then(|| path.to_owned())
}

fn read_cgroup(root: &Path, out: &mut Memory) {
    let Some(group) = own_cgroup(root) else { return };
    let base = root.join("sys/fs/cgroup");
    let mut parts: Vec<&str> = group.split('/').filter(|p| !p.is_empty() && *p != "." && *p != "..").collect();
    if parts.len() > MAX_CGROUP_DEPTH {
        out.notes.push(format!("cgroup {group} is deeper than {MAX_CGROUP_DEPTH} levels; only the top ones are read"));
        parts.truncate(MAX_CGROUP_DEPTH);
    }
    for n in (1..=parts.len()).rev() {
        let rel: PathBuf = parts.iter().take(n).collect();
        let text = match read_text(&base.join(&rel).join("memory.max")) {
            Ok(t) => t,
            Err(_) => continue, // no memory controller at this level
        };
        let value = text.trim();
        if value == "max" {
            continue;
        }
        match number(value) {
            Some(limit) if out.cgroup_limit_bytes.is_none_or(|old| limit < old) => {
                out.cgroup_limit_bytes = Some(limit);
                out.cgroup = Some(format!("/{}", rel.display()));
            }
            Some(_) => {}
            None => out.notes.push(format!("cgroup /{}: memory.max is not a number: {value}", rel.display())),
        }
    }
}

/// Reads the memory of the machine whose file system starts at `root` (`/` in production).
pub fn memory(root: &Path) -> Memory {
    let mut out = Memory::default();
    read_meminfo(root, &mut out);
    read_zram(root, &mut out);
    read_cgroup(root, &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A synthetic `/proc` and `/sys` tree, removed on drop.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let dir = std::env::temp_dir().join(format!("cfa4-route-memory-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Tree(dir)
        }

        fn file(&self, rel: &str, text: &str) {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const MEMINFO: &str = "MemTotal:       65536000 kB\nMemFree:         1000000 kB\nMemAvailable:   32768000 kB\nBuffers:          123 kB\nSwapCached:            0 kB\nSwapTotal:       8388604 kB\nSwapFree:        8000000 kB\n";

    #[test]
    fn reads_meminfo_zram_and_the_smallest_cgroup_limit() {
        let t = Tree::new("full");
        t.file("proc/meminfo", MEMINFO);
        t.file("sys/block/zram0/disksize", "8589934592\n");
        t.file("sys/block/zram0/mm_stat", "  1048576   262144   300000  0  300000  0  0  0  0\n");
        t.file("sys/block/zram1/disksize", "0\n"); // never set up
        t.file("sys/block/sda/size", "1\n");
        t.file("proc/self/cgroup", "0::/user.slice/user-1000.slice/app.slice/cfa4.scope\n");
        t.file("sys/fs/cgroup/user.slice/memory.max", "max\n");
        t.file("sys/fs/cgroup/user.slice/user-1000.slice/memory.max", "34359738368\n");
        t.file("sys/fs/cgroup/user.slice/user-1000.slice/app.slice/cfa4.scope/memory.max", "68719476736\n");
        let m = memory(&t.0);
        assert_eq!(m.total_bytes, Some(65_536_000 * 1024));
        assert_eq!(m.available_bytes, Some(32_768_000 * 1024));
        assert_eq!(m.swap_total_bytes, Some(8_388_604 * 1024));
        assert_eq!(m.swap_free_bytes, Some(8_000_000 * 1024));
        assert_eq!(
            m.zram,
            vec![Zram { name: "zram0".into(), size_bytes: Some(8_589_934_592), stored_bytes: Some(1_048_576), compressed_bytes: Some(262_144) }]
        );
        assert_eq!(m.cgroup_limit_bytes, Some(34_359_738_368));
        assert_eq!(m.cgroup.as_deref(), Some("/user.slice/user-1000.slice"));
        assert!(m.notes.is_empty(), "{:?}", m.notes);
    }

    #[test]
    fn a_missing_tree_is_not_known_not_an_error() {
        let t = Tree::new("empty");
        let m = memory(&t.0);
        assert_eq!((m.total_bytes, m.available_bytes, m.cgroup_limit_bytes), (None, None, None));
        assert!(m.zram.is_empty());
        assert_eq!(m.notes.len(), 1, "{:?}", m.notes); // only /proc/meminfo is expected to exist
    }

    #[test]
    fn hostile_numbers_become_not_known() {
        let t = Tree::new("hostile");
        // overflows when multiplied by 1024, a word, a negative and a unit it does not know
        t.file("proc/meminfo", "MemTotal: 18446744073709551615 kB\nMemAvailable: lots kB\nSwapTotal: -5 kB\nSwapFree: 7 MB\n");
        t.file("sys/block/zram0/disksize", "x\n");
        t.file("sys/block/zram0/mm_stat", "a b\n");
        t.file("sys/block/zramX/disksize", "1\n"); // not a zram name
        t.file("proc/self/cgroup", "0::/../../etc\n");
        t.file("sys/fs/cgroup/etc/memory.max", "-1\n");
        let m = memory(&t.0);
        assert_eq!((m.total_bytes, m.available_bytes, m.swap_total_bytes, m.swap_free_bytes), (None, None, None, None));
        assert_eq!(m.zram, vec![Zram { name: "zram0".into(), size_bytes: None, stored_bytes: None, compressed_bytes: None }]);
        assert_eq!(m.cgroup_limit_bytes, None);
        assert_eq!(m.notes.len(), 5, "{:?}", m.notes);
    }

    #[test]
    fn a_huge_file_is_read_only_up_to_the_bound() {
        let t = Tree::new("huge");
        let mut text = "Filler: 1 kB\n".repeat(4000);
        text.push_str("MemTotal: 1 kB\n");
        t.file("proc/meminfo", &text);
        assert_eq!(memory(&t.0).total_bytes, None);
    }

    #[test]
    fn deep_cgroups_are_bounded() {
        let t = Tree::new("deep");
        let deep = (0..100).map(|i| format!("g{i}")).collect::<Vec<_>>().join("/");
        t.file("proc/self/cgroup", &format!("0::/{deep}\n"));
        t.file("sys/fs/cgroup/g0/memory.max", "1073741824\n");
        let m = memory(&t.0);
        assert_eq!(m.cgroup_limit_bytes, Some(1_073_741_824));
        assert!(m.notes.iter().any(|n| n.contains("deeper")));
    }
}
