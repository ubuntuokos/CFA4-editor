//! The capability and compatibility report of the machine's GPUs
//! (CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001 §21.9 U1): what `hardware.inventory` says about each
//! GPU beyond the probe of `/sys`, and `hardware.compatibilityReport`, the same as one document
//! the user can save.
//!
//! Every value is what a driver or the kernel reports on this machine. What nobody reports is
//! `null`, never a guess. The hardware codec probes open the device the decoder and the encoder
//! open (the first CUDA device, the first VA-API render node), so their answers are attributed to
//! that card only. Nothing is sent anywhere; serial numbers, user names and home paths are not in
//! the report.

use std::io::Read;
use std::path::Path;

use cfa4_platform::nvdec::cuvid::DecodeSupport;
use cfa4_platform::vaapi::va::Support as VaSupport;
use cfa4_tasks::Snapshot;
use serde_json::{Map, Value, json};

/// Version of the `hardware.compatibilityReport` document.
pub const SCHEMA: u32 = 1;
/// Largest kernel or driver version file read (bytes).
const MAX_TEXT_BYTES: u64 = 256;

/// What a Vulkan adapter (through wgpu) says about one GPU.
#[derive(Clone, Debug, PartialEq)]
pub struct AdapterFacts {
    /// Lower-case PCI address; `None` where the driver publishes none.
    pub pci: Option<String>,
    pub name: String,
    pub driver: String,
    pub driver_info: String,
    pub integrated: Option<bool>,
    pub shader_f16: bool,
    pub shader_f64: bool,
    pub ray_query: bool,
    pub max_buffer_size: u64,
    pub max_storage_buffer_binding_size: u64,
    pub max_texture_dimension_2d: u32,
}

/// NVENC on the first CUDA device.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct NvencSupport {
    pub h264: bool,
    pub hevc: bool,
    pub hevc_10bit: bool,
}

/// What the drivers of this machine answered. Probing opens them, so it is done once per report
/// refresh.
#[derive(Clone, Debug)]
pub struct Probes {
    pub adapters: Vec<AdapterFacts>,
    pub nvdec: Result<DecodeSupport, String>,
    pub nvenc: Result<(Option<String>, NvencSupport), String>,
    pub vaapi: Result<VaSupport, String>,
}

impl Default for Probes {
    fn default() -> Self {
        let none = || "not probed".to_string();
        Self { adapters: Vec::new(), nvdec: Err(none()), nvenc: Err(none()), vaapi: Err(none()) }
    }
}

/// Run a driver probe; a panic in a driver binding is an answer, not the end of the program.
fn guarded<T>(what: &str, probe: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(probe)).unwrap_or_else(|_| Err(format!("the {what} probe panicked")))
}

fn adapter_facts() -> Vec<AdapterFacts> {
    cfa4_gpu::transfer::vulkan_adapters()
        .iter()
        .filter_map(|a| {
            let info = a.get_info();
            // the software rasteriser is not one of the machine's GPUs
            if info.device_type == wgpu::DeviceType::Cpu {
                return None;
            }
            let features = a.features();
            let limits = a.limits();
            Some(AdapterFacts {
                pci: Some(info.device_pci_bus_id.to_ascii_lowercase()).filter(|p| !p.is_empty()),
                name: info.name,
                driver: info.driver,
                driver_info: info.driver_info,
                integrated: match info.device_type {
                    wgpu::DeviceType::IntegratedGpu => Some(true),
                    wgpu::DeviceType::DiscreteGpu => Some(false),
                    _ => None,
                },
                shader_f16: features.contains(wgpu::Features::SHADER_F16),
                shader_f64: features.contains(wgpu::Features::SHADER_F64),
                ray_query: features.contains(wgpu::Features::EXPERIMENTAL_RAY_QUERY),
                max_buffer_size: limits.max_buffer_size,
                max_storage_buffer_binding_size: limits.max_storage_buffer_binding_size,
                max_texture_dimension_2d: limits.max_texture_dimension_2d,
            })
        })
        .collect()
}

/// Ask the drivers. `gpus` is whether the machine has a GPU at all: without one no driver library
/// is opened.
pub fn probe(gpus: bool) -> Probes {
    if !gpus {
        let none = || "this machine has no GPU".to_string();
        return Probes { adapters: Vec::new(), nvdec: Err(none()), nvenc: Err(none()), vaapi: Err(none()) };
    }
    Probes {
        adapters: guarded("Vulkan", || Ok(adapter_facts())).unwrap_or_default(),
        nvdec: guarded("NVDEC", cfa4_platform::nvdec::cuvid::decode_support),
        nvenc: guarded("NVENC", || {
            if !cfa4_platform::nvenc::available() {
                return Err("no NVENC session can be opened".into());
            }
            let support = NvencSupport { h264: true, hevc: cfa4_platform::nvenc::hevc_available(), hevc_10bit: cfa4_platform::nvenc::hevc_hdr_available() };
            Ok((cfa4_platform::nvenc::cuda_pci_bus_id(), support))
        }),
        vaapi: guarded("VA-API", cfa4_platform::vaapi::va::support),
    }
}

fn read_text(path: &Path) -> Option<String> {
    let file = std::fs::File::open(path).ok()?;
    let mut text = String::new();
    file.take(MAX_TEXT_BYTES).read_to_string(&mut text).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// The version of a kernel module (`/sys/module/<driver>/version`). In-tree drivers (`amdgpu`,
/// `i915`) have none: their version is the kernel's.
fn module_version(root: &Path, driver: &str) -> Option<String> {
    let plain = !driver.is_empty() && driver.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
    plain.then(|| read_text(&root.join("sys/module").join(driver).join("version")))?
}

/// The PCI address a VA-API render node sits at (`/sys/class/drm/<node>/device` links to it).
fn render_node_pci(root: &Path, node: &str) -> Option<String> {
    let name = Path::new(node).file_name()?;
    let target = std::fs::canonicalize(root.join("sys/class/drm").join(name).join("device")).ok()?;
    Some(target.file_name()?.to_str()?.to_ascii_lowercase())
}

fn codec_map(codecs: &[(&'static str, bool)]) -> Value {
    Value::Object(codecs.iter().map(|(name, on)| ((*name).to_string(), Value::Bool(*on))).collect())
}

fn vulkan_json(a: &AdapterFacts) -> Value {
    json!({
        "name": a.name, "driver": a.driver, "driverInfo": a.driver_info,
        "shaderF16": a.shader_f16, "shaderF64": a.shader_f64, "rayQuery": a.ray_query,
        "limits": {
            "maxBufferSize": a.max_buffer_size,
            "maxStorageBufferBindingSize": a.max_storage_buffer_binding_size,
            "maxTextureDimension2d": a.max_texture_dimension_2d,
        },
    })
}

/// Add `capability` to every GPU of a `hardware.inventory` report that
/// [`cfa4_engine::hardware_prefs::annotate`] has already filled (PCI address, VRAM total), and set
/// `usable` to false on the backends whose driver probe failed on that card.
pub fn annotate(report: &mut Value, root: &Path, snap: &Snapshot, probes: &Probes) {
    let Some(devices) = report.pointer_mut("/inventory/devices").and_then(Value::as_array_mut) else { return };
    let va_pci = probes.vaapi.as_ref().ok().and_then(|v| render_node_pci(root, &v.node));
    for device in devices {
        if device.get("kind").and_then(Value::as_str) != Some("gpu") {
            continue;
        }
        let Some(fields) = device.as_object_mut() else { continue };
        let capability = capability(fields, root, snap, probes, va_pci.as_deref());
        fields.insert("capability".into(), capability);
    }
}

fn capability(device: &mut Map<String, Value>, root: &Path, snap: &Snapshot, probes: &Probes, va_pci: Option<&str>) -> Value {
    let text = |k: &str| device.get(k).and_then(Value::as_str);
    let pci = text("pciAddress").map(str::to_ascii_lowercase);
    let node = text("node").and_then(|id| id.strip_prefix("gpu:")).map(str::to_string);
    let driver_version = text("driver").and_then(|d| module_version(root, d));
    let pci_id =
        device.get("pci_vendor").and_then(Value::as_u64).zip(device.get("pci_device").and_then(Value::as_u64)).map(|(v, d)| format!("{v:04x}:{d:04x}"));
    let same = |other: Option<&str>| pci.is_some() && other == pci.as_deref();

    let adapter = probes.adapters.iter().find(|a| same(a.pci.as_deref()));
    let free = node.as_deref().and_then(|n| snap.nominal.gpus.iter().find(|g| g.node.eq_ignore_ascii_case(n))).and_then(|g| snap.vram_free_bytes(&g.node));

    let nvdec = probes.nvdec.as_ref().ok().filter(|s| same(s.pci.as_deref()));
    let nvenc = probes.nvenc.as_ref().ok().filter(|(p, _)| same(p.as_deref())).map(|(_, s)| s);
    let vaapi = probes.vaapi.as_ref().ok().filter(|_| same(va_pci));
    let mut decode = Map::new();
    let mut encode = Map::new();
    if let Some(s) = nvdec {
        decode.insert("nvdec".into(), codec_map(&s.codecs));
    }
    if let Some(s) = nvenc {
        encode.insert("nvenc".into(), codec_map(&[("h264", s.h264), ("hevc", s.hevc), ("hevc-10bit", s.hevc_10bit)]));
    }
    if let Some(s) = vaapi {
        decode.insert("vaapi".into(), codec_map(&s.decode));
        encode.insert("vaapi".into(), codec_map(&s.encode));
    }
    let initialised = adapter.is_some() || !decode.is_empty() || !encode.is_empty();

    // a backend the vendor and driver allow, whose driver did not load for this card's family
    if let Some(backends) = device.get_mut("backends").and_then(Value::as_array_mut) {
        for backend in backends {
            let failed = match backend.get("backend").and_then(Value::as_str) {
                Some("nvdec") => probes.nvdec.as_ref().err(),
                Some("nvenc") => probes.nvenc.as_ref().err(),
                Some("vaapi") => probes.vaapi.as_ref().err(),
                _ => None,
            };
            if let (Some(why), Some(entry)) = (failed, backend.as_object_mut())
                && entry.get("usable").and_then(Value::as_bool) == Some(true)
            {
                entry.insert("usable".into(), Value::Bool(false));
                entry.insert("reason".into(), Value::String(why.clone()));
            }
        }
    }

    json!({
        "pciId": pci_id,
        "driverVersion": driver_version,
        "integrated": adapter.and_then(|a| a.integrated),
        "vramFreeBytes": free,
        "vulkan": adapter.map(vulkan_json),
        "precision": {
            "fp32": adapter.map(|_| true),
            "fp16": adapter.map(|a| a.shader_f16),
            "fp64": adapter.map(|a| a.shader_f64),
            "bf16": Value::Null,
        },
        "tensor": Value::Null,
        "rayTracing": adapter.map(|a| a.ray_query),
        "memoryBandwidthBytesPerSecond": Value::Null,
        "codecs": if decode.is_empty() && encode.is_empty() { Value::Null } else { json!({ "decode": decode, "encode": encode }) },
        // §21.7: T1 is "a backend initialises here"; T2 and above need recorded evidence (U5)
        "supportTier": if initialised { "T1" } else { "T0" },
    })
}

/// Replace the home directory in every string: driver messages may quote paths.
fn redact(value: &mut Value, home: &str) {
    match value {
        Value::String(s) if s.contains(home) => *s = s.replace(home, "~"),
        Value::Array(items) => items.iter_mut().for_each(|v| redact(v, home)),
        Value::Object(map) => map.values_mut().for_each(|v| redact(v, home)),
        _ => {}
    }
}

/// The `hardware.compatibilityReport` document from an annotated `hardware.inventory` report.
pub fn document(report: &Value, root: &Path, home: Option<&str>) -> Value {
    let field = |k: &str| report.get(k).cloned().unwrap_or(Value::Null);
    let mut document = json!({
        "schema": SCHEMA,
        "program": "cfa4-cli",
        "version": env!("CARGO_PKG_VERSION"),
        "kernel": read_text(&root.join("proc/sys/kernel/osrelease")),
        "inventory": field("inventory"),
        "plans": field("plans"),
        "amd": field("amd"),
        "peerSharing": field("peerSharing"),
    });
    // a home of "/" would rewrite every path
    if let Some(home) = home.filter(|h| h.len() > 1) {
        redact(&mut document, home);
    }
    document
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use cfa4_tasks::resources::{Current, GpuCurrent, GpuNominal, Nominal};

    use super::*;

    const PCI: &str = "0000:07:00.0";

    /// A synthetic `/sys` and `/proc` in a fresh temporary directory, removed on drop.
    struct Tree(PathBuf);

    impl Tree {
        fn new(name: &str) -> Tree {
            let dir = std::env::temp_dir().join(format!("cfa4-gpu-report-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("sys/module/nvidia")).unwrap();
            std::fs::write(dir.join("sys/module/nvidia/version"), "580.65.06\n").unwrap();
            std::fs::create_dir_all(dir.join("proc/sys/kernel")).unwrap();
            std::fs::write(dir.join("proc/sys/kernel/osrelease"), "7.0.0-14-generic\n").unwrap();
            let device = dir.join("sys/devices").join(PCI);
            let node = dir.join("sys/class/drm/renderD128");
            std::fs::create_dir_all(&device).unwrap();
            std::fs::create_dir_all(&node).unwrap();
            std::os::unix::fs::symlink(&device, node.join("device")).unwrap();
            Tree(dir)
        }
    }

    impl Drop for Tree {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn inventory() -> Value {
        json!({"inventory": {"devices": [
            {"kind": "gpu", "node": "gpu:renderd128", "pciAddress": PCI, "driver": "nvidia", "pci_vendor": 0x10de, "pci_device": 0x24b0,
             "backends": [{"backend": "nvdec", "usable": true, "reason": null}, {"backend": "nvenc", "usable": true, "reason": null},
                          {"backend": "vaapi", "usable": false, "reason": "needs a GPU with a VA-API driver"}]},
            {"kind": "npu", "node": "npu:accel0"},
        ]}})
    }

    fn snapshot() -> Snapshot {
        Snapshot {
            nominal: Nominal {
                gpus: vec![GpuNominal {
                    node: "renderD128".into(),
                    vendor: cfa4_route::Vendor::Nvidia,
                    driver: "nvidia".into(),
                    vram_total_bytes: Some(16 << 30),
                    drives_display: Some(false),
                    pci: Some(PCI.into()),
                    pci_id: Some("10de:24b0".into()),
                }],
                ..Nominal::default()
            },
            current: Current { gpus: vec![GpuCurrent { node: "renderD128".into(), vram_used_bytes: Some(1 << 30), busy_percent: None }], ..Current::default() },
            notes: vec![],
        }
    }

    fn adapter() -> AdapterFacts {
        AdapterFacts {
            pci: Some(PCI.into()),
            name: "NVIDIA RTX A4000".into(),
            driver: "NVIDIA".into(),
            driver_info: "580.65.06".into(),
            integrated: Some(false),
            shader_f16: true,
            shader_f64: true,
            ray_query: false,
            max_buffer_size: 1 << 32,
            max_storage_buffer_binding_size: 1 << 30,
            max_texture_dimension_2d: 32768,
        }
    }

    fn probes() -> Probes {
        Probes {
            adapters: vec![adapter()],
            nvdec: Ok(DecodeSupport { pci: Some(PCI.into()), codecs: vec![("h264", true), ("hevc-10bit", false)] }),
            nvenc: Ok((Some(PCI.into()), NvencSupport { h264: true, hevc: true, hevc_10bit: false })),
            vaapi: Err("no VA-API driver".into()),
        }
    }

    #[test]
    fn every_field_comes_from_what_the_drivers_say() {
        let tree = Tree::new("full");
        let mut report = inventory();
        annotate(&mut report, &tree.0, &snapshot(), &probes());
        let c = &report["inventory"]["devices"][0]["capability"];
        assert_eq!(c["pciId"], "10de:24b0");
        assert_eq!(c["driverVersion"], "580.65.06");
        assert_eq!(c["integrated"], false);
        assert_eq!(c["vramFreeBytes"], 15_u64 << 30);
        assert_eq!(c["vulkan"]["name"], "NVIDIA RTX A4000");
        assert_eq!(c["vulkan"]["limits"]["maxTextureDimension2d"], 32768);
        assert_eq!(c["precision"], json!({"fp32": true, "fp16": true, "fp64": true, "bf16": null}));
        assert_eq!((&c["tensor"], &c["rayTracing"], &c["memoryBandwidthBytesPerSecond"]), (&json!(null), &json!(false), &json!(null)));
        assert_eq!(c["codecs"]["decode"]["nvdec"], json!({"h264": true, "hevc-10bit": false}));
        assert_eq!(c["codecs"]["encode"]["nvenc"], json!({"h264": true, "hevc": true, "hevc-10bit": false}));
        assert_eq!(c["supportTier"], "T1");
        assert!(report["inventory"]["devices"][1].get("capability").is_none(), "an NPU is not a GPU");
    }

    #[test]
    fn what_no_driver_says_is_null() {
        let tree = Tree::new("none");
        let mut report = inventory();
        annotate(&mut report, &tree.0, &Snapshot::default(), &Probes::default());
        let d = &report["inventory"]["devices"][0];
        let c = &d["capability"];
        for key in ["integrated", "vramFreeBytes", "vulkan", "tensor", "rayTracing", "codecs"] {
            assert!(c[key].is_null(), "{key}");
        }
        assert_eq!(c["precision"], json!({"fp32": null, "fp16": null, "fp64": null, "bf16": null}));
        assert_eq!(c["supportTier"], "T0");
        // a backend whose driver did not load is not usable, and says why
        assert_eq!(d["backends"][0], json!({"backend": "nvdec", "usable": false, "reason": "not probed"}));
        assert_eq!(d["backends"][2]["reason"], "needs a GPU with a VA-API driver");
    }

    #[test]
    fn a_codec_answer_belongs_to_the_card_it_was_asked_on() {
        let tree = Tree::new("other");
        let mut report = inventory();
        report["inventory"]["devices"][0]["pciAddress"] = json!("0000:41:00.0");
        annotate(&mut report, &tree.0, &snapshot(), &probes());
        let c = &report["inventory"]["devices"][0]["capability"];
        assert!(c["codecs"].is_null() && c["vulkan"].is_null());
        assert_eq!(c["supportTier"], "T0");
    }

    #[test]
    fn a_vaapi_answer_is_the_card_of_its_render_node() {
        let tree = Tree::new("va");
        let mut report = inventory();
        let va = VaSupport { node: "/dev/dri/renderD128".into(), vendor: "driver".into(), decode: vec![("h264", true)], encode: vec![("h264", false)] };
        annotate(&mut report, &tree.0, &snapshot(), &Probes { vaapi: Ok(va), ..Probes::default() });
        let c = &report["inventory"]["devices"][0]["capability"];
        assert_eq!(c["codecs"], json!({"decode": {"vaapi": {"h264": true}}, "encode": {"vaapi": {"h264": false}}}));
    }

    #[test]
    fn the_saved_document_has_no_home_path_and_works_without_a_gpu() {
        let tree = Tree::new("doc");
        let report = json!({"inventory": {"devices": [], "notes": ["cannot read /home/someone/x"]}, "plans": []});
        let d = document(&report, &tree.0, Some("/home/someone"));
        assert_eq!(d["schema"], SCHEMA);
        assert_eq!(d["kernel"], "7.0.0-14-generic");
        assert_eq!(d["inventory"]["notes"][0], "cannot read ~/x");
        assert!(d["peerSharing"].is_null());
        assert_eq!(document(&report, &tree.0, Some("/"))["inventory"]["notes"][0], "cannot read /home/someone/x");
        assert!(probe(false).adapters.is_empty());
    }
}
