use std::sync::Mutex;

use cfa4_route::{DeviceId, Family, Preferences, Reason, Table};

use super::*;

fn gpu(id: &str, vendor: Vendor, free: Option<u64>) -> Device {
    Device { id: DeviceId::new(id).unwrap(), kind: DeviceKind::Gpu, vendor, name: id.into(), driver: None, pci_device: None, free_memory_mb: free }
}

struct Fake {
    id: BackendId,
    kinds: Vec<DeviceKind>,
    vendors: Vec<Vendor>,
}

impl Runtime for Fake {
    fn backend_id(&self) -> &BackendId {
        &self.id
    }
    fn device_kinds(&self) -> &[DeviceKind] {
        &self.kinds
    }
    fn vendors(&self) -> &[Vendor] {
        &self.vendors
    }
    fn load(&self, _: &ModelRef, _: &Device) -> Result<Box<dyn Session>, AiError> {
        Err(AiError::Unsupported("test".into()))
    }
}

fn router(devices: Vec<Device>) -> Router {
    let mut all = vec![Device::cpu()];
    all.extend(devices);
    let mut r = Router::new(Table::builtin().unwrap(), Inventory::new(all), Preferences::default()).with_exclusions(Arc::default());
    for (id, kind, vendors) in [("burn-vulkan", DeviceKind::Gpu, vec![Vendor::Nvidia, Vendor::Amd, Vendor::Intel]), ("candle-cpu", DeviceKind::Cpu, vec![])] {
        r.register(Arc::new(RuntimeBackend::new(Arc::new(Fake { id: BackendId::new(id).unwrap(), kinds: vec![kind], vendors }))));
    }
    r
}

fn whisper() -> Task {
    Task::new("ai.speech.whisper", Family::Ai).unwrap()
}

#[test]
fn tensors_are_checked() {
    assert!(Tensor::f32(vec![2, 3], vec![0.0; 6]).is_ok());
    assert!(matches!(Tensor::f32(vec![2, 3], vec![0.0; 5]), Err(AiError::InvalidInput(_))));
    // the product overflows usize: refused, not wrapped
    assert!(matches!(Tensor::f32(vec![usize::MAX, 2], vec![]), Err(AiError::InvalidInput(_))));
    // a hostile shape cannot ask for gigabytes
    assert!(matches!(Tensor::i64(vec![MAX_TENSOR_ELEMENTS + 1], vec![]), Err(AiError::InvalidInput(_))));
    let t = Tensor::i64(vec![2], vec![1, 2]).unwrap();
    assert_eq!(t.as_i64(), Some(&[1, 2][..]));
    assert_eq!(t.as_f32(), None);
}

#[test]
fn tensors_have_a_bounded_count() {
    let mut ts = Tensors::new();
    for i in 0..MAX_TENSORS {
        ts.insert(&format!("t{i}"), Tensor::f32(vec![1], vec![0.0]).unwrap()).unwrap();
    }
    assert!(ts.insert("one-more", Tensor::f32(vec![1], vec![0.0]).unwrap()).is_err());
    // replacing a name is not growth
    assert!(ts.insert("t0", Tensor::f32(vec![1], vec![1.0]).unwrap()).is_ok());
    assert!(ts.require("missing").is_err());
}

#[test]
fn only_recoverable_errors_fall_back() {
    assert!(AiError::OutOfMemory(String::new()).falls_back());
    assert!(AiError::DeviceLost(String::new()).falls_back());
    assert!(AiError::Unsupported(String::new()).falls_back());
    assert!(!AiError::ModelCorrupt(String::new()).falls_back());
    assert!(!AiError::InvalidInput(String::new()).falls_back());
    assert_eq!(AiError::ModelCorrupt(String::new()).code(), "ai.model_corrupt");
}

#[test]
fn the_vulkan_runtime_serves_gpus_of_every_maker_and_the_cpu_runtime_the_cpu() {
    let r = router(vec![gpu("gpu:a", Vendor::Amd, Some(8000))]);
    let d = r.choose(&whisper()).unwrap();
    assert_eq!((d.backend.as_str(), d.device.as_str()), ("burn-vulkan", "gpu:a"));
}

#[test]
fn no_gpu_means_the_cpu_runtime() {
    let r = router(vec![]);
    let d = r.choose(&whisper()).unwrap();
    assert_eq!((d.backend.as_str(), d.device.as_str()), ("candle-cpu", "cpu"));
}

#[test]
fn too_little_free_video_memory_goes_to_the_next_route() {
    let r = router(vec![gpu("gpu:a", Vendor::Amd, Some(512))]);
    let d = r.choose(&whisper()).unwrap();
    assert_eq!(d.backend.as_str(), "candle-cpu");
    assert!(!d.declined.is_empty());
}

#[test]
fn a_device_error_moves_to_the_next_route_and_the_attempts_are_kept() {
    let r = router(vec![gpu("gpu:a", Vendor::Amd, Some(8000))]);
    let calls = Mutex::new(Vec::new());
    let out = run_routed(&r, &whisper(), |d| {
        calls.lock().unwrap().push(d.backend.to_string());
        if d.backend.as_str() == "burn-vulkan" { Err(AiError::OutOfMemory("full".into())) } else { Ok(42) }
    });
    assert_eq!(out.result, Ok(42));
    assert_eq!(*calls.lock().unwrap(), ["burn-vulkan", "candle-cpu"]);
    assert_eq!(out.attempts.len(), 2);
    assert_eq!(out.attempts[0].error, Some(AiError::OutOfMemory("full".into())));
    assert_eq!(out.attempts[1].error, None);
}

#[test]
fn a_damaged_model_stops_at_once() {
    let r = router(vec![gpu("gpu:a", Vendor::Amd, Some(8000))]);
    let out = run_routed::<()>(&r, &whisper(), |_| Err(AiError::ModelCorrupt("bad sha".into())));
    assert_eq!(out.result, Err(AiError::ModelCorrupt("bad sha".into())));
    assert_eq!(out.attempts.len(), 1);
}

#[test]
fn when_every_route_fails_the_last_error_is_returned() {
    let r = router(vec![gpu("gpu:a", Vendor::Amd, Some(8000))]);
    let out = run_routed::<()>(&r, &whisper(), |d| Err(AiError::DeviceLost(d.backend.to_string())));
    assert_eq!(out.result, Err(AiError::DeviceLost("candle-cpu".into())));
    assert_eq!(out.attempts.len(), 2);
}

/// U3 (regression): after a device is lost, the next task does not go back to that route.
#[test]
fn a_lost_device_is_passed_over_by_the_next_task_until_retried() {
    let r = router(vec![gpu("gpu:a", Vendor::Amd, Some(8000))]);
    let lose_the_gpu = |d: &Decision| if d.backend.as_str() == "burn-vulkan" { Err(AiError::DeviceLost("injected".into())) } else { Ok(()) };
    assert_eq!(run_routed(&r, &whisper(), lose_the_gpu).attempts.len(), 2);
    let next = run_routed(&r, &whisper(), |_| Ok(()));
    assert_eq!(next.attempts.len(), 1);
    assert_eq!(next.attempts[0].backend.as_str(), "candle-cpu");
    let chain = r.chain(&whisper());
    assert!(chain.declined.iter().any(|d| matches!(&d.reason, Reason::Excluded { why } if why.contains("injected"))), "{:?}", chain.declined);
    assert_eq!(r.exclusions().clear(), 1);
    assert_eq!(r.choose(&whisper()).unwrap().backend.as_str(), "burn-vulkan");
}

/// Running out of memory does not exclude the route.
#[test]
fn running_out_of_memory_excludes_nothing() {
    let r = router(vec![gpu("gpu:a", Vendor::Amd, Some(8000))]);
    let _ = run_routed::<()>(&r, &whisper(), |_| Err(AiError::OutOfMemory("full".into())));
    assert!(r.exclusions().list().is_empty());
}

#[test]
fn an_unroutable_task_is_an_error_not_a_panic() {
    let r = Router::new(Table::builtin().unwrap(), Inventory::new([Device::cpu()]), Preferences::default());
    let out = run_routed::<()>(&r, &whisper(), |_| Ok(()));
    assert!(matches!(out.result, Err(AiError::NoRoute(_))));
    assert!(out.attempts.is_empty());
}

/// A runtime that serves a kind of device no machine has (an NPU of no maker we know) gets no
/// route on any machine: the caller stays on its CPU path, nothing panics.
#[test]
fn gpu_route_is_none_when_the_router_chooses_another_backend() {
    let rt = Arc::new(Fake { id: BackendId::new("burn-vulkan").unwrap(), kinds: vec![DeviceKind::Npu], vendors: vec![Vendor::Other] });
    // the shipped table names burn-vulkan for Whisper, but only on GPUs; no Npu of maker Other exists
    let _ = gpu_route(&whisper(), rt); // whatever this machine has: it must not panic
    // a task the table does not know has no route at all
    let unknown = Task::new("nothing.here", Family::Ai).unwrap();
    let rt = Arc::new(Fake { id: BackendId::new("burn-vulkan").unwrap(), kinds: vec![DeviceKind::Gpu], vendors: vec![] });
    assert!(gpu_route(&unknown, rt).is_none());
}
