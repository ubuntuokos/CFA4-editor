//! NVIDIA Management Library (NVML) reader (CFA4-ADAPTIVE-CAPABILITY-001 §8, G1).
//!
//! NVIDIA's driver publishes no VRAM counters in sysfs, so without this an NVIDIA card's memory is
//! "unknown" and it gets no AI budget. `libnvidia-ml.so.1` is part of the user's NVIDIA driver: it
//! is loaded at run time (nothing is linked or shipped), only read from, and needs no root. Without
//! the library, or when a call fails, the values stay unknown; nothing else changes.

use std::path::Path;

use cfa4_tasks::Snapshot;
use cfa4_tasks::gpumem::{PciAddress, PciMemoryReading, node_pci_address_root, reports_by_pci_root};
use cfa4_tasks::resources::{GpuTelemetry, TelemetrySource};

/// At most this many devices are asked for (a hostile or broken count stays bounded).
const MAX_DEVICES: u32 = 64;

/// What NVML says about one NVIDIA GPU. `None` means unknown, never zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NvmlDevice {
    pub pci: PciAddress,
    pub vram_total_bytes: Option<u64>,
    pub vram_used_bytes: Option<u64>,
    /// CUDA compute capability (major, minor), for example (8, 6).
    pub compute_capability: Option<(u32, u32)>,
    pub temperature_celsius: Option<i32>,
    pub power_milliwatts: Option<u64>,
    /// Share of the last sampling period with a kernel running.
    pub gpu_busy_percent: Option<u8>,
    /// Share of the last sampling period the memory controller was reading or writing.
    pub memory_controller_busy_percent: Option<u8>,
}

/// Every NVIDIA GPU as the driver reports it now; empty when there is no usable NVML.
pub fn devices() -> Vec<NvmlDevice> {
    #[cfg(all(target_os = "linux", target_arch = "x86_64"))]
    {
        match std::panic::catch_unwind(ffi::devices) {
            Ok(Ok(found)) => found,
            Ok(Err(why)) => {
                log::debug!("NVML: {why}");
                Vec::new()
            }
            Err(_) => Vec::new(),
        }
    }
    #[cfg(not(all(target_os = "linux", target_arch = "x86_64")))]
    {
        Vec::new()
    }
}

/// Fill the VRAM numbers of `snap` that sysfs left unknown from `devices`, matched by PCI address
/// under `root`.
pub fn apply(snap: &mut Snapshot, root: &Path, devices: &[NvmlDevice]) {
    let nodes: Vec<String> = snap.nominal.gpus.iter().map(|g| g.node.clone()).collect();
    let readings: Vec<PciMemoryReading> =
        devices.iter().map(|d| PciMemoryReading { pci: d.pci, vram_total_bytes: d.vram_total_bytes, vram_used_bytes: d.vram_used_bytes }).collect();
    for report in reports_by_pci_root(root, &nodes, &readings) {
        snap.apply_gpu_report(&report);
    }
    for node in &nodes {
        let Some(pci) = node_pci_address_root(root, node) else { continue };
        let Some(d) = devices.iter().find(|d| d.pci == pci) else { continue };
        snap.current.telemetry.retain(|t| &t.node != node);
        snap.current.telemetry.push(GpuTelemetry {
            node: node.clone(),
            source: TelemetrySource::Nvml,
            temperature_celsius: d.temperature_celsius,
            power_milliwatts: d.power_milliwatts,
            gpu_busy_percent: d.gpu_busy_percent,
            memory_controller_busy_percent: d.memory_controller_busy_percent,
        });
    }
}

/// [`cfa4_tasks::sample`] with NVIDIA's VRAM filled in: the sampler the application installs.
pub fn sample() -> Snapshot {
    let mut snap = cfa4_tasks::sample();
    // the library is opened only on a machine that has an NVIDIA GPU
    if snap.nominal.gpus.iter().any(|g| g.vendor == cfa4_route::Vendor::Nvidia) {
        apply(&mut snap, Path::new("/"), &devices());
    }
    snap
}

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
#[allow(unsafe_code)]
mod ffi {
    use std::ffi::{c_char, c_int, c_uint, c_void};
    use std::sync::Mutex;

    use cfa4_tasks::gpumem::PciAddress;

    use super::{MAX_DEVICES, NvmlDevice};

    type Device = *mut c_void;

    /// `nvmlPciInfo_t` (`nvml.h`, version 3 of the getter).
    #[repr(C)]
    struct PciInfo {
        bus_id_legacy: [c_char; 16],
        domain: c_uint,
        bus: c_uint,
        device: c_uint,
        pci_device_id: c_uint,
        pci_sub_system_id: c_uint,
        bus_id: [c_char; 32],
    }

    /// `nvmlMemory_t`.
    #[repr(C)]
    struct Memory {
        total: u64,
        free: u64,
        used: u64,
    }

    /// `nvmlTemperature_v1_t`.
    #[repr(C)]
    struct Temperature {
        version: c_uint,
        sensor: c_uint,
        celsius: c_int,
    }

    /// `nvmlTemperature_v1`: the size of the struct with the version number in the top byte.
    const TEMPERATURE_V1: u32 = 0x0100_000C;
    /// `NVML_TEMPERATURE_GPU`.
    const SENSOR_GPU: c_uint = 0;

    /// `nvmlUtilization_t`.
    #[repr(C)]
    struct Utilization {
        gpu: c_uint,
        memory: c_uint,
    }

    struct Nvml {
        count: unsafe extern "C" fn(*mut c_uint) -> c_int,
        handle: unsafe extern "C" fn(c_uint, *mut Device) -> c_int,
        pci: unsafe extern "C" fn(Device, *mut PciInfo) -> c_int,
        memory: unsafe extern "C" fn(Device, *mut Memory) -> c_int,
        compute: Option<unsafe extern "C" fn(Device, *mut c_int, *mut c_int) -> c_int>,
        // sensors: optional, an older driver simply reports them as unknown
        temperature: Option<unsafe extern "C" fn(Device, *mut Temperature) -> c_int>,
        power: Option<unsafe extern "C" fn(Device, *mut c_uint) -> c_int>,
        utilization: Option<unsafe extern "C" fn(Device, *mut Utilization) -> c_int>,
        /// Keeps the functions above mapped.
        _library: libloading::Library,
    }

    impl Nvml {
        fn load() -> Result<Self, String> {
            // SAFETY: the signatures are NVIDIA's public NVML API (`nvml.h`); the pointers are
            // copied out of `library`, which is stored beside them and never unloaded.
            unsafe {
                let library = libloading::Library::new("libnvidia-ml.so.1").map_err(|e| format!("no NVML library: {e}"))?;
                let init = *library.get::<unsafe extern "C" fn() -> c_int>(b"nvmlInit_v2\0").map_err(|e| e.to_string())?;
                let count = *library.get(b"nvmlDeviceGetCount_v2\0").map_err(|e| e.to_string())?;
                let handle = *library.get(b"nvmlDeviceGetHandleByIndex_v2\0").map_err(|e| e.to_string())?;
                let pci = *library.get(b"nvmlDeviceGetPciInfo_v3\0").map_err(|e| e.to_string())?;
                let memory = *library.get(b"nvmlDeviceGetMemoryInfo\0").map_err(|e| e.to_string())?;
                let compute = library.get(b"nvmlDeviceGetCudaComputeCapability\0").ok().map(|f| *f);
                let temperature = library.get(b"nvmlDeviceGetTemperatureV\0").ok().map(|f| *f);
                let power = library.get(b"nvmlDeviceGetPowerUsage\0").ok().map(|f| *f);
                let utilization = library.get(b"nvmlDeviceGetUtilizationRates\0").ok().map(|f| *f);
                let status = init();
                if status != 0 {
                    return Err(format!("nvmlInit_v2 failed ({status})"));
                }
                Ok(Nvml { count, handle, pci, memory, compute, temperature, power, utilization, _library: library })
            }
        }

        fn read(&self) -> Result<Vec<NvmlDevice>, String> {
            let mut count = 0;
            // SAFETY: the out-pointer is live; NVML is initialized (load).
            let status = unsafe { (self.count)(&mut count) };
            if status != 0 {
                return Err(format!("nvmlDeviceGetCount_v2 failed ({status})"));
            }
            let mut out = Vec::new();
            for index in 0..count.min(MAX_DEVICES) {
                let mut device: Device = std::ptr::null_mut();
                // SAFETY: the out-pointer is live.
                if unsafe { (self.handle)(index, &mut device) } != 0 || device.is_null() {
                    continue;
                }
                let mut info = PciInfo { bus_id_legacy: [0; 16], domain: 0, bus: 0, device: 0, pci_device_id: 0, pci_sub_system_id: 0, bus_id: [0; 32] };
                // SAFETY: `device` came from NVML and `info` has the layout of `nvmlPciInfo_t`.
                if unsafe { (self.pci)(device, &mut info) } != 0 {
                    continue;
                }
                let (Ok(bus), Ok(slot)) = (u8::try_from(info.bus), u8::try_from(info.device)) else { continue };
                // a discrete GPU is function 0; NVML reports no function number
                let pci = PciAddress { domain: info.domain, bus, device: slot, function: 0 };
                let mut memory = Memory { total: 0, free: 0, used: 0 };
                // SAFETY: `memory` has the layout of `nvmlMemory_t`.
                let known = unsafe { (self.memory)(device, &mut memory) } == 0 && memory.total > 0;
                let compute_capability = self.compute.and_then(|f| {
                    let (mut major, mut minor) = (0, 0);
                    // SAFETY: both out-pointers are live.
                    let status = unsafe { f(device, &mut major, &mut minor) };
                    (status == 0).then_some(())?;
                    Some((u32::try_from(major).ok()?, u32::try_from(minor).ok()?))
                });
                let temperature_celsius = self.temperature.and_then(|f| {
                    let mut reading = Temperature { version: TEMPERATURE_V1, sensor: SENSOR_GPU, celsius: 0 };
                    // SAFETY: `reading` has the layout of `nvmlTemperature_v1_t` and says so.
                    (unsafe { f(device, &mut reading) } == 0).then_some(reading.celsius)
                });
                let power_milliwatts = self.power.and_then(|f| {
                    let mut milliwatts = 0;
                    // SAFETY: the out-pointer is live.
                    (unsafe { f(device, &mut milliwatts) } == 0).then_some(u64::from(milliwatts))
                });
                let busy = self.utilization.and_then(|f| {
                    let mut rates = Utilization { gpu: 0, memory: 0 };
                    // SAFETY: `rates` has the layout of `nvmlUtilization_t`.
                    (unsafe { f(device, &mut rates) } == 0).then_some((rates.gpu, rates.memory))
                });
                let percent = |v: u32| u8::try_from(v).ok().filter(|v| *v <= 100);
                out.push(NvmlDevice {
                    temperature_celsius,
                    power_milliwatts,
                    gpu_busy_percent: busy.and_then(|(gpu, _)| percent(gpu)),
                    memory_controller_busy_percent: busy.and_then(|(_, memory)| percent(memory)),
                    pci,
                    vram_total_bytes: known.then_some(memory.total),
                    vram_used_bytes: known.then_some(memory.used),
                    compute_capability,
                });
            }
            Ok(out)
        }
    }

    /// The library stays loaded once it works; after a failed read (a driver reload) it is opened
    /// again next time.
    static NVML: Mutex<Option<Nvml>> = Mutex::new(None);

    pub(super) fn devices() -> Result<Vec<NvmlDevice>, String> {
        let mut slot = NVML.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if slot.is_none() {
            *slot = Some(Nvml::load()?);
        }
        let Some(nvml) = slot.as_ref() else { return Ok(Vec::new()) };
        let read = nvml.read();
        if read.is_err() {
            *slot = None;
        }
        read
    }
}

#[cfg(test)]
mod tests {
    use cfa4_route::Vendor;
    use cfa4_tasks::resources::{Current, GpuCurrent, GpuNominal, Nominal};

    use super::*;

    const GIB: u64 = 1 << 30;

    fn snapshot() -> Snapshot {
        Snapshot {
            nominal: Nominal {
                gpus: vec![GpuNominal {
                    node: "renderD128".into(),
                    vendor: Vendor::Nvidia,
                    driver: "nvidia".into(),
                    vram_total_bytes: None,
                    drives_display: None,
                    pci: None,
                    pci_id: None,
                }],
                ..Nominal::default()
            },
            current: Current { gpus: vec![GpuCurrent { node: "renderD128".into(), vram_used_bytes: None, busy_percent: None }], ..Current::default() },
            notes: vec![],
        }
    }

    fn reading(bus: u8) -> NvmlDevice {
        let pci = PciAddress { domain: 0, bus, device: 0, function: 0 };
        NvmlDevice {
            pci,
            vram_total_bytes: Some(16 * GIB),
            vram_used_bytes: Some(GIB),
            compute_capability: Some((8, 6)),
            temperature_celsius: Some(40),
            power_milliwatts: None,
            gpu_busy_percent: Some(3),
            memory_controller_busy_percent: None,
        }
    }

    #[test]
    fn a_reading_fills_the_card_at_its_pci_address_only() {
        let root = std::env::temp_dir().join(format!("cfa4-nvml-{}", std::process::id()));
        let device = root.join("sys/devices/0000:07:00.0");
        let node = root.join("sys/class/drm/renderD128");
        std::fs::create_dir_all(&device).unwrap();
        std::fs::create_dir_all(&node).unwrap();
        let _ = std::fs::remove_file(node.join("device"));
        std::os::unix::fs::symlink(&device, node.join("device")).unwrap();

        let mut other = snapshot();
        apply(&mut other, &root, &[reading(8)]);
        assert_eq!(other, snapshot(), "another card's reading changes nothing");
        let mut none = snapshot();
        apply(&mut none, &root, &[]);
        assert_eq!(none, snapshot(), "without NVML the VRAM stays unknown");
        let mut filled = snapshot();
        apply(&mut filled, &root, &[reading(7)]);
        assert_eq!(filled.vram_free_bytes("renderD128"), Some(15 * GIB));
        let t = filled.current.telemetry.first().unwrap();
        assert_eq!((t.source, t.temperature_celsius, t.power_milliwatts), (TelemetrySource::Nvml, Some(40), None));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_machine_without_the_library_answers_nothing_and_does_not_fail() {
        // on a machine with an NVIDIA driver this lists its GPUs; without one it is empty
        assert!(devices().len() <= MAX_DEVICES as usize);
    }
}
