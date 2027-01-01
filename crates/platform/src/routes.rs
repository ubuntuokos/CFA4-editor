//! The compute router's decisions for this crate (ADR 0004, phase 1): which hardware video decoder
//! [`crate::register`] puts in front of CFA4's own decoders, whether the NVENC export encoder
//! may act, and which GPU the compositor runs on (the `display` family, CFA4-ACCEL-G5-IV1-001).
//!
//! The order comes from the routing table (`cfa4_route::Table`, the shipped `routing.toml` with the
//! user's `~/.config/cfa4/routing.toml` on top) and the `/sys` device probe. The shipped order is
//! today's: NVDEC, then VA-API, then CFA4's software decoders; hardware encoding stays opt-in per
//! export (Export ▸ Hardware encoding, Off by default), so the encoder decision here is the route an
//! export with hardware encoding Auto takes.
//!
//! Each backend's `accepts` is its own driver probe, asked only when the router reaches it: a
//! working NVDEC means VA-API (whose `vaInitialize` can block on some NVIDIA nodes) is never
//! probed. The decisions are made once per process and published to `cfa4_route::report` for
//! `perf.stats`.

use std::path::Path;
use std::sync::{Arc, OnceLock};

use cfa4_route::{Backend, BackendId, Chain, Decision, Device, DeviceKind, Error, Family, Inventory, Preference, Preferences, Router, Table, Task, Vendor};

/// The task the hardware decoder registration routes (H.264 and HEVC streams).
pub const DECODE_TASK: &str = "video.decode";
/// The task the hardware H.264 export encoder routes.
pub const ENCODE_TASK: &str = "video.encode.h264";
/// The task the hardware H.265 export encoder routes (Export ▸ H.265 is offered where it routes to
/// a hardware encoder: CFA4 has no software HEVC encoder).
pub const ENCODE_HEVC_TASK: &str = "video.encode.hevc";
/// The task the GPU compositor (preview and export rendering) routes: the `display` family.
pub const DISPLAY_TASK: &str = "display.composite";

/// A driver probe: `Ok(description)` when the backend works here, `Err(why)` otherwise.
pub type Probe = Box<dyn Fn() -> Result<String, String> + Send + Sync>;

/// A hardware backend: runs on the GPUs `select` picks, and accepts when its probe succeeds.
struct Hardware {
    id: BackendId,
    family: Family,
    select: fn(&Device) -> bool,
    probe: Probe,
}

impl Backend for Hardware {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        inventory.gpus().filter(|d| (self.select)(d)).collect()
    }

    fn accepts(&self, _task: &Task, _device: &Device) -> Result<(), String> {
        (self.probe)().map(|_| ())
    }

    fn serves(&self, family: Family) -> bool {
        family == self.family
    }
}

/// VA-API: decoding on any GPU with a working display, and H.264 encoding on the GPUs that have a
/// VA-API driver (AMD, Intel, nouveau; NVIDIA's proprietary driver encodes through NVENC).
struct Vaapi {
    id: BackendId,
    decode: Probe,
    encode: Probe,
    encode_hevc: Probe,
}

impl Backend for Vaapi {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        inventory.gpus().collect()
    }

    fn accepts(&self, task: &Task, device: &Device) -> Result<(), String> {
        match task.family {
            Family::CodecEncode => {
                if !device.has_vaapi_driver() {
                    return Err("this GPU has no VA-API driver (NVIDIA's proprietary driver encodes through NVENC)".into());
                }
                if task.id.as_str() == ENCODE_HEVC_TASK { (self.encode_hevc)().map(|_| ()) } else { (self.encode)().map(|_| ()) }
            }
            _ => (self.decode)().map(|_| ()),
        }
    }

    fn serves(&self, family: Family) -> bool {
        matches!(family, Family::CodecDecode | Family::CodecEncode)
    }
}

/// CFA4's own software codecs: the CPU, always.
struct Software(BackendId);

impl Backend for Software {
    fn id(&self) -> &BackendId {
        &self.0
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        inventory.devices().iter().filter(|d| d.kind == DeviceKind::Cpu).collect()
    }

    fn accepts(&self, _task: &Task, _device: &Device) -> Result<(), String> {
        Ok(())
    }
}

/// The driver probes the decoder and encoder routes use (stand-ins in tests).
pub struct Probes {
    pub nvdec: Probe,
    pub vaapi: Probe,
    /// Whether VA-API encodes H.264 here (the display works and a profile has an encode entry
    /// point with the rate control and packed headers CFA4 uses).
    pub vaapi_encode: Probe,
    /// The same for HEVC Main (the `video.encode.hevc` route).
    pub vaapi_encode_hevc: Probe,
}

/// NVDEC needs NVIDIA's proprietary driver.
fn nvidia_proprietary(d: &Device) -> bool {
    d.is_nvidia_proprietary()
}

/// VA-API is tried on every GPU, as before the router: its own probe decides (Mesa also has
/// VA-API drivers for virtual GPUs).
fn any_gpu(_: &Device) -> bool {
    true
}

fn id(s: &str) -> Result<BackendId, Error> {
    BackendId::new(s)
}

/// The route of one task: the decision, or none when no route in the order can take it (an
/// unusable user table), with the chain and every route passed over either way.
#[derive(Debug, Clone)]
pub struct TaskRoute {
    pub decision: Option<Decision>,
    pub chain: Chain,
}

impl TaskRoute {
    fn of(router: &Router, task: &Task) -> TaskRoute {
        match router.choose(task) {
            Ok(d) => TaskRoute { chain: router.fallback_chain(task, &d), decision: Some(d) },
            Err(Error::NoRoute { declined, .. }) => TaskRoute { decision: None, chain: Chain { task: task.id.clone(), routes: Vec::new(), declined } },
            Err(e) => {
                log::warn!("route {}: {e}", task.id);
                TaskRoute { decision: None, chain: Chain { task: task.id.clone(), routes: Vec::new(), declined: Vec::new() } }
            }
        }
    }

    /// The chosen backend, `none` when no route takes the task.
    pub fn backend(&self) -> &str {
        self.decision.as_ref().map_or("none", |d| d.backend.as_str())
    }

    /// The chosen device, `none` when no route takes the task.
    pub fn device(&self) -> &str {
        self.decision.as_ref().map_or("none", |d| d.device.as_str())
    }

    /// Why `backend` was not chosen (its first recorded reason).
    pub fn why_not(&self, backend: &str) -> String {
        self.chain.declined.iter().find(|x| x.backend.as_str() == backend).map_or_else(|| "not in the routing order".to_string(), |x| format!("{:?}", x.reason))
    }
}

/// The routes of this crate on one machine. Each task is routed on its own: a user table that
/// leaves one task without a route does not change the others.
#[derive(Debug, Clone)]
pub struct Routes {
    /// The hardware decoder: `nvdec`, `vaapi`, `software`, or `none` (both mean CFA4's decoders).
    pub decode: TaskRoute,
    /// The H.264 encoder an export with hardware encoding Auto takes: `nvenc`, `software` or `none`.
    pub encode: TaskRoute,
    /// The H.265 encoder: `nvenc` where the format can be offered.
    pub encode_hevc: TaskRoute,
    /// The compositor: `wgpu` on a GPU of this machine, or `cpu-compositor`.
    pub display: TaskRoute,
}

impl Routes {
    pub fn decoder(&self) -> &str {
        self.decode.backend()
    }

    pub fn encoder(&self) -> &str {
        self.encode.backend()
    }

    pub fn hevc_encoder(&self) -> &str {
        self.encode_hevc.backend()
    }

    /// The compositor: `wgpu`, `cpu-compositor`, or `none`.
    pub fn compositor(&self) -> &str {
        self.display.backend()
    }
}

/// Routes the hardware decoder and encoders on `inventory` with `table`, every family on Automatic.
pub fn route(table: Table, inventory: Inventory, probes: Probes) -> Result<Routes, Error> {
    route_with(table, inventory, probes, Preferences::default())
}

/// [`route`] with the user's device choices (`route-preferences.json`, Settings ▸ Accelerators).
/// The encode family always routes on Automatic here: the per-export Hardware encoding setting
/// decides whether an export encodes in hardware, as before the router.
pub fn route_with(table: Table, inventory: Inventory, probes: Probes, mut prefs: Preferences) -> Result<Routes, Error> {
    // The per-stream Hardware decoding setting and the per-export Hardware encoding setting still
    // decide at run time, as before.
    prefs.set(Family::CodecEncode, Preference::Automatic);
    let mut router = Router::new(table, inventory, prefs);
    let decoder = |name: &str, select: fn(&Device) -> bool, probe: Probe| -> Result<Arc<dyn Backend>, Error> {
        Ok(Arc::new(Hardware { id: id(name)?, family: Family::CodecDecode, select, probe }))
    };
    router.register(decoder("nvdec", nvidia_proprietary, probes.nvdec)?);
    // VA-API decodes, and encodes H.264 (ADR 0004 phase 3, experimental). One backend id names
    // both, so one backend serves the two families. Whether an export encodes in hardware at all
    // stays the per-export Hardware encoding setting.
    router.register(Arc::new(Vaapi { id: id("vaapi")?, decode: probes.vaapi, encode: probes.vaapi_encode, encode_hevc: probes.vaapi_encode_hevc }));
    // NVENC is asked at export time (a session per export); whether an NVIDIA GPU on the
    // proprietary driver is here is all the route needs
    router.register(Arc::new(Hardware { id: id("nvenc")?, family: Family::CodecEncode, select: nvidia_proprietary, probe: Box::new(|| Ok("NVENC".into())) }));
    router.register(Arc::new(Software(id("software")?)));
    // The compositor: wgpu runs on any GPU render node of the machine (the adapter itself is opened,
    // and a software rasteriser refused, by `cfa4-gpu` when the first frame is rendered; the router
    // only decides), the CPU compositor is the reference renderer.
    router.register(Arc::new(Hardware { id: id("wgpu")?, family: Family::Display, select: any_gpu, probe: Box::new(|| Ok("wgpu".into())) }));
    router.register(Arc::new(Software(id("cpu-compositor")?)));

    Ok(Routes {
        decode: TaskRoute::of(&router, &Task::new(DECODE_TASK, Family::CodecDecode)?),
        encode: TaskRoute::of(&router, &Task::new(ENCODE_TASK, Family::CodecEncode)?),
        encode_hevc: TaskRoute::of(&router, &Task::new(ENCODE_HEVC_TASK, Family::CodecEncode)?),
        display: TaskRoute::of(&router, &Task::new(DISPLAY_TASK, Family::Display)?),
    })
}

/// The table this process routes with: the shipped one, with the user's file on top.
fn table() -> Result<Table, Error> {
    let Some(path) = Table::user_file_path() else {
        return Table::builtin();
    };
    let (table, warning) = Table::builtin_with_user_file(&path)?;
    if let Some(w) = warning {
        log::warn!("routing table: {w}; using the shipped table");
    }
    Ok(table)
}

/// The user's device choices, from their preferences file (the defaults, with a warning in the log,
/// when it is bad). Applies at start-up: the decoder and the compositor's adapter are bound once.
fn user_preferences() -> Preferences {
    let Some(path) = Preferences::user_file_path() else { return Preferences::default() };
    let (prefs, warning) = Preferences::load_user_file(&path);
    if let Some(w) = warning {
        log::warn!("route preferences: {w}; using the defaults");
    }
    unsupported_choices_to_automatic(prefs)
}

/// The decoder opens the first device of its vendor whatever the router records, so a device saved
/// for `codec_decode` (a hand-edited file; the command refuses it) would report a route the decoder
/// does not take: it runs as Automatic, with a warning, and that is what is published.
fn unsupported_choices_to_automatic(mut prefs: Preferences) -> Preferences {
    if matches!(prefs.get(Family::CodecDecode), Preference::Device(_)) {
        log::warn!("route preferences: a device for codec_decode is not supported yet; using Automatic");
        prefs.set(Family::CodecDecode, Preference::Automatic);
    }
    prefs
}

fn real_probes() -> Probes {
    static NVDEC: OnceLock<Result<String, String>> = OnceLock::new();
    Probes {
        nvdec: Box::new(|| {
            NVDEC
                .get_or_init(|| {
                    log::info!("startup stage: probing NVDEC CUDA device");
                    let result = crate::nvdec::cuvid::probe();
                    log::info!("startup stage: NVDEC CUDA device probe returned");
                    result
                })
                .clone()
        }),
        vaapi: Box::new(|| {
            log::info!("startup stage: probing VA-API display");
            let result = (*crate::vaapi::va::probe()).clone();
            log::info!("startup stage: VA-API display probe returned");
            result
        }),
        vaapi_encode: Box::new(|| {
            // the display probe is the same (and cached) one the decoder asks
            (*crate::vaapi::va::probe()).clone()?;
            crate::vaapi::export::probe_encode()
        }),
        vaapi_encode_hevc: Box::new(|| {
            (*crate::vaapi::va::probe()).clone()?;
            crate::vaapi::export::probe_encode_hevc()
        }),
    }
}

/// Whether the user chose one GPU for the `display` family (not Automatic, not CPU only): the
/// compositor then opens that GPU even where NVDEC decodes on another one.
pub fn display_device_chosen() -> bool {
    cfa4_route::report::snapshot().preferences.is_some_and(|p| matches!(p.get(Family::Display), Preference::Device(_)))
}

/// This process's routes, made on first use and published to `cfa4_route::report`. `None` only
/// when the shipped table itself cannot be read (a build error the router tests catch): then no
/// hardware decoder is registered (CFA4's decoders run) and NVENC decides alone, as before the
/// router.
pub fn current() -> Option<&'static Routes> {
    static ROUTES: OnceLock<Option<Routes>> = OnceLock::new();
    ROUTES
        .get_or_init(|| {
            let inventory = cfa4_route::probe::probe(Path::new("/"));
            for d in inventory.devices() {
                log::info!("compute device: {} ({})", d.name, d.id);
            }
            for n in inventory.notes() {
                log::info!("compute device probe: {n}");
            }
            cfa4_route::report::publish_inventory(inventory.clone());
            let user = user_preferences();
            // what is published is what the routes are made with: encoding stays on Automatic
            let mut applied = user.clone();
            applied.set(Family::CodecEncode, Preference::Automatic);
            cfa4_route::report::publish_preferences(applied);
            cfa4_route::report::publish_rocm(cfa4_route::rocm::probe(std::path::Path::new("/")));
            let routes = table().and_then(|t| route_with(t, inventory, real_probes(), user));
            match routes {
                Ok(r) => {
                    for t in [&r.decode, &r.encode, &r.encode_hevc, &r.display] {
                        log::info!("route {}: {} on {}", t.chain.task, t.backend(), t.device());
                        for x in &t.chain.declined {
                            log::info!("route {}: passed over {} ({:?})", t.chain.task, x.backend, x.reason);
                        }
                        cfa4_route::report::publish(t.chain.clone());
                    }
                    Some(r)
                }
                Err(e) => {
                    log::warn!("compute router: {e}");
                    None
                }
            }
        })
        .as_ref()
}

/// Whether the router lets the NVENC export encoder act (`Err` says why not). Without routes the
/// encoder decides alone, as before the router.
pub fn nvenc_allowed() -> Result<(), String> {
    match current() {
        None => Ok(()),
        Some(r) if r.encoder() == "nvenc" => Ok(()),
        Some(r) => Err(format!("the compute router chose {} for H.264 encoding (NVENC: {})", r.encoder(), r.encode.why_not("nvenc"))),
    }
}

/// Whether the router lets the VA-API export encoder act (`Err` says why not). Without routes the
/// encoder decides alone, as before the router.
pub fn vaapi_encode_allowed() -> Result<(), String> {
    match current() {
        None => Ok(()),
        Some(r) if r.encoder() == "vaapi" => Ok(()),
        Some(r) => Err(format!("the compute router chose {} for H.264 encoding (VA-API: {})", r.encoder(), r.encode.why_not("vaapi"))),
    }
}

/// Whether the router lets the VA-API HEVC export encoder act (`Err` says why not).
pub fn vaapi_hevc_allowed() -> Result<(), String> {
    match current() {
        None => Ok(()),
        Some(r) if r.hevc_encoder() == "vaapi" => Ok(()),
        Some(r) => Err(format!("the compute router chose {} for H.265 encoding (VA-API: {})", r.hevc_encoder(), r.encode_hevc.why_not("vaapi"))),
    }
}

/// Whether the router lets the GPU compositor act (`Err` says why not): the `display` task routes
/// to `wgpu` on a GPU of this machine. Without routes the compositor decides alone, as before.
pub fn gpu_compositor_allowed() -> Result<(), String> {
    match current() {
        None => Ok(()),
        Some(r) if r.compositor() == "wgpu" => match r.display.decision.as_ref().and_then(|d| cfa4_route::exclusion::shared().why(&d.backend, &d.device)) {
            Some(why) => Err(format!("the GPU failed earlier in this session: {why}")),
            None => Ok(()),
        },
        Some(r) => Err(format!("the compute router chose {} for compositing (wgpu: {})", r.compositor(), r.display.why_not("wgpu"))),
    }
}

/// What a wgpu adapter is, as far as matching it to a router device needs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AdapterId {
    /// PCI vendor id (0 where the adapter has none).
    pub vendor: u32,
    /// PCI device id.
    pub device: u32,
    /// A software rasteriser (llvmpipe, lavapipe, SwiftShader): never a hardware GPU of the inventory.
    pub software: bool,
}

/// The index of the adapter that is `device` of the inventory: the same PCI vendor and, where the
/// inventory knows it, the same PCI device id; software rasterisers never match. Of several equal
/// matches (two identical cards) the first, in the order of both lists.
pub fn match_adapter(adapters: &[AdapterId], device: &Device) -> Option<usize> {
    adapters.iter().position(|a| {
        !a.software
            && u16::try_from(a.vendor).is_ok_and(|v| Vendor::from_pci(v) == device.vendor && device.vendor != Vendor::Other)
            && device.pci_device.is_none_or(|d| u32::from(d) == a.device)
    })
}

/// The adapter of the `display` route's device (`None` unless the compositor routes to `wgpu`), for
/// `cfa4_gpu::register_adapter_selector`.
pub fn display_adapter(adapters: &[AdapterId]) -> Option<usize> {
    let r = current()?;
    if r.compositor() != "wgpu" {
        return None;
    }
    let device = r.display.decision.as_ref()?.device.as_str().to_string();
    let inventory = cfa4_route::report::snapshot().inventory?;
    let found = inventory.devices().iter().find(|d| d.id.as_str() == device)?;
    let index = match_adapter(adapters, found);
    match index {
        Some(i) => log::info!("GPU compositor follows the route onto {} (adapter {i})", found.name),
        None => log::info!("GPU compositor: no adapter matches route device {}; using the default adapter", found.name),
    }
    index
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use cfa4_route::{DeviceId, Reason, Vendor};

    use super::*;

    fn gpu(node: &str, vendor: Vendor, driver: &str) -> Device {
        Device {
            id: DeviceId::new(format!("gpu:{node}")).unwrap(),
            kind: DeviceKind::Gpu,
            vendor,
            name: node.into(),
            driver: Some(driver.into()),
            pci_device: None,
            free_memory_mb: None,
        }
    }

    fn probes(nvdec: Result<&'static str, &'static str>, vaapi: Result<&'static str, &'static str>, vaapi_calls: Arc<AtomicUsize>) -> Probes {
        Probes {
            nvdec: Box::new(move || nvdec.map(str::to_string).map_err(str::to_string)),
            vaapi: Box::new(move || {
                vaapi_calls.fetch_add(1, Ordering::Relaxed);
                vaapi.map(str::to_string).map_err(str::to_string)
            }),
            vaapi_encode: Box::new(move || vaapi.map(str::to_string).map_err(str::to_string)),
            vaapi_encode_hevc: Box::new(move || vaapi.map(str::to_string).map_err(str::to_string)),
        }
    }

    fn routes(inv: Inventory, nvdec: Result<&'static str, &'static str>, vaapi: Result<&'static str, &'static str>) -> (Routes, usize) {
        let calls = Arc::new(AtomicUsize::new(0));
        let r = route(Table::builtin().unwrap(), inv, probes(nvdec, vaapi, calls.clone())).unwrap();
        (r, calls.load(Ordering::Relaxed))
    }

    fn chain(c: &Chain) -> Vec<&str> {
        c.routes.iter().map(|r| r.backend.as_str()).collect()
    }

    #[test]
    fn a_working_nvdec_skips_the_blocking_vaapi_probe() {
        let inv = Inventory::new([gpu("renderd128", Vendor::Nvidia, "nvidia")]);
        let (r, vaapi_calls) = routes(inv, Ok("NVDEC"), Ok("VA-API"));
        assert_eq!(r.decoder(), "nvdec");
        assert_eq!(vaapi_calls, 0, "VA-API must not be probed after NVDEC succeeds");
        assert_eq!(chain(&r.decode.chain), vec!["nvdec", "software"]);
        assert_eq!(r.encoder(), "nvenc");
        assert_eq!(chain(&r.encode.chain), vec!["nvenc", "software"]);
    }

    #[test]
    fn nvdec_failing_moves_to_vaapi_then_to_the_software_decoders() {
        let hybrid = Inventory::new([gpu("renderd128", Vendor::Intel, "i915"), gpu("renderd129", Vendor::Nvidia, "nvidia")]);
        let (r, _) = routes(hybrid.clone(), Err("no libnvcuvid"), Ok("Intel iHD"));
        assert_eq!((r.decoder(), r.decode.device()), ("vaapi", "gpu:renderd128"));
        assert_eq!(r.decode.chain.declined[0].reason, Reason::Declined { why: "no libnvcuvid".into() });

        let (r, _) = routes(hybrid, Err("no libnvcuvid"), Err("no libva"));
        assert_eq!((r.decoder(), chain(&r.decode.chain)), ("software", vec!["software"]));
    }

    #[test]
    fn amd_and_intel_decode_and_encode_on_vaapi() {
        for (vendor, driver) in [(Vendor::Amd, "amdgpu"), (Vendor::Intel, "xe"), (Vendor::Nvidia, "nouveau")] {
            let (r, calls) = routes(Inventory::new([gpu("renderd128", vendor, driver)]), Ok("NVDEC"), Ok("VA-API"));
            assert_eq!(r.decoder(), "vaapi", "{driver}");
            assert_eq!(calls, 1);
            assert_eq!(r.decode.chain.declined[0].reason, Reason::NoDevice, "{driver}: NVDEC needs the proprietary driver");
            assert_eq!((r.encoder(), r.encode.device()), ("vaapi", "gpu:renderd128"), "{driver}: the vendor-neutral hardware encoder");
            assert_eq!(chain(&r.encode.chain), vec!["vaapi", "software"], "{driver}");
            assert_eq!(r.encode.chain.declined[0].reason, Reason::NoDevice, "{driver}: NVENC needs the proprietary driver");
            assert_eq!(r.hevc_encoder(), "vaapi", "{driver}: HEVC Main on VA-API too");
        }
        // the driver can decode but not encode: the CPU encodes, and the route says why
        let probes = Probes {
            nvdec: Box::new(|| Err("no libnvcuvid".into())),
            vaapi: Box::new(|| Ok("VA-API".into())),
            vaapi_encode: Box::new(|| Err("no encode entry point".into())),
            vaapi_encode_hevc: Box::new(|| Err("no HEVC encode entry point".into())),
        };
        let r = route(Table::builtin().unwrap(), Inventory::new([gpu("renderd128", Vendor::Nvidia, "nouveau")]), probes).unwrap();
        assert_eq!((r.decoder(), r.encoder()), ("vaapi", "software"));
        assert_eq!(r.encode.chain.declined[1].reason, Reason::Declined { why: "no encode entry point".into() }, "NVENC first, then VA-API");
    }

    #[test]
    fn a_machine_without_gpus_uses_the_software_codecs() {
        let (r, calls) = routes(Inventory::default(), Ok("NVDEC"), Ok("VA-API"));
        assert_eq!((r.decoder(), r.encoder(), calls), ("software", "software", 0));
    }

    #[test]
    fn the_user_table_reorders_the_decoders() {
        let user = Table::parse("[compute.default]\ncodec_decode = [\"vaapi\", \"nvdec\", \"software\"]\n").unwrap();
        let inv = Inventory::new([gpu("renderd128", Vendor::Intel, "i915"), gpu("renderd129", Vendor::Nvidia, "nvidia")]);
        let r = route(Table::builtin().unwrap().merged(user), inv, probes(Ok("NVDEC"), Ok("VA-API"), Arc::new(AtomicUsize::new(0)))).unwrap();
        assert_eq!(r.decoder(), "vaapi");
    }

    #[test]
    fn a_task_without_a_route_leaves_the_others_alone() {
        // NVIDIA machine, VA-API broken, a user table whose decode order has only VA-API and whose
        // encode order is software only
        let user = Table::parse("[compute.default]\ncodec_decode = [\"vaapi\"]\ncodec_encode = [\"software\"]\n").unwrap();
        let inv = Inventory::new([gpu("renderd128", Vendor::Nvidia, "nvidia")]);
        let r = route(Table::builtin().unwrap().merged(user), inv.clone(), probes(Ok("NVDEC"), Err("no libva"), Arc::new(AtomicUsize::new(0)))).unwrap();
        assert_eq!(r.decoder(), "none", "no route: CFA4's decoders, nothing registered");
        assert!(r.decode.chain.routes.is_empty() && !r.decode.chain.declined.is_empty());
        assert_eq!(r.encoder(), "software", "the encode order still holds");
        assert!(r.encode.why_not("nvenc").contains("not in the routing order"));

        // and an unusable encode order keeps the working decoder
        let user = Table::parse("[compute.default]\ncodec_encode = [\"gstreamer-va\"]\n").unwrap();
        let r = route(Table::builtin().unwrap().merged(user), inv, probes(Ok("NVDEC"), Ok("VA-API"), Arc::new(AtomicUsize::new(0)))).unwrap();
        assert_eq!((r.decoder(), r.encoder(), r.hevc_encoder()), ("nvdec", "none", "none"));
    }

    #[test]
    fn hevc_routes_on_its_own() {
        let user = Table::parse("[compute.task.\"video.encode.h264\"]\norder = [\"software\"]\n").unwrap();
        let inv = Inventory::new([gpu("renderd128", Vendor::Nvidia, "nvidia")]);
        let r = route(Table::builtin().unwrap().merged(user), inv, probes(Ok("NVDEC"), Ok("VA-API"), Arc::new(AtomicUsize::new(0)))).unwrap();
        assert_eq!((r.encoder(), r.hevc_encoder()), ("software", "nvenc"), "an H.264 override leaves H.265 alone");
        let (r, _) = routes(Inventory::new([gpu("renderd128", Vendor::Amd, "amdgpu")]), Ok("NVDEC"), Ok("VA-API"));
        assert_eq!(r.hevc_encoder(), "vaapi", "AMD and Intel encode H.265 on VA-API");
    }

    #[test]
    fn the_compositor_routes_to_wgpu_on_any_gpu_and_to_the_cpu_without_one() {
        for (vendor, driver) in [(Vendor::Nvidia, "nvidia"), (Vendor::Amd, "amdgpu"), (Vendor::Intel, "xe"), (Vendor::Nvidia, "nouveau")] {
            let (r, _) = routes(Inventory::new([gpu("renderd128", vendor, driver)]), Err("no nvdec"), Err("no libva"));
            assert_eq!((r.compositor(), r.display.device()), ("wgpu", "gpu:renderd128"), "{driver}");
            assert_eq!(chain(&r.display.chain), vec!["wgpu", "cpu-compositor"], "{driver}");
        }
        // a hybrid laptop: the first GPU of the inventory
        let hybrid = Inventory::new([gpu("renderd128", Vendor::Intel, "i915"), gpu("renderd129", Vendor::Nvidia, "nvidia")]);
        let (r, _) = routes(hybrid, Ok("NVDEC"), Ok("VA-API"));
        assert_eq!((r.compositor(), r.display.device()), ("wgpu", "gpu:renderd128"));
        // no render node (a virtual machine, a container): only a software rasteriser could answer,
        // and the CPU compositor is the better one (#632)
        let (r, _) = routes(Inventory::default(), Ok("NVDEC"), Ok("VA-API"));
        assert_eq!((r.compositor(), r.display.device()), ("cpu-compositor", "cpu"));
        assert_eq!(r.display.why_not("wgpu"), format!("{:?}", Reason::NoDevice));
    }

    #[test]
    fn a_saved_decoder_device_runs_as_automatic() {
        let mut prefs = Preferences::default();
        prefs.set(Family::CodecDecode, Preference::Device(DeviceId::new("gpu:renderd129").unwrap()));
        prefs.set(Family::Display, Preference::Device(DeviceId::new("gpu:renderd129").unwrap()));
        let applied = unsupported_choices_to_automatic(prefs);
        assert_eq!(*applied.get(Family::CodecDecode), Preference::Automatic);
        assert!(matches!(applied.get(Family::Display), Preference::Device(_)));
    }

    #[test]
    fn the_users_device_choice_moves_the_compositor_and_the_decoder() {
        let hybrid = || Inventory::new([gpu("renderd128", Vendor::Intel, "i915"), gpu("renderd129", Vendor::Nvidia, "nvidia")]);
        let with = |prefs: Preferences| {
            route_with(Table::builtin().unwrap(), hybrid(), probes(Ok("NVDEC"), Ok("VA-API"), Arc::new(AtomicUsize::new(0))), prefs).unwrap()
        };
        // the second GPU for the compositor, the first one still decodes (its own family)
        let mut prefs = Preferences::default();
        prefs.set(Family::Display, Preference::Device(DeviceId::new("gpu:renderd129").unwrap()));
        let r = with(prefs);
        assert_eq!((r.compositor(), r.display.device()), ("wgpu", "gpu:renderd129"));
        assert_eq!(r.decoder(), "nvdec");
        // CPU only for the compositor and for decoding
        let mut prefs = Preferences::default();
        prefs.set(Family::Display, Preference::CpuOnly);
        prefs.set(Family::CodecDecode, Preference::CpuOnly);
        let r = with(prefs);
        assert_eq!((r.compositor(), r.decoder()), ("cpu-compositor", "software"));
        assert_eq!(r.decode.chain.declined[0].reason, Reason::NotPreferred);
        // a device that is not on this machine leaves the CPU as the last resort, never a failure
        let mut prefs = Preferences::default();
        prefs.set(Family::Display, Preference::Device(DeviceId::new("gpu:renderd140").unwrap()));
        assert_eq!(with(prefs).compositor(), "cpu-compositor");
        // vendor-locked backends off: the decoder is VA-API, whatever else is chosen
        let prefs = Preferences { allow_vendor_locked: false, ..Preferences::default() };
        assert_eq!(with(prefs).decoder(), "vaapi");
        // the encode family is not the user's here: a saved choice does not stop hardware encoding
        let mut prefs = Preferences::default();
        prefs.set(Family::CodecEncode, Preference::CpuOnly);
        assert_eq!(with(prefs).encoder(), "nvenc");
    }

    #[test]
    fn a_user_table_can_send_the_compositor_to_the_cpu() {
        let user = Table::parse("[compute.default]\ndisplay = [\"cpu-compositor\"]\n").unwrap();
        let inv = Inventory::new([gpu("renderd128", Vendor::Nvidia, "nvidia")]);
        let r = route(Table::builtin().unwrap().merged(user), inv, probes(Ok("NVDEC"), Ok("VA-API"), Arc::new(AtomicUsize::new(0)))).unwrap();
        assert_eq!(r.compositor(), "cpu-compositor");
        assert_eq!(r.decoder(), "nvdec", "the other families are not touched");
    }

    fn adapter(vendor: u32, device: u32, software: bool) -> AdapterId {
        AdapterId { vendor, device, software }
    }

    fn with_pci(mut d: Device, pci: u16) -> Device {
        d.pci_device = Some(pci);
        d
    }

    #[test]
    fn adapters_match_the_route_device_by_pci_ids_and_never_by_software_rasterisers() {
        let nvidia = with_pci(gpu("renderd129", Vendor::Nvidia, "nvidia"), 0x24b0);
        let adapters = [adapter(0x10005, 0, true), adapter(0x8086, 0x7d55, false), adapter(0x10de, 0x2504, false), adapter(0x10de, 0x24b0, false)];
        assert_eq!(match_adapter(&adapters, &nvidia), Some(3), "the A1000 and the A4000 are told apart by the device id");
        assert_eq!(match_adapter(&adapters, &with_pci(gpu("renderd128", Vendor::Intel, "i915"), 0x7d55)), Some(1));
        // the inventory has no device id: the first adapter of the vendor
        assert_eq!(match_adapter(&adapters, &gpu("renderd129", Vendor::Nvidia, "nvidia")), Some(2));
        // no such GPU among the adapters, or nothing but software rasterisers
        assert_eq!(match_adapter(&adapters, &gpu("renderd130", Vendor::Amd, "amdgpu")), None);
        assert_eq!(match_adapter(&[adapter(0x10005, 0, true)], &gpu("renderd128", Vendor::Amd, "amdgpu")), None);
        // a software adapter that reports a real vendor id is still refused
        assert_eq!(match_adapter(&[adapter(0x10de, 0x1, true)], &gpu("renderd128", Vendor::Nvidia, "nvidia")), None);
        // an unknown vendor never matches (Other == Other would pick any odd adapter)
        assert_eq!(match_adapter(&[adapter(0x1af4, 0, false)], &gpu("renderd128", Vendor::Other, "virtio_gpu")), None);
        // hostile ids: a vendor id that is no PCI id does not match
        assert_eq!(match_adapter(&[adapter(u32::MAX, 0, false)], &nvidia), None);
        assert_eq!(match_adapter(&[], &nvidia), None);
    }

    #[test]
    fn the_real_machine_routes_without_panicking() {
        // whatever this machine has, there is a decision and the software path closes both chains
        if let Some(r) = current() {
            assert_eq!(r.decode.chain.routes.last().map(|x| x.backend.as_str()), Some("software"));
            assert!(["nvenc", "software"].contains(&r.hevc_encoder()));
            assert!(["wgpu", "cpu-compositor"].contains(&r.compositor()));
            assert_eq!(r.display.chain.routes.last().map(|x| x.backend.as_str()), Some("cpu-compositor"));
            assert_eq!(r.encode.chain.routes.last().map(|x| x.backend.as_str()), Some("software"));
        }
        let _ = nvenc_allowed();
    }
}
