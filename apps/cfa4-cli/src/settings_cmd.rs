//! `cfa4-cli settings …` and `cfa4-cli hardware`: the backend of the Qt Settings window
//! (`python/cfa4_devtools/qt_settings.py`). The Qt shell runs these as short local processes on a
//! worker thread (ADR F8): no running editor, no network.
//!
//! `settings` works on the preferences file of the data directory (`<data dir>/preferences.json`,
//! the file the desktop app reads), through the same `prefs.*` commands as the app, so values are
//! validated, clamped and written atomically exactly as there.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use cfa4_engine::Session;
use cfa4_engine::autosave::Preferences;
use cfa4_route::catalog::{self, Entry, Maturity};
use cfa4_route::{Backend, BackendId, Device, DeviceKind, Family, Inventory, Reason, Router, Table, Task, Vendor};
use serde_json::{Value, json};

/// A headless session whose preferences are the data directory's file: `prefs.set` and
/// `prefs.reset` save back to it.
fn session(data_dir: &Path) -> Session {
    let path = data_dir.join("preferences.json");
    let mut s = Session::default();
    s.prefs = Preferences::load(&path);
    s.prefs_path = Some(path);
    s
}

/// The Media Backends switches of the data directory's preferences, as the app applies them at
/// startup, for a command that reads media itself (`cfa4-cli qc`: its second-opinion reading
/// uses FFmpeg only while Settings ▸ Media Backends has it on). No preferences file: the defaults.
pub fn apply_media_backend_switches(data_dir: Option<PathBuf>) {
    if let Some(dir) = data_dir {
        session(&dir).prefs.apply_media_backends();
    }
}

/// `settings schema [category]`, `settings get [key]`, `settings set '<{"key": value, …}>'`,
/// `settings reset [category]`.
pub fn settings(action: &str, arg: Option<&str>, data_dir: Option<PathBuf>) -> Result<Value, String> {
    let dir = data_dir.ok_or("no CFA4 data directory (set --data-dir, CFA4_DATA_DIR or HOME)")?;
    let mut s = session(&dir);
    let (id, params) = match action {
        "schema" => ("prefs.schema", arg.map_or(json!({}), |c| json!({ "category": c }))),
        "get" => ("prefs.get", arg.map_or(json!({}), |k| json!({ "key": k }))),
        "set" => {
            let raw = arg.ok_or("settings set needs a JSON object of key → value")?;
            let values: Value = serde_json::from_str(raw).map_err(|e| format!("settings set: invalid JSON: {e}"))?;
            if values.as_object().is_none_or(|m| m.is_empty()) {
                return Err("settings set needs a non-empty JSON object of key → value".into());
            }
            ("prefs.set", json!({ "values": values }))
        }
        "reset" => ("prefs.reset", arg.map_or(json!({}), |c| json!({ "category": c }))),
        other => return Err(format!("unknown settings action `{other}` (schema, get, set, reset)")),
    };
    s.execute(id, params).map_err(|e| e.to_string())
}

/// `cfa4-cli media-backends`: what Settings ▸ Media & Playback ▸ Media Backends shows under its
/// switches: the own engine and the supplementary backends (FFmpeg, GStreamer; ADR 0005) in the
/// order they are tried, each with whether it is compiled in, available and switched on, its
/// version, licence and problem, and the patent-restricted codecs (Ubuntu model). The switches
/// are read from the data directory's preferences, as the app does at startup.
pub fn media_backends(data_dir: Option<PathBuf>) -> Result<Value, String> {
    let mut s = match data_dir {
        Some(dir) => session(&dir),
        None => Session::default(),
    };
    s.prefs.apply_media_backends();
    s.execute("media.backends", json!({})).map_err(|e| e.to_string())
}

/// The accelerator inventory (GPUs and NPUs from sysfs), the backend chain per family and the
/// vendor-neutrality coverage: what the Settings ▸ Hardware & Devices ▸ Accelerators page shows.
pub fn hardware() -> Value {
    let table = match Table::user_file_path() {
        Some(path) => Table::builtin_with_user_file(&path),
        None => Table::builtin().map(|t| (t, None)),
    };
    let root = Path::new("/");
    let mut report = hardware_from(cfa4_route::probe::probe(root), cfa4_route::rocm::probe(root), table);
    // where each GPU sits (GPU plan U4): NUMA node, PCIe link, NVLink
    if let Some(obj) = report.as_object_mut() {
        obj.insert("topology".into(), json!({ "gpus": cfa4_platform::topology::gpus() }));
    }
    // card-to-card memory sharing (CFA4-VRAMSHARE-001 WP-07a): only with two or more NVIDIA GPUs
    if let Some(sharing) = cfa4_platform::peer_sharing::report()
        && let Some(obj) = report.as_object_mut()
    {
        obj.insert("peerSharing".into(), peer_sharing_json(&sharing));
    }
    report
}

fn peer_sharing_json(report: &cfa4_platform::peer_sharing::Report) -> Value {
    let pairs: Vec<Value> = report
        .pairs
        .iter()
        .map(|p| {
            let checks: Vec<Value> = p.checks.iter().map(|(id, c)| json!({ "id": id, "status": c.name() })).collect();
            json!({ "a": p.a, "b": p.b, "state": p.state.name(), "checks": checks })
        })
        .collect();
    json!({ "state": report.state.name(), "pairs": pairs })
}

/// The PTP/MTP cameras and phones on USB (`devices.usbCameras`, CFA4-SETTINGS-HW-006 R1).
pub fn usb_cameras() -> Value {
    serde_json::to_value(cfa4_route::usb::usb_cameras(Path::new("/"))).unwrap_or_else(|e| json!({"devices": [], "notes": [e.to_string()]}))
}

/// The pen tablets and pen displays (`devices.tablets`, CFA4-DIGITAL-DRAWING-001 D2).
pub fn tablets() -> Value {
    serde_json::to_value(cfa4_route::tablets::tablets(Path::new("/"))).unwrap_or_else(|e| json!({"devices": [], "notes": [e.to_string()]}))
}

/// The machine's memory, swap, zram and cgroup limit (`hardware.memory`, CFA4-SETTINGS-HW-008 N).
pub fn memory() -> Value {
    serde_json::to_value(cfa4_route::memory::memory(Path::new("/"))).unwrap_or_else(|e| json!({"zram": [], "notes": [e.to_string()]}))
}

/// A backend as the catalogue describes it: it runs on every device of the kinds it lists (on the
/// proprietary driver for NVDEC / NVENC / CUDA, on a VA-API driver for VA-API) and takes every
/// task. No driver is opened: the Settings page shows what the table and the devices allow, the
/// running app's own driver probes decide per stream (`perf.stats` `route.*`).
/// One id can name a backend in several families (`software` decodes and encodes): one `Listed`
/// holds its implemented entries in all of them.
struct Listed {
    id: BackendId,
    entries: Vec<&'static Entry>,
}

impl Listed {
    fn runs_on(e: &Entry, d: &Device) -> bool {
        e.runs_on.contains(&d.kind)
            && match e.vendor_lock {
                Some(Vendor::Nvidia) => d.is_nvidia_proprietary(),
                Some(v) => d.vendor == v,
                None if e.backend == "vaapi" => d.has_vaapi_driver(),
                None => true,
            }
    }
}

impl Backend for Listed {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        inventory.devices().iter().filter(|d| self.entries.iter().any(|e| Self::runs_on(e, d))).collect()
    }

    fn accepts(&self, _task: &Task, _device: &Device) -> Result<(), String> {
        Ok(())
    }

    fn serves(&self, family: Family) -> bool {
        self.entries.iter().any(|e| e.family == family)
    }
}

/// Every implemented GPU backend of the catalogue and whether this GPU's vendor and driver allow
/// it (`reason` says why not). Whether the driver libraries load is the codec probes' answer
/// ([`crate::gpu_report`]).
fn backends_of(d: &Device) -> Value {
    let gpu: Vec<&'static Entry> = catalog::CATALOG.iter().filter(|e| e.maturity == Maturity::Implemented && e.runs_on.contains(&DeviceKind::Gpu)).collect();
    let mut ids: Vec<&str> = gpu.iter().map(|e| e.backend).collect();
    ids.sort_unstable();
    ids.dedup();
    ids.into_iter()
        .map(|id| {
            let mut entries = gpu.iter().filter(|e| e.backend == id);
            let usable = entries.clone().any(|e| Listed::runs_on(e, d));
            let reason = (!usable).then(|| match entries.next() {
                Some(e) if e.vendor_lock == Some(Vendor::Nvidia) => "needs an NVIDIA GPU on the proprietary driver",
                Some(e) if e.vendor_lock.is_some() => "needs another vendor's GPU",
                _ => "needs a GPU with a VA-API driver",
            });
            json!({ "backend": id, "usable": usable, "reason": reason })
        })
        .collect()
}

/// `table` is the routing table with the reason the user's file was rejected, if it was: that
/// reason goes to the notes, so the page says why the shipped routes are shown.
fn hardware_from(inventory: Inventory, rocm: cfa4_route::rocm::Runtime, table: Result<(Table, Option<String>), cfa4_route::Error>) -> Value {
    let devices: Vec<Value> = inventory
        .devices()
        .iter()
        .filter(|d| d.kind != DeviceKind::Cpu)
        .map(|d| {
            let mut v = json!({ "kind": d.kind, "vendor": d.vendor, "pci_vendor": pci_vendor(d), "name": d.name, "driver": d.driver, "pci_device": d.pci_device, "node": d.id });
            if d.kind == DeviceKind::Gpu
                && let Some(obj) = v.as_object_mut()
            {
                obj.insert("backends".into(), backends_of(d));
            }
            // GPU Unlock datasheet (CFA4-SETTINGS-HW-007): NVIDIA GPUs only, by the exact PCI id
            if let (DeviceKind::Gpu, Some(vendor), Some(device)) = (d.kind, pci_vendor(d), d.pci_device)
                && let Some(verdict) = cfa4_route::gpu_unlock::lookup(vendor, device)
                && let Some(obj) = v.as_object_mut()
            {
                obj.insert("gpuUnlock".into(), serde_json::to_value(verdict).unwrap_or(Value::Null));
            }
            v
        })
        .collect();
    // AMD / ROCm (CFA4-ROCM-TECHNOLOGY-ADAPTATION-001 F2): read-only, experimental until tested
    let amd = json!({ "assessment": cfa4_route::rocm::assess(&inventory, &rocm), "rocm": rocm });
    let mut notes: Vec<String> = inventory.notes().to_vec();
    let plans = match table {
        Ok((table, warning)) => {
            if let Some(w) = warning {
                log::warn!("routing table: {w}; using the shipped table");
                notes.push(format!("routing table: {w}; using the shipped table"));
            }
            plans(table, inventory)
        }
        Err(e) => {
            log::warn!("routing table: {e}");
            notes.push(format!("routing table: {e}"));
            Vec::new()
        }
    };
    let inventory_json = json!({ "devices": devices, "notes": notes });
    let gpu_unlock = serde_json::to_value(cfa4_route::gpu_unlock::snapshot()).unwrap_or(Value::Null);
    json!({ "inventory": inventory_json, "plans": plans, "coverage": cfa4_route::coverage(), "gpuUnlock": gpu_unlock, "amd": amd })
}

/// The PCI vendor id of a device (for the PCI ID column and the pci.ids model lookup), from the
/// vendor the probe read from it: AMD graphics carry ATI's id, AMD NPUs AMD's own.
fn pci_vendor(d: &Device) -> Option<u16> {
    d.pci_device?;
    match (d.vendor, d.kind) {
        (Vendor::Nvidia, _) => Some(0x10de),
        (Vendor::Amd, DeviceKind::Npu) => Some(0x1022),
        (Vendor::Amd, _) => Some(0x1002),
        (Vendor::Intel, _) => Some(0x8086),
        (Vendor::Other, _) => None,
    }
}

/// One plan per family: the backends tried in order (each once, best device first) and the ones
/// passed over, with why.
fn plans(table: Table, inventory: Inventory) -> Vec<Value> {
    let mut router = Router::new(table, inventory, cfa4_route::Preferences::default());
    let implemented: Vec<&'static Entry> = catalog::CATALOG.iter().filter(|e| e.maturity == Maturity::Implemented).collect();
    let mut ids: Vec<&str> = implemented.iter().map(|e| e.backend).collect();
    ids.sort_unstable();
    ids.dedup();
    for name in ids {
        if let Ok(id) = BackendId::new(name) {
            let entries = implemented.iter().copied().filter(|e| e.backend == name).collect();
            router.register(Arc::new(Listed { id, entries }));
        }
    }
    Family::ALL
        .into_iter()
        .filter_map(|family| {
            let task = Task::new(family.key(), family).ok()?;
            let chain = router.chain(&task);
            let mut backends: Vec<&str> = Vec::new();
            for r in &chain.routes {
                if !backends.contains(&r.backend.as_str()) {
                    backends.push(r.backend.as_str());
                }
            }
            let skipped: Vec<Value> = chain
                .declined
                .iter()
                .filter(|d| !backends.contains(&d.backend.as_str()))
                .map(|d| {
                    let reason = serde_json::to_value(&d.reason).unwrap_or(Value::Null);
                    let needs = match &d.reason {
                        Reason::Declined { why } => why.clone(),
                        Reason::NotEnoughMemory { need_mb, free_mb } => format!("needs {need_mb} MiB free video memory, {free_mb} MiB free"),
                        _ => String::new(),
                    };
                    json!({ "backend": d.backend, "device": d.device, "reason": reason["kind"], "needs": needs })
                })
                .collect();
            Some(json!({ "workload": family.key(), "chain": backends, "routes": chain.routes, "skipped": skipped }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-cli-settings-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn set_persists_and_get_reads_back() {
        let d = tmp("persist");
        let r = settings("set", Some(r#"{"timeline.autoScroll": "smoothScroll"}"#), Some(d.clone())).unwrap();
        assert_eq!(r["timeline"]["autoScroll"], "smoothScroll");
        assert!(d.join("preferences.json").is_file());
        assert_eq!(settings("get", Some("timeline.autoScroll"), Some(d.clone())).unwrap(), "smoothScroll");
        settings("reset", Some("timeline"), Some(d.clone())).unwrap();
        assert_eq!(settings("get", Some("timeline.autoScroll"), Some(d)).unwrap(), "pageScroll");
    }

    #[test]
    fn hostile_input_is_an_error_not_a_crash() {
        let d = tmp("hostile");
        for bad in ["", "[]", "{}", "{", r#"{"nope.key": 1}"#, r#"{"timeline.autoScroll": "sideways"}"#, "null"] {
            assert!(settings("set", Some(bad), Some(d.clone())).is_err(), "{bad}");
        }
        assert!(settings("set", None, Some(d.clone())).is_err());
        assert!(settings("frobnicate", None, Some(d.clone())).is_err());
        assert!(settings("schema", Some("nope"), Some(d.clone())).is_err());
        assert!(settings("get", None, None).is_err());
        // a corrupt preferences file loads as the defaults
        std::fs::write(d.join("preferences.json"), b"\xff not json").unwrap();
        assert_eq!(settings("get", Some("timeline.autoScroll"), Some(d)).unwrap(), "pageScroll");
    }

    #[test]
    fn schema_lists_groups() {
        let d = tmp("schema");
        let r = settings("schema", None, Some(d)).unwrap();
        let groups: Vec<&str> = r["groups"].as_array().unwrap().iter().filter_map(|g| g["id"].as_str()).collect();
        assert!(groups.contains(&"hardware"));
        let memory = r["categories"].as_array().unwrap().iter().find(|c| c["id"] == "memory").unwrap();
        assert_eq!(memory["group"], "hardware");
    }

    #[test]
    fn media_backends_lists_the_engine_first_and_reads_the_switches() {
        let d = tmp("backends");
        settings("set", Some(r#"{"mediaBackends.ffmpeg": false}"#), Some(d.clone())).unwrap();
        let v = media_backends(Some(d.clone())).unwrap();
        // the switch is process-wide: put the default back at once for the other tests
        cfa4_media::set_backend_enabled("ffmpeg", true);
        let list = v["backends"].as_array().unwrap();
        assert_eq!(list[0]["id"], "builtin");
        assert_eq!(list[0]["canDisable"], false);
        // the router's chain of the fallbacks comes with the list (ADR 0005 step 2)
        assert_eq!(v["route"]["task"], "media.fallback", "{v}");
        assert_eq!(v["route"]["routes"][0]["backend"], "software", "our engine first: {v}");
        // the switch is read from the data directory, as the app does at startup. The check reads
        // the preferences, not the process-wide switch: the other tests of this binary run in
        // parallel, and every Session they create or `settings set` they call moves that switch.
        assert!(!session(&d).prefs.media_backends.ffmpeg);
        assert!(media_backends(None).is_ok());
    }

    #[test]
    fn hardware_reports_the_cpu_fallback_without_devices() {
        let v = hardware_from(Inventory::default(), Default::default(), Table::builtin().map(|t| (t, None)));
        let plans = v["plans"].as_array().unwrap();
        assert_eq!(plans.len(), Family::ALL.len());
        for p in plans {
            assert_eq!(p["routes"].as_array().unwrap().last().unwrap()["device"], "cpu", "{p}");
            assert!(p["chain"].as_array().unwrap().iter().all(|b| b.is_string()), "{p}");
        }
        assert!(v["inventory"]["devices"].as_array().unwrap().is_empty());
        assert_eq!(v["coverage"].as_array().unwrap().len(), Family::ALL.len());
    }

    #[test]
    fn hardware_notes_a_rejected_routing_file() {
        let v = hardware_from(Inventory::default(), Default::default(), Table::builtin().map(|t| (t, Some("bad TOML".into()))));
        assert!(v["inventory"]["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("bad TOML")), "{v}");
        assert!(!v["plans"].as_array().unwrap().is_empty());
        let v = hardware_from(Inventory::default(), Default::default(), Err(cfa4_route::Error::Table("unreadable".into())));
        assert!(v["plans"].as_array().unwrap().is_empty());
        assert!(v["inventory"]["notes"][0].as_str().unwrap().contains("unreadable"), "{v}");
    }

    #[test]
    fn hardware_routes_a_vaapi_gpu_and_skips_nvidia_only_backends() {
        let gpu = Device {
            id: cfa4_route::DeviceId::new("gpu:renderd128").unwrap(),
            kind: DeviceKind::Gpu,
            vendor: Vendor::Amd,
            name: "AMD GPU".into(),
            driver: Some("amdgpu".into()),
            pci_device: Some(0x73bf),
            free_memory_mb: None,
        };
        let v = hardware_from(Inventory::new([gpu]), Default::default(), Table::builtin().map(|t| (t, None)));
        let decode = v["plans"].as_array().unwrap().iter().find(|p| p["workload"] == "codec_decode").unwrap();
        let chain: Vec<&str> = decode["chain"].as_array().unwrap().iter().filter_map(Value::as_str).collect();
        // our engine (VA-API, then the software decoders) first, then the supplementary backends;
        // on an AMD GPU the FFmpeg backend's AMF decoders come before its software decoders
        assert_eq!(chain, ["vaapi", "software", "ffmpeg-amf", "vvdec", "ffmpeg", "gstreamer"]);
        assert!(decode["skipped"].as_array().unwrap().iter().any(|s| s["backend"] == "nvdec"), "{decode}");
        assert_eq!(v["inventory"]["devices"][0]["driver"], "amdgpu");
        assert_eq!(v["inventory"]["devices"][0]["pci_vendor"], 0x1002);
        assert_eq!(v["inventory"]["devices"][0]["pci_device"], 0x73bf);
        assert!(v["inventory"]["devices"][0].get("gpuUnlock").is_none(), "no GPU Unlock line on a non-NVIDIA GPU");
        // no ROCm runtime: the AMD GPU is reported as CPU only, never as accelerated
        assert_eq!(v["amd"]["assessment"]["availability"], "cpu_only");
        assert_eq!(v["amd"]["assessment"]["amd_gpus"], 1);
    }

    #[test]
    fn hardware_reports_an_amd_gpu_with_a_rocm_runtime_as_experimental() {
        let gpu = Device {
            id: cfa4_route::DeviceId::new("gpu:renderd128").unwrap(),
            kind: DeviceKind::Gpu,
            vendor: Vendor::Amd,
            name: "AMD GPU".into(),
            driver: Some("amdgpu".into()),
            pci_device: Some(0x73bf),
            free_memory_mb: None,
        };
        let rocm = cfa4_route::rocm::Runtime { kfd: true, hip_library: true, version: Some("7.1.0".into()) };
        let v = hardware_from(Inventory::new([gpu]), rocm, Table::builtin().map(|t| (t, None)));
        assert_eq!(v["amd"]["assessment"]["availability"], "gpu_experimental");
        assert_eq!(v["amd"]["rocm"]["version"], "7.1.0");
        let none = hardware_from(Inventory::default(), Default::default(), Table::builtin().map(|t| (t, None)));
        assert_eq!(none["amd"]["assessment"]["availability"], "unavailable");
    }

    #[test]
    fn hardware_adds_the_gpu_unlock_datasheet_to_nvidia_gpus() {
        let gpu = |node: &str, device: u16| Device {
            id: cfa4_route::DeviceId::new(node).unwrap(),
            kind: DeviceKind::Gpu,
            vendor: Vendor::Nvidia,
            name: "NVIDIA GPU".into(),
            driver: Some("nvidia".into()),
            pci_device: Some(device),
            free_memory_mb: None,
        };
        // the reference machine: RTX A1000 and RTX A4000, both unsupported (full tensor rate already)
        let v = hardware_from(
            Inventory::new([gpu("gpu:renderd128", 0x25b0), gpu("gpu:renderd129", 0x2705)]),
            Default::default(),
            Table::builtin().map(|t| (t, None)),
        );
        assert_eq!(v["inventory"]["devices"][0]["gpuUnlock"]["status"], "unsupported");
        assert_eq!(v["inventory"]["devices"][1]["gpuUnlock"]["status"], "experimental");
        assert_eq!(v["inventory"]["devices"][1]["gpuUnlock"]["switch"], "ad103_experimental");
        assert_eq!(v["gpuUnlock"]["date"], "2026-11-29");
        assert_eq!(v["gpuUnlock"]["watchlist"].as_array().unwrap().len(), 2);
    }
}
