//! The devices a transfer runs on: their own wgpu devices, apart from the compositor's shared
//! one, with error handlers that record the fault instead of wgpu's default panic.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::TransferError;

/// Which GPU a device is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceIdent {
    /// `domain:bus:device.function`; `None` where the driver publishes none.
    pub pci: Option<String>,
    pub name: String,
}

impl DeviceIdent {
    pub fn of(info: &wgpu::AdapterInfo) -> Self {
        let pci = Some(info.device_pci_bus_id.clone()).filter(|s| !s.is_empty());
        Self { pci, name: info.name.clone() }
    }
}

#[derive(Default)]
struct State {
    /// The first error since the last [`TransferDevice::take_fault`].
    fault: Mutex<Option<TransferError>>,
    /// Why the device is excluded for good.
    dead: Mutex<Option<String>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // a panic elsewhere must not end transfers for good
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl State {
    fn record(&self, error: TransferError) {
        lock(&self.fault).get_or_insert(error);
    }
    fn kill(&self, why: String) {
        lock(&self.dead).get_or_insert(why);
    }
}

/// A wgpu device and queue that take part in transfers. Buffers of a request are created on
/// [`TransferDevice::device`].
pub struct TransferDevice {
    device: wgpu::Device,
    queue: wgpu::Queue,
    ident: DeviceIdent,
    state: Arc<State>,
    /// One transfer at a time per device, so a fault belongs to the transfer that caused it.
    busy: Mutex<()>,
}

impl TransferDevice {
    /// Open a new device on `adapter`.
    pub fn open(adapter: &wgpu::Adapter) -> Result<Self, TransferError> {
        let ident = DeviceIdent::of(&adapter.get_info());
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))
            .map_err(|e| TransferError::NoAdapter(format!("{}: {e}", ident.name)))?;
        let state = Arc::new(State::default());
        let lost = crate::export_renderer::lost_gpu_reporter(adapter.get_info());
        let on_error = lost.clone();
        let seen = state.clone();
        device.on_uncaptured_error(Arc::new(move |e: wgpu::Error| match e {
            wgpu::Error::OutOfMemory { .. } => seen.record(TransferError::OutOfMemory(e.to_string())),
            // the caller's mistake (e.g. a buffer of another device): the device stays usable
            wgpu::Error::Validation { .. } => seen.record(TransferError::InvalidRequest(e.to_string())),
            _ => {
                on_error(&e.to_string());
                seen.kill(e.to_string());
                seen.record(TransferError::Backend(e.to_string()));
            }
        }));
        let seen = state.clone();
        device.set_device_lost_callback(move |reason, message| {
            if !matches!(reason, wgpu::DeviceLostReason::Destroyed) {
                lost(&format!("GPU device lost ({reason:?}): {message}"));
            }
            seen.kill(format!("{reason:?}: {message}"));
        });
        Ok(Self { device, queue, ident, state, busy: Mutex::new(()) })
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }
    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }
    pub fn ident(&self) -> &DeviceIdent {
        &self.ident
    }

    pub(crate) fn hold(&self) -> MutexGuard<'_, ()> {
        lock(&self.busy)
    }

    /// `Err` when the device is excluded or has recorded a fault (which this clears).
    pub(crate) fn check(&self) -> Result<(), TransferError> {
        if let Some(why) = lock(&self.state.dead).clone() {
            return Err(TransferError::DeviceLost(why));
        }
        self.take_fault().map_or(Ok(()), Err)
    }

    pub(crate) fn take_fault(&self) -> Option<TransferError> {
        lock(&self.state.fault).take()
    }

    pub(crate) fn exclude(&self, why: &str) {
        self.state.kill(why.to_owned());
    }
}

/// Every Vulkan adapter of this machine, software rasterisers included; empty for a build or a
/// machine without Vulkan.
pub fn vulkan_adapters() -> Vec<wgpu::Adapter> {
    if !wgpu::Instance::enabled_backend_features().contains(wgpu::Backends::VULKAN) {
        return Vec::new();
    }
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN))
}
