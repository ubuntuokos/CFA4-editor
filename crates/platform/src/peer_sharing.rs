//! What stands between two NVIDIA GPUs and card-to-card memory sharing with VRAMShare
//! (CFA4-VRAMSHARE-001 WP-07a, plan chapter 22). Information only: it reads `/sys`, needs no root,
//! runs no program and changes nothing.
//!
//! Every check is [`Check::Unknown`] when its data cannot be read: an unknown value is never "ok".

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

/// The NVIDIA driver branches the pinned upstream release supports.
const DRIVER_BRANCHES: [u32; 5] = [580, 590, 595, 615, 620];
/// A BAR1 window up to this size only shares small buffers.
const SMALL_BAR1: u64 = 256 << 20;
const MAX_GPUS: usize = 8;
const MAX_PCI_ENTRIES: usize = 4096;
const MAX_FILE: u64 = 4096;

/// One check's result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Ok,
    Problem,
    Unknown,
}

impl Check {
    pub fn name(self) -> &'static str {
        match self {
            Check::Ok => "ok",
            Check::Problem => "problem",
            Check::Unknown => "unknown",
        }
    }
}

/// A pair's (or the machine's best pair's) state, best first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum State {
    /// Every check passed; the copy itself has not been verified.
    ModuleLoaded,
    NeedsPreparation,
    Unknown,
    NotRecommended,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::ModuleLoaded => "moduleLoaded",
            State::NeedsPreparation => "needsPreparation",
            State::Unknown => "unknown",
            State::NotRecommended => "notRecommended",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// PCI addresses of the two cards.
    pub a: String,
    pub b: String,
    pub state: State,
    /// `(id, result)`: `cpu`, `chipset`, `bar1`, `secureBoot`, `iommu`, `driver`, `module`.
    pub checks: Vec<(&'static str, Check)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub state: State,
    pub pairs: Vec<Pair>,
}

/// Where a card's slot is wired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    Cpu,
    Chipset,
    Unknown,
}

struct Gpu {
    address: String,
    numa_node: Option<u32>,
    bar1_bytes: Option<u64>,
    slot: Slot,
    iommu: Check,
}

/// The report of this machine; `None` with fewer than two NVIDIA GPUs.
pub fn report() -> Option<Report> {
    report_at(Path::new("/"))
}

/// The same under `root` (tests point it at a synthetic tree).
pub fn report_at(root: &Path) -> Option<Report> {
    let gpus = nvidia_gpus(root);
    if gpus.len() < 2 {
        return None;
    }
    let secure_boot = secure_boot(root);
    let driver = driver(root);
    let module = module(root);
    let one_node = numa_node_count(root) == Some(1);
    let mut pairs = Vec::new();
    for (i, a) in gpus.iter().enumerate() {
        for b in gpus.iter().skip(i + 1) {
            let checks = vec![
                ("cpu", same_cpu(a, b, one_node)),
                ("chipset", not_both_chipset(a.slot, b.slot)),
                ("bar1", both(bar1(a), bar1(b))),
                ("secureBoot", secure_boot),
                ("iommu", both(a.iommu, b.iommu)),
                ("driver", driver),
                ("module", module),
            ];
            pairs.push(Pair { a: a.address.clone(), b: b.address.clone(), state: state(&checks), checks });
        }
    }
    let state = pairs.iter().map(|p| p.state).min()?;
    Some(Report { state, pairs })
}

fn state(checks: &[(&str, Check)]) -> State {
    let placement = |id: &str| id == "cpu" || id == "chipset";
    if checks.iter().any(|(id, c)| placement(id) && *c == Check::Problem) {
        State::NotRecommended
    } else if checks.iter().any(|(id, c)| placement(id) && *c == Check::Unknown) {
        State::Unknown
    } else if checks.iter().any(|(_, c)| *c == Check::Problem) {
        State::NeedsPreparation
    } else if checks.iter().any(|(_, c)| *c == Check::Unknown) {
        State::Unknown
    } else {
        State::ModuleLoaded
    }
}

/// The worse of two results.
fn both(a: Check, b: Check) -> Check {
    match (a, b) {
        (Check::Problem, _) | (_, Check::Problem) => Check::Problem,
        (Check::Unknown, _) | (_, Check::Unknown) => Check::Unknown,
        _ => Check::Ok,
    }
}

fn same_cpu(a: &Gpu, b: &Gpu, one_node: bool) -> Check {
    match (a.numa_node, b.numa_node) {
        // a single-CPU board often reports -1; with one node there is only one CPU
        _ if one_node => Check::Ok,
        (Some(x), Some(y)) if x == y => Check::Ok,
        (Some(_), Some(_)) => Check::Problem,
        _ => Check::Unknown,
    }
}

fn not_both_chipset(a: Slot, b: Slot) -> Check {
    match (a, b) {
        (Slot::Cpu, _) | (_, Slot::Cpu) => Check::Ok,
        (Slot::Chipset, Slot::Chipset) => Check::Problem,
        _ => Check::Unknown,
    }
}

fn bar1(g: &Gpu) -> Check {
    match g.bar1_bytes {
        Some(n) if n > SMALL_BAR1 => Check::Ok,
        Some(_) => Check::Problem,
        None => Check::Unknown,
    }
}

/// A small text file, trimmed; `None` when unreadable.
fn read(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path).ok()?.take(MAX_FILE).read_to_string(&mut text).ok()?;
    Some(text.trim().to_owned())
}

/// `dddd:bb:dd.f`, hexadecimal.
fn is_pci_address(s: &str) -> bool {
    s.len() == 12
        && s.bytes().enumerate().all(|(i, c)| match i {
            4 | 7 => c == b':',
            10 => c == b'.',
            _ => c.is_ascii_hexdigit(),
        })
}

fn nvidia_gpus(root: &Path) -> Vec<Gpu> {
    let Ok(entries) = fs::read_dir(root.join("sys/bus/pci/devices")) else { return Vec::new() };
    let mut found: Vec<(String, PathBuf)> = entries
        .flatten()
        .take(MAX_PCI_ENTRIES)
        .filter_map(|e| {
            let address = e.file_name().into_string().ok().filter(|a| is_pci_address(a))?;
            let dir = e.path();
            // NVIDIA, display controller: VGA (0x0300) or 3D (0x0302)
            let class = read(&dir.join("class"))?;
            (read(&dir.join("vendor"))? == "0x10de" && (class.starts_with("0x0300") || class.starts_with("0x0302"))).then_some((address, dir))
        })
        .collect();
    found.sort();
    found.truncate(MAX_GPUS);
    found
        .into_iter()
        .map(|(address, dir)| Gpu {
            numa_node: read(&dir.join("numa_node")).and_then(|s| s.parse().ok()),
            bar1_bytes: read(&dir.join("resource")).and_then(|s| bar_size(&s, 1)),
            slot: slot(&dir),
            iommu: iommu(root, &dir),
            address,
        })
        .collect()
}

/// The size of BAR `index` from a sysfs `resource` file (`start end flags` per line).
fn bar_size(resource: &str, index: usize) -> Option<u64> {
    let mut fields = resource.lines().nth(index)?.split_whitespace();
    let mut next = || u64::from_str_radix(fields.next()?.trim_start_matches("0x"), 16).ok();
    let (start, end) = (next()?, next()?);
    if end <= start {
        return None;
    }
    (end - start).checked_add(1)
}

/// A card directly below a root port is on CPU lanes, unless that port is one of Intel's chipset
/// (PCH) ports (`00:1b`–`00:1d`). Anything deeper (a switch or a chipset we cannot tell apart) is unknown.
fn slot(dir: &Path) -> Slot {
    let Ok(path) = fs::canonicalize(dir) else { return Slot::Unknown };
    let parts: Vec<&str> = path.iter().filter_map(|c| c.to_str()).collect();
    let chain: Vec<&str> = parts.iter().copied().skip_while(|c| !c.starts_with("pci")).skip(1).collect();
    let [port, _card] = chain.as_slice() else { return Slot::Unknown };
    if !is_pci_address(port) {
        return Slot::Unknown;
    }
    let vendor = path.parent().and_then(|p| read(&p.join("vendor")));
    let pch = matches!(port.get(5..10), Some("00:1b" | "00:1c" | "00:1d"));
    match vendor.as_deref() {
        Some("0x8086") if pch => Slot::Chipset,
        Some(_) => Slot::Cpu,
        None => Slot::Unknown,
    }
}

/// Passthrough (`identity`) or no IOMMU is fine; translating modes need `iommu=pt`.
fn iommu(root: &Path, dir: &Path) -> Check {
    match read(&dir.join("iommu_group/type")).as_deref() {
        Some("identity") => Check::Ok,
        Some(_) => Check::Problem,
        None => {
            let empty = fs::read_dir(root.join("sys/kernel/iommu_groups")).is_ok_and(|mut groups| groups.next().is_none());
            if empty { Check::Ok } else { Check::Unknown }
        }
    }
}

fn numa_node_count(root: &Path) -> Option<usize> {
    let entries = fs::read_dir(root.join("sys/devices/system/node")).ok()?;
    let is_node = |name: &str| name.strip_prefix("node").is_some_and(|n| !n.is_empty() && n.bytes().all(|c| c.is_ascii_digit()));
    Some(entries.flatten().take(MAX_PCI_ENTRIES).filter(|e| e.file_name().to_str().is_some_and(is_node)).count())
}

/// Off is ok. A legacy BIOS boot (no `efi` directory) has no Secure Boot.
fn secure_boot(root: &Path) -> Check {
    let firmware = root.join("sys/firmware");
    if !firmware.is_dir() {
        return Check::Unknown;
    }
    if !firmware.join("efi").is_dir() {
        return Check::Ok;
    }
    // 4 bytes of attributes, then the value
    let mut value = Vec::new();
    let file = fs::File::open(firmware.join("efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c"));
    match file.map(|f| f.take(MAX_FILE).read_to_end(&mut value)) {
        Ok(Ok(_)) => match value.get(4) {
            Some(0) => Check::Ok,
            Some(_) => Check::Problem,
            None => Check::Unknown,
        },
        _ => Check::Unknown,
    }
}

fn driver(root: &Path) -> Check {
    let major = read(&root.join("sys/module/nvidia/version")).and_then(|v| v.split('.').next()?.parse::<u32>().ok());
    match major {
        Some(m) if DRIVER_BRANCHES.contains(&m) => Check::Ok,
        Some(_) => Check::Problem,
        None => Check::Unknown,
    }
}

/// VRAMShare's `nvidia-drm` adds this parameter. Its value is readable by root only, so only its
/// presence is checked.
fn module(root: &Path) -> Check {
    let parameters = root.join("sys/module/nvidia_drm/parameters");
    if parameters.join("peer_vidmem_dmabuf").exists() { Check::Ok } else { Check::Problem }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("cfa4-peer-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Tree(dir)
        }

        fn write(&self, path: &str, text: &[u8]) {
            let p = self.0.join(path);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, text).unwrap();
        }

        /// A card below the root port `port`, with a BAR1 of `bar1` bytes.
        fn gpu(&self, address: &str, port: &str, numa: i32, bar1: u64) {
            let dir = format!("sys/devices/pci0000:00/{port}/{address}");
            self.write(&format!("sys/devices/pci0000:00/{port}/vendor"), b"0x8086\n");
            self.write(&format!("{dir}/vendor"), b"0x10de\n");
            self.write(&format!("{dir}/class"), b"0x030000\n");
            self.write(&format!("{dir}/numa_node"), format!("{numa}\n").as_bytes());
            let resource = format!("0x10 0x1f 0x0\n0x{:x} 0x{:x} 0x0\n", 1u64 << 40, (1u64 << 40) + bar1 - 1);
            self.write(&format!("{dir}/resource"), resource.as_bytes());
            self.write(&format!("{dir}/iommu_group/type"), b"identity\n");
            let devices = self.0.join("sys/bus/pci/devices");
            fs::create_dir_all(&devices).unwrap();
            symlink(self.0.join(dir), devices.join(address)).unwrap();
        }

        fn system(&self, nodes: u32, driver: &str) {
            for n in 0..nodes {
                fs::create_dir_all(self.0.join(format!("sys/devices/system/node/node{n}"))).unwrap();
            }
            self.write("sys/module/nvidia/version", driver.as_bytes());
            self.write("sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c", &[6, 0, 0, 0, 0]);
        }

        fn check(&self, id: &str) -> Check {
            report_at(&self.0).unwrap().pairs[0].checks.iter().find(|c| c.0 == id).unwrap().1
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const GIB: u64 = 1 << 30;

    #[test]
    fn two_cpus_are_not_recommended() {
        let t = Tree::new("twocpu");
        t.system(2, "620.73.04");
        t.gpu("0000:07:00.0", "0000:00:02.0", 0, SMALL_BAR1);
        t.gpu("0000:a1:00.0", "0000:00:03.0", 1, SMALL_BAR1);
        let r = report_at(&t.0).unwrap();
        assert_eq!(r.state, State::NotRecommended);
        assert_eq!((t.check("cpu"), t.check("chipset"), t.check("bar1")), (Check::Problem, Check::Ok, Check::Problem));
        assert_eq!((t.check("secureBoot"), t.check("iommu"), t.check("driver"), t.check("module")), (Check::Ok, Check::Ok, Check::Ok, Check::Problem));
    }

    #[test]
    fn one_cpu_needs_preparation_until_the_module_is_there() {
        let t = Tree::new("onecpu");
        t.system(1, "620.73.04");
        t.gpu("0000:01:00.0", "0000:00:01.0", -1, 16 * GIB);
        t.gpu("0000:02:00.0", "0000:00:1c.0", -1, 16 * GIB);
        assert_eq!(report_at(&t.0).unwrap().state, State::NeedsPreparation);
        t.write("sys/module/nvidia_drm/parameters/peer_vidmem_dmabuf", b"Y\n");
        assert_eq!(report_at(&t.0).unwrap().state, State::ModuleLoaded);
    }

    #[test]
    fn two_cards_behind_the_chipset_are_not_recommended() {
        let t = Tree::new("chipset");
        t.system(1, "550.1");
        t.gpu("0000:01:00.0", "0000:00:1b.0", 0, 16 * GIB);
        t.gpu("0000:02:00.0", "0000:00:1d.0", 0, 16 * GIB);
        assert_eq!(report_at(&t.0).unwrap().state, State::NotRecommended);
        assert_eq!((t.check("chipset"), t.check("driver")), (Check::Problem, Check::Problem));
    }

    #[test]
    fn missing_and_hostile_data_is_unknown_never_ok() {
        let t = Tree::new("hostile");
        t.gpu("0000:01:00.0", "0000:00:01.0", -1, GIB);
        t.gpu("0000:02:00.0", "0000:00:02.0", -1, GIB);
        t.write("sys/devices/pci0000:00/0000:00:01.0/0000:01:00.0/resource", b"0x0 0x0 0x0\n0x0 0xffffffffffffffff 0x0\n");
        let r = report_at(&t.0).unwrap();
        assert_eq!(r.state, State::Unknown);
        for id in ["cpu", "bar1", "secureBoot", "driver"] {
            assert_eq!(t.check(id), Check::Unknown, "{id}");
        }
        assert_eq!(bar_size("", 1), None);
        assert_eq!(bar_size("a\nzz qq", 1), None);
        assert_eq!(bar_size("x\n0x20 0x10 0", 1), None);
    }

    #[test]
    fn fewer_than_two_nvidia_gpus_have_no_report() {
        let t = Tree::new("single");
        assert_eq!(report_at(&t.0), None);
        t.gpu("0000:01:00.0", "0000:00:01.0", 0, GIB);
        assert_eq!(report_at(&t.0), None);
    }
}
