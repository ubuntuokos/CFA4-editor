//! The `ktx2` backend of the compute router (`cfa4-route`, ADR 0004; plan CFA4-TECH-INTEL-TSNC-001, P3b-4b).
//!
//! It runs on the CPU (the confined `ktx` worker is a separate process) and takes exactly two tasks,
//! [`ENCODE_TASK_ID`] and [`DECODE_TASK_ID`]. Every other compute task is passed over with the reason. Whether the
//! worker is usable on this machine is the caller's answer ([`route_backend`]'s `ready`), found at start-up, so
//! `accepts` stays cheap.

use std::sync::Arc;

use cfa4_route::{Backend, BackendId, Device, DeviceKind, Family, Inventory, Task};

/// The router id, as `routing.toml` names it.
pub const ROUTE_ID: &str = "ktx2";
/// Encoding a material set into KTX2 payloads.
pub const ENCODE_TASK_ID: &str = "texture.encode.ktx2";
/// Decoding KTX2 payloads (the quality check, the load-time fallback).
pub const DECODE_TASK_ID: &str = "texture.decode.ktx2";

/// `Ok` when the worker can run, `Err` with the reason in English otherwise.
pub type Ready = Arc<dyn Fn() -> Result<(), String> + Send + Sync>;

struct KtxRoute {
    id: BackendId,
    ready: Ready,
}

impl Backend for KtxRoute {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        inventory.devices().iter().filter(|d| d.kind == DeviceKind::Cpu).collect()
    }

    fn accepts(&self, task: &Task, _device: &Device) -> Result<(), String> {
        if !matches!(task.id.as_str(), ENCODE_TASK_ID | DECODE_TASK_ID) {
            return Err("the ktx2 route only handles the texture.encode.ktx2 and texture.decode.ktx2 tasks".into());
        }
        (self.ready)()
    }

    fn serves(&self, family: Family) -> bool {
        family == Family::Compute
    }
}

/// The backend to register with the router (`Router::register`). `None` only if the shipped id were invalid, which a
/// test rules out.
#[must_use]
pub fn route_backend(ready: Ready) -> Option<Arc<dyn Backend>> {
    let id = BackendId::new(ROUTE_ID).ok()?;
    Some(Arc::new(KtxRoute { id, ready }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_route::{Device, DeviceId, Preferences, Router, Table, Vendor};

    fn router(ready: Result<(), String>) -> Router {
        let cpu = Device {
            id: DeviceId::new("cpu:0").unwrap(),
            kind: DeviceKind::Cpu,
            vendor: Vendor::Other,
            name: "cpu".into(),
            driver: None,
            pci_device: None,
            free_memory_mb: None,
        };
        let mut r = Router::new(Table::builtin().unwrap(), Inventory::new([cpu]), Preferences::default());
        r.register(route_backend(Arc::new(move || ready.clone())).unwrap());
        r
    }

    fn task(id: &str) -> Task {
        Task::new(id, Family::Compute).unwrap()
    }

    #[test]
    fn the_shipped_id_is_valid_and_the_tables_name_it() {
        assert!(BackendId::new(ROUTE_ID).is_ok());
        let table = Table::builtin().unwrap();
        for id in [ENCODE_TASK_ID, DECODE_TASK_ID] {
            let order = table.order(&cfa4_route::TaskId::new(id).unwrap(), Family::Compute);
            assert_eq!(order.iter().map(BackendId::as_str).collect::<Vec<_>>(), [ROUTE_ID], "{id}");
        }
    }

    #[test]
    fn a_ready_worker_takes_both_texture_tasks_on_the_cpu() {
        let r = router(Ok(()));
        for id in [ENCODE_TASK_ID, DECODE_TASK_ID] {
            let d = r.choose(&task(id)).unwrap();
            assert_eq!(d.backend.as_str(), ROUTE_ID, "{id}");
            assert!(d.device.as_str().starts_with("cpu"), "{id}: {}", d.device.as_str());
        }
    }

    #[test]
    fn a_missing_worker_is_passed_over_with_its_reason_and_the_task_gets_no_route() {
        let r = router(Err("no ktx worker was found".into()));
        let err = r.choose(&task(ENCODE_TASK_ID)).unwrap_err();
        assert!(matches!(err, cfa4_route::Error::NoRoute { .. }), "{err:?}");
        assert!(format!("{err:?}").contains("no ktx worker was found"), "{err:?}");
    }

    #[test]
    fn other_compute_tasks_are_not_taken_by_it() {
        let r = router(Ok(()));
        assert!(r.choose(&task("compute.denoise")).is_err() || r.choose(&task("compute.denoise")).is_ok_and(|d| d.backend.as_str() != ROUTE_ID));
    }
}
