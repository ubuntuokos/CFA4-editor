//! Routes excluded for the rest of the session after their device failed
//! (CFA4-GPUOPEN-TECHNOLOGY-ADAPTATION-001 U3).
//!
//! An entry is one backend on one device, why, and when. [`crate::Router`] passes an excluded
//! route over ([`crate::Reason::Excluded`]); a CPU device is never excluded, so every family keeps
//! its last resort. Running out of memory is not a failure in this sense (the memory ladder
//! handles it). The entries are cleared by the user ("Try Again") or by restarting CFA4.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use serde::Serialize;

use crate::{BackendId, DeviceId, Vendor};

/// Most entries kept; past it a new route is not added.
pub const MAX_ENTRIES: usize = 64;

/// One excluded route, as reported.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Excluded {
    pub backend: BackendId,
    pub device: DeviceId,
    pub why: String,
    /// Seconds since the failure.
    pub seconds_ago: u64,
}

/// A set of excluded routes. The process uses [`shared`]; tests make their own.
#[derive(Debug, Default)]
pub struct Exclusions {
    entries: Mutex<BTreeMap<(BackendId, DeviceId), (String, Instant)>>,
}

/// The process-wide set.
pub fn shared() -> Arc<Exclusions> {
    static SHARED: OnceLock<Arc<Exclusions>> = OnceLock::new();
    SHARED.get_or_init(Arc::default).clone()
}

impl Exclusions {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<(BackendId, DeviceId), (String, Instant)>> {
        self.entries.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Excludes a backend on a device. The first reason is kept.
    pub fn exclude(&self, backend: BackendId, device: DeviceId, why: &str) {
        let mut entries = self.lock();
        let key = (backend, device);
        if entries.len() < MAX_ENTRIES && !entries.contains_key(&key) {
            let why = crate::router::clip(why.to_owned());
            log::warn!("route {} on {} excluded for this session: {why}", key.0, key.1);
            entries.insert(key, (why, Instant::now()));
        }
    }

    /// Why the route is excluded, `None` when it is not.
    pub fn why(&self, backend: &BackendId, device: &DeviceId) -> Option<String> {
        self.lock().get(&(backend.clone(), device.clone())).map(|(why, _)| why.clone())
    }

    /// Lets every route be tried again; returns how many were excluded.
    pub fn clear(&self) -> usize {
        std::mem::take(&mut *self.lock()).len()
    }

    pub fn list(&self) -> Vec<Excluded> {
        self.lock()
            .iter()
            .map(|((backend, device), (why, at))| Excluded {
                backend: backend.clone(),
                device: device.clone(),
                why: why.clone(),
                seconds_ago: at.elapsed().as_secs(),
            })
            .collect()
    }
}

/// A lost GPU as a graphics API names it: PCI vendor and device ids, and the bus address where
/// the driver publishes one.
#[derive(Debug, Clone, Copy)]
pub struct LostGpu<'a> {
    pub vendor: u32,
    pub device: u32,
    pub bus: &'a str,
}

/// Excludes `backends` on the devices of the published inventory that are `gpu`, in the shared
/// set: the device with its bus address, else every device of the same PCI vendor and device id
/// (the inventory cannot tell two equal cards apart). Nothing happens when none matches.
pub fn exclude_lost_gpu(backends: &[&str], gpu: LostGpu<'_>, why: &str) {
    let Some(inventory) = crate::report::snapshot().inventory else {
        log::warn!("a GPU was lost before the devices were listed: {why}");
        return;
    };
    for id in matching(inventory.devices(), gpu) {
        for backend in backends.iter().filter_map(|b| BackendId::new(*b).ok()) {
            shared().exclude(backend, id.clone(), why);
        }
    }
}

fn matching(devices: &[crate::Device], gpu: LostGpu<'_>) -> Vec<DeviceId> {
    let Ok(vendor) = u16::try_from(gpu.vendor) else { return Vec::new() };
    let vendor = Vendor::from_pci(vendor);
    if vendor == Vendor::Other {
        return Vec::new();
    }
    let bus = gpu.bus.to_ascii_lowercase();
    let same: Vec<_> = devices.iter().filter(|d| d.vendor == vendor && d.pci_device.is_none_or(|p| u32::from(p) == gpu.device)).collect();
    let on_bus: Vec<DeviceId> = same.iter().filter(|d| !bus.is_empty() && d.id.as_str().ends_with(&bus)).map(|d| d.id.clone()).collect();
    if on_bus.is_empty() { same.iter().map(|d| d.id.clone()).collect() } else { on_bus }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Device, DeviceKind};

    fn gpu(id: &str, pci: u16) -> Device {
        Device {
            id: DeviceId::new(id).unwrap(),
            kind: DeviceKind::Gpu,
            vendor: Vendor::Nvidia,
            name: id.into(),
            driver: None,
            pci_device: Some(pci),
            free_memory_mb: None,
        }
    }

    #[test]
    fn the_set_is_bounded_keeps_the_first_reason_and_clears() {
        let x = Exclusions::default();
        let (b, d) = (BackendId::new("wgpu").unwrap(), DeviceId::new("gpu:a").unwrap());
        x.exclude(b.clone(), d.clone(), "first");
        x.exclude(b.clone(), d.clone(), "second");
        assert_eq!(x.why(&b, &d).as_deref(), Some("first"));
        for i in 0..MAX_ENTRIES * 2 {
            x.exclude(b.clone(), DeviceId::new(format!("gpu:{i}")).unwrap(), "lost");
        }
        assert_eq!(x.list().len(), MAX_ENTRIES);
        assert_eq!(x.clear(), MAX_ENTRIES);
        assert!(x.why(&b, &d).is_none());
    }

    #[test]
    fn a_lost_gpu_is_found_by_bus_address_or_pci_ids() {
        let devices = [gpu("gpu:nvidia:0000:01:00.0", 0x24b0), gpu("gpu:nvidia:0000:02:00.0", 0x24b0), gpu("gpu:other", 0x1111)];
        let lost = |bus| matching(&devices, LostGpu { vendor: 0x10de, device: 0x24b0, bus });
        assert_eq!(lost("0000:02:00.0"), vec![devices[1].id.clone()]);
        assert_eq!(lost("").len(), 2, "without an address both equal cards");
        assert!(matching(&devices, LostGpu { vendor: 0x1234, device: 0x24b0, bus: "" }).is_empty());
    }
}
