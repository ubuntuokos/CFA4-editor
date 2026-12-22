//! Read-only detection of the AMD ROCm runtime, and what it means for AMD GPUs
//! (`docs/plans/CFA4-ROCM-TECHNOLOGY-ADAPTATION-001.md`, phase F2).
//!
//! This only looks at files under a root (`/` on a real system): `/dev/kfd`, the version file of
//! `/opt/rocm`, and the HIP runtime library. It runs no command, installs nothing, loads no
//! library and needs no `sudo` (SG-03). A machine without ROCm gives [`Runtime::default`] and
//! works as before. Every AMD route that depends on ROCm is **experimental** until a hardware
//! test on the target machine says otherwise (SG-02, AC-10).

use std::fs;
use std::io::Read;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{DeviceKind, Inventory, Vendor};

/// Longest version text read from the version file.
const MAX_VERSION_LEN: usize = 32;
/// Most directory entries looked at when searching for the HIP library.
const MAX_ENTRIES: usize = 4096;
/// The name of the HIP runtime library, whatever its version suffix.
const HIP_LIB: &str = "libamdhip64.so";

/// What was found of the ROCm runtime.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Runtime {
    /// `/dev/kfd` exists: the kernel's compute interface of the AMD driver.
    pub kfd: bool,
    /// The HIP runtime library is installed.
    pub hip_library: bool,
    /// The version in `/opt/rocm/.info/version`, when present and well formed.
    pub version: Option<String>,
}

impl Runtime {
    /// Whether the runtime parts a ROCm backend needs are all there.
    pub fn usable(&self) -> bool {
        self.kfd && self.hip_library
    }
}

/// What CFA4 can say about AMD acceleration on this machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// An AMD GPU and a usable ROCm runtime: can be accelerated, experimental until tested.
    GpuExperimental,
    /// An AMD GPU, but no usable ROCm runtime: the CPU path (or a vendor-neutral GPU path) serves.
    CpuOnly,
    /// No AMD GPU.
    Unavailable,
}

/// The result of [`assess`], for the Hardware panel and `perf.stats`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assessment {
    pub availability: Availability,
    /// The AMD GPUs found.
    pub amd_gpus: usize,
    /// Why, in English, for the UI.
    pub reason: String,
}

/// The exact library name, or the name with a numeric version suffix (`.so.7`, `.so.7.1.70100`).
fn is_hip_name(name: &str) -> bool {
    match name.strip_prefix(HIP_LIB) {
        Some("") => true,
        Some(rest) => {
            rest.strip_prefix('.').is_some_and(|v| !v.is_empty() && v.split('.').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())))
        }
        None => false,
    }
}

/// A library entry counts only when it resolves to an existing file (a valid symlink does, a
/// broken one does not).
fn has_hip_library(dir: &Path) -> bool {
    fs::read_dir(dir)
        .map(|rd| rd.flatten().take(MAX_ENTRIES).any(|e| e.file_name().to_str().is_some_and(is_hip_name) && fs::metadata(e.path()).is_ok_and(|m| m.is_file())))
        .unwrap_or(false)
}

fn read_version(path: &Path) -> Option<String> {
    let mut buf = Vec::new();
    // room for the version and a line ending; more than that means the file is not a version
    let limit = MAX_VERSION_LEN + 2;
    fs::File::open(path).ok()?.take(limit as u64 + 1).read_to_end(&mut buf).ok()?;
    if buf.len() > limit {
        return None;
    }
    let text = String::from_utf8(buf).ok()?;
    let text = text.trim();
    let ok = !text.is_empty() && text.len() <= MAX_VERSION_LEN && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'+' | b'~'));
    ok.then(|| text.to_string())
}

/// The ROCm runtime under `root` (`/` on a real system). Never fails: what is missing is `false`
/// or `None`.
pub fn probe(root: &Path) -> Runtime {
    let kfd = root.join("dev/kfd").exists();
    let hip_library = ["opt/rocm/lib", "usr/lib/x86_64-linux-gnu", "usr/lib64", "usr/lib"].iter().any(|d| has_hip_library(&root.join(d)));
    let version = read_version(&root.join("opt/rocm/.info/version"));
    Runtime { kfd, hip_library, version }
}

/// What the AMD GPUs of `inventory` can do given the `runtime`.
pub fn assess(inventory: &Inventory, runtime: &Runtime) -> Assessment {
    let amd_gpus = inventory.devices().iter().filter(|d| d.kind == DeviceKind::Gpu && d.vendor == Vendor::Amd).count();
    let (availability, reason) = if amd_gpus == 0 {
        (Availability::Unavailable, "no AMD GPU found".to_string())
    } else if runtime.usable() {
        (Availability::GpuExperimental, "AMD GPU and ROCm runtime found; experimental until tested on this machine".to_string())
    } else {
        let missing = match (runtime.kfd, runtime.hip_library) {
            (false, false) => "/dev/kfd and the HIP runtime library are missing",
            (false, true) => "/dev/kfd is missing",
            _ => "the HIP runtime library is missing",
        };
        (Availability::CpuOnly, format!("AMD GPU found, but {missing}: ROCm is not usable"))
    };
    Assessment { availability, amd_gpus, reason }
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::*;
    use crate::{Device, DeviceId};
    use std::path::PathBuf;

    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let dir = std::env::temp_dir().join(format!("cfa4-route-rocm-{}-{name}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            fs::create_dir_all(&dir).unwrap();
            Tree(dir)
        }

        fn file(&self, rel: &str, content: &str) {
            let p = self.0.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, content).unwrap();
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn inventory_with(vendor: Option<Vendor>) -> Inventory {
        let mut inv = Inventory::default();
        if let Some(v) = vendor {
            inv.add(Device {
                id: DeviceId::new("gpu:test").unwrap(),
                kind: DeviceKind::Gpu,
                vendor: v,
                name: "test".into(),
                driver: None,
                pci_device: None,
                free_memory_mb: None,
            });
        }
        inv
    }

    #[test]
    fn a_machine_without_rocm_is_unchanged() {
        assert_eq!(probe(Path::new("/nonexistent/cfa4")), Runtime::default());
        let t = Tree::new("empty");
        assert_eq!(probe(&t.0), Runtime::default());
        assert!(!Runtime::default().usable());
    }

    #[test]
    fn finds_kfd_library_and_version() {
        let t = Tree::new("full");
        t.file("dev/kfd", "");
        t.file("usr/lib/x86_64-linux-gnu/libamdhip64.so.7", "");
        t.file("opt/rocm/.info/version", "7.1.0-1\n");
        let rt = probe(&t.0);
        assert_eq!(rt, Runtime { kfd: true, hip_library: true, version: Some("7.1.0-1".into()) });
        assert!(rt.usable());
    }

    #[test]
    fn a_malformed_or_oversized_version_is_ignored() {
        let t = Tree::new("badver");
        t.file("opt/rocm/.info/version", "7.1; rm -rf /");
        assert_eq!(probe(&t.0).version, None);
        t.file("opt/rocm/.info/version", &"9".repeat(500));
        assert_eq!(probe(&t.0).version, None);
        // a valid-looking prefix followed by whitespace and a forbidden tail is truncated input
        t.file("opt/rocm/.info/version", &format!("7.1.0{};bad", " ".repeat(28)));
        assert_eq!(probe(&t.0).version, None);
        t.file("opt/rocm/.info/version", "7.1.0\r\n");
        assert_eq!(probe(&t.0).version, Some("7.1.0".into()));
    }

    #[test]
    fn only_real_hip_libraries_count() {
        for (name, ok) in [
            ("libamdhip64.so", true),
            ("libamdhip64.so.7", true),
            ("libamdhip64.so.7.1.70100", true),
            ("libamdhip64.so.backup", false),
            ("libamdhip64.so.", false),
            ("libamdhip64.so.7..1", false),
            ("xlibamdhip64.so", false),
        ] {
            assert_eq!(is_hip_name(name), ok, "{name}");
        }
        let t = Tree::new("hiplinks");
        let dir = t.0.join("usr/lib/x86_64-linux-gnu");
        fs::create_dir_all(&dir).unwrap();
        std::os::unix::fs::symlink(dir.join("missing-target"), dir.join("libamdhip64.so.7")).unwrap();
        assert!(!probe(&t.0).hip_library, "a broken symlink is not a library");
        t.file("usr/lib/x86_64-linux-gnu/libamdhip64.so.7.1.0", "");
        std::fs::remove_file(dir.join("libamdhip64.so.7")).unwrap();
        std::os::unix::fs::symlink(dir.join("libamdhip64.so.7.1.0"), dir.join("libamdhip64.so.7")).unwrap();
        assert!(probe(&t.0).hip_library, "a valid symlink and a real file count");
        t.file("opt/rocm/lib/libamdhip64.so.backup", "");
        assert!(has_hip_library(&dir));
    }

    #[test]
    fn assessment_follows_gpu_and_runtime() {
        let full = Runtime { kfd: true, hip_library: true, version: None };
        let amd = inventory_with(Some(Vendor::Amd));
        assert_eq!(assess(&amd, &full).availability, Availability::GpuExperimental);
        assert_eq!(assess(&amd, &Runtime::default()).availability, Availability::CpuOnly);
        let no_lib = Runtime { kfd: true, hip_library: false, version: None };
        assert!(assess(&amd, &no_lib).reason.contains("HIP runtime library"));
        let nv = inventory_with(Some(Vendor::Nvidia));
        let a = assess(&nv, &full);
        assert_eq!((a.availability, a.amd_gpus), (Availability::Unavailable, 0));
        assert_eq!(assess(&inventory_with(None), &full).availability, Availability::Unavailable);
    }
}
