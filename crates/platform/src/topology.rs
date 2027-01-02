//! Where each GPU sits: NUMA node, PCIe link and NVLink (CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001
//! U4). Read only: it reads `/sys` and asks NVML, needs no root and decides nothing. The names
//! follow AHTO's `TopologyProfile`. Whether two cards can copy between each other is not inferred
//! here: [`crate::peer_sharing`] lists what stands in the way.
//!
//! `None` means unknown, never "no".

use std::fs;
use std::io::Read;
use std::path::Path;

use cfa4_tasks::gpumem::PciAddress;
use serde::Serialize;

const MAX_GPUS: usize = 16;
const MAX_PCI_ENTRIES: usize = 4096;
const MAX_ATTR_BYTES: u64 = 64;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuTopology {
    pub pci_bus_id: String,
    /// `None` when the kernel reports none (`-1` on a single-node board).
    pub numa_node: Option<u32>,
    /// The link as negotiated now, for example `16.0 GT/s PCIe`; an idle card may train down.
    pub pcie_link_speed: Option<String>,
    pub pcie_link_width: Option<u32>,
    /// What card and slot can do at most.
    pub pcie_max_link_speed: Option<String>,
    pub pcie_max_link_width: Option<u32>,
    /// Whether an NVLink is active; `None` unless NVML says.
    pub nvlink: Option<bool>,
}

/// Every display-class PCI device under `root`, in address order. `nvlink` is what NVML said,
/// by PCI address.
pub fn gpus_at(root: &Path, nvlink: &[(PciAddress, bool)]) -> Vec<GpuTopology> {
    let Ok(entries) = fs::read_dir(root.join("sys/bus/pci/devices")) else { return Vec::new() };
    let mut found: Vec<GpuTopology> = entries
        .flatten()
        .take(MAX_PCI_ENTRIES)
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let address = PciAddress::parse(&name)?;
            let dir = e.path();
            // base class 0x03: display controllers
            if !read(&dir.join("class"))?.starts_with("0x03") {
                return None;
            }
            let width = |file: &str| read(&dir.join(file)).and_then(|v| v.parse::<u32>().ok()).filter(|w| (1..=32).contains(w));
            let speed = |file: &str| read(&dir.join(file)).filter(|v| v.contains("GT/s"));
            Some(GpuTopology {
                numa_node: read(&dir.join("numa_node")).and_then(|v| v.parse().ok()),
                pcie_link_speed: speed("current_link_speed"),
                pcie_link_width: width("current_link_width"),
                pcie_max_link_speed: speed("max_link_speed"),
                pcie_max_link_width: width("max_link_width"),
                nvlink: nvlink.iter().find(|(a, _)| *a == address).map(|(_, on)| *on),
                pci_bus_id: name,
            })
        })
        .collect();
    found.sort_by(|a, b| a.pci_bus_id.cmp(&b.pci_bus_id));
    found.truncate(MAX_GPUS);
    found
}

/// [`gpus_at`] on this machine.
pub fn gpus() -> Vec<GpuTopology> {
    let root = Path::new("/");
    let found = gpus_at(root, &[]);
    // the NVIDIA library is opened only where an NVIDIA GPU is listed
    let nvidia = found.iter().any(|g| read(&root.join("sys/bus/pci/devices").join(&g.pci_bus_id).join("vendor")).as_deref() == Some("0x10de"));
    if !nvidia {
        return found;
    }
    let nvlink: Vec<(PciAddress, bool)> = crate::nvml::devices().iter().filter_map(|d| Some((d.pci, d.nvlink?))).collect();
    gpus_at(root, &nvlink)
}

fn read(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path).ok()?.take(MAX_ATTR_BYTES).read_to_string(&mut text).ok()?;
    Some(text.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fake_tree_gives_numa_and_link_and_leaves_the_rest_unknown() {
        let root = std::env::temp_dir().join(format!("cfa4-topology-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let device = |address: &str, files: &[(&str, &str)]| {
            let dir = root.join("sys/bus/pci/devices").join(address);
            fs::create_dir_all(&dir).unwrap();
            for (name, value) in files {
                fs::write(dir.join(name), value).unwrap();
            }
        };
        let link =
            [("current_link_speed", "2.5 GT/s PCIe\n"), ("current_link_width", "16\n"), ("max_link_speed", "16.0 GT/s PCIe\n"), ("max_link_width", "16\n")];
        device("0000:82:00.0", &[&[("class", "0x030000\n"), ("numa_node", "1\n")][..], &link[..]].concat());
        device("0000:03:00.0", &[("class", "0x030200\n"), ("numa_node", "-1\n"), ("current_link_speed", "Unknown\n"), ("current_link_width", "255\n")]);
        device("0000:00:1f.0", &[("class", "0x060100\n")]);
        let found = gpus_at(&root, &[(PciAddress { domain: 0, bus: 0x82, device: 0, function: 0 }, false)]);
        let _ = fs::remove_dir_all(&root);
        assert_eq!(found.len(), 2, "only display controllers");
        let (a, b) = (&found[0], &found[1]);
        assert_eq!((a.pci_bus_id.as_str(), a.numa_node, &a.pcie_link_speed, a.pcie_link_width, a.nvlink), ("0000:03:00.0", None, &None, None, None));
        assert_eq!((b.numa_node, b.pcie_link_speed.as_deref(), b.pcie_link_width, b.nvlink), (Some(1), Some("2.5 GT/s PCIe"), Some(16), Some(false)));
        assert_eq!((b.pcie_max_link_speed.as_deref(), b.pcie_max_link_width), (Some("16.0 GT/s PCIe"), Some(16)));
    }
}
