//! DMA-BUF feasibility probe between two GPUs (CFA4-VRAMSHARE-001 WP-03b, plan 19.5): export a
//! buffer on A as a `DMA_BUF` descriptor, ask B whether it can take it, import it, copy 4 MiB out
//! of it on B and compare byte for byte. `cfa4-cli gpu-transfer-check --dmabuf-probe`.
//!
//! A refusal at any step is a result, not an error: transfer code is only written where the probe
//! succeeds, and host staging (`cfa4_gpu::transfer`) stays the path everywhere else.
//!
//! The probe makes its own Vulkan devices (wgpu's do not enable `VK_EXT_external_memory_dma_buf`)
//! on the physical devices behind the given wgpu adapters, and destroys everything it made.
use std::cell::Cell;
use std::os::fd::{FromRawFd, IntoRawFd, OwnedFd};
use std::panic::{AssertUnwindSafe, catch_unwind};

use ash::vk;
use wgpu::hal::api::Vulkan;

/// Bytes each direction copies.
pub const PROBE_BYTES: u64 = 4 * 1024 * 1024;

const HANDLE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::DMA_BUF_EXT;
const WAIT_NS: u64 = 5_000_000_000;

/// One step of one direction.
#[derive(Clone, Debug)]
pub struct Step {
    pub name: &'static str,
    pub ok: bool,
    pub detail: String,
}

/// How one direction ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The bytes read on B are the bytes written on A.
    Supported,
    /// A driver query or call refused a step (the last one in the list).
    Unsupported,
    /// Every call succeeded and the bytes differ.
    Mismatch,
}

/// The adapter a direction starts or ends on.
#[derive(Clone, Debug)]
pub struct Gpu {
    pub name: String,
    pub pci: String,
}

#[derive(Clone, Debug)]
pub struct Direction {
    pub from: Gpu,
    pub to: Gpu,
    pub verdict: Verdict,
    pub steps: Vec<Step>,
}

fn ident(adapter: &wgpu::Adapter) -> Gpu {
    let info = adapter.get_info();
    Gpu { name: info.name, pci: info.device_pci_bus_id }
}

/// Probe every ordered pair of `adapters`.
pub fn probe(adapters: &[wgpu::Adapter]) -> Vec<Direction> {
    let mut directions = Vec::new();
    for (i, from) in adapters.iter().enumerate() {
        for (j, to) in adapters.iter().enumerate() {
            if i != j {
                directions.push(direction(from, to));
            }
        }
    }
    directions
}

fn direction(from: &wgpu::Adapter, to: &wgpu::Adapter) -> Direction {
    let mut steps = Vec::new();
    let verdict = catch_unwind(AssertUnwindSafe(|| attempt(from, to, &mut steps))).unwrap_or_else(|_| {
        steps.push(Step { name: "probe", ok: false, detail: "the probe panicked".into() });
        Verdict::Unsupported
    });
    Direction { from: ident(from), to: ident(to), verdict, steps }
}

/// Record the outcome of a step; `None` stops the direction.
fn step<T>(steps: &mut Vec<Step>, name: &'static str, result: Result<(T, String), String>) -> Option<T> {
    match result {
        Ok((value, detail)) => {
            steps.push(Step { name, ok: true, detail });
            Some(value)
        }
        Err(detail) => {
            steps.push(Step { name, ok: false, detail });
            None
        }
    }
}

fn pattern(len: u64) -> Vec<u8> {
    let mut x = 0x2545_F491_u32;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 24) as u8
        })
        .collect()
}

fn attempt(from: &wgpu::Adapter, to: &wgpu::Adapter, steps: &mut Vec<Step>) -> Verdict {
    attempt_inner(from, to, steps).unwrap_or(Verdict::Unsupported)
}

fn attempt_inner(from: &wgpu::Adapter, to: &wgpu::Adapter, steps: &mut Vec<Step>) -> Option<Verdict> {
    let a = step(steps, "open A", Device::open(from).map(|d| (d, String::new())))?;
    let b = step(steps, "open B", Device::open(to).map(|d| (d, String::new())))?;
    step(steps, "A can export", a.supports(vk::ExternalMemoryFeatureFlags::EXPORTABLE))?;
    step(steps, "B can import", b.supports(vk::ExternalMemoryFeatureFlags::IMPORTABLE))?;

    let data = pattern(PROBE_BYTES);
    let upload = step(steps, "A upload buffer", a.host_buffer(PROBE_BYTES).map(|x| (x, String::new())))?;
    step(steps, "A write pattern", upload.write(&data).map(|()| ((), String::new())))?;
    let shared = step(steps, "A exportable buffer", a.exportable_buffer(PROBE_BYTES).map(|x| (x, String::new())))?;
    step(steps, "A fill shared buffer", a.copy(upload.buffer, shared.buffer, PROBE_BYTES, Side::Release).map(|()| ((), String::new())))?;
    let fd = step(steps, "A export DMA_BUF", shared.export().map(|fd| (fd, String::new())))?;

    let bits = step(steps, "B fd properties", b.fd_memory_types(&fd).map(|bits| (bits, format!("memory type bits {bits:#x}"))))?;
    let imported = step(steps, "B import", b.imported_buffer(PROBE_BYTES, fd, bits).map(|x| (x, String::new())))?;
    // Only a `FOREIGN` ownership transfer is defined between two different devices (`EXTERNAL` is
    // limited to one device group and driver), so without it the content is not judged.
    let foreign = if a.foreign && b.foreign { Ok(((), String::new())) } else { Err(format!("no {}", ash::ext::queue_family_foreign::NAME.to_string_lossy())) };
    step(steps, "queue family foreign", foreign)?;
    let readback = step(steps, "B readback buffer", b.host_buffer(PROBE_BYTES).map(|x| (x, String::new())))?;
    step(steps, "B copy", b.copy(imported.buffer, readback.buffer, PROBE_BYTES, Side::Acquire).map(|()| ((), String::new())))?;
    let read = step(steps, "B read", readback.read().map(|r| (r, String::new())))?;

    let first_difference = read.iter().zip(&data).position(|(x, y)| x != y);
    let same = read.len() == data.len() && first_difference.is_none();
    steps.push(Step {
        name: "compare",
        ok: same,
        detail: match first_difference {
            Some(at) => format!("first difference at byte {at}"),
            None => format!("{} bytes", read.len()),
        },
    });
    Some(if same { Verdict::Supported } else { Verdict::Mismatch })
}

/// Which end of the shared buffer a copy is on (the queue family ownership transfer it records).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    /// `dst` is the shared buffer: hand it to the other device after the copy.
    Release,
    /// `src` is the shared buffer: take it over before the copy.
    Acquire,
}

/// The first memory type allowed by `bits` that has all of `wanted`.
fn memory_type(types: &[vk::MemoryType], bits: u32, wanted: vk::MemoryPropertyFlags) -> Option<u32> {
    (0u32..).zip(types).take(vk::MAX_MEMORY_TYPES).find(|(i, t)| bits & (1 << i) != 0 && t.property_flags.contains(wanted)).map(|(i, _)| i)
}

/// A Vulkan device of our own on an adapter's physical device.
struct Device<'a> {
    // keeps the instance and physical device alive
    adapter: &'a wgpu::Adapter,
    instance: ash::Instance,
    physical: vk::PhysicalDevice,
    raw: ash::Device,
    queue: vk::Queue,
    family: u32,
    pool: vk::CommandPool,
    fence: vk::Fence,
    /// `VK_EXT_queue_family_foreign` is enabled.
    foreign: bool,
    /// Work that did not finish in time: its objects must not be destroyed, so they are leaked.
    stuck: Cell<bool>,
}

impl<'a> Device<'a> {
    fn open(adapter: &'a wgpu::Adapter) -> Result<Self, String> {
        let (instance, physical, version) = {
            // SAFETY: the guard is only read while it lives; the cloned function table refers to
            // the instance the adapter keeps alive for `'a`.
            let hal = unsafe { adapter.as_hal::<Vulkan>() }.ok_or("not a Vulkan adapter")?;
            let shared = hal.shared_instance();
            (shared.raw_instance().clone(), hal.raw_physical_device(), shared.instance_api_version())
        };
        if version < vk::API_VERSION_1_1 {
            return Err("the Vulkan instance is older than 1.1".into());
        }
        // SAFETY: the physical device belongs to this instance.
        let available = unsafe { instance.enumerate_device_extension_properties(physical) }.map_err(|e| format!("listing extensions: {e}"))?;
        let wanted = [ash::khr::external_memory_fd::NAME, ash::ext::external_memory_dma_buf::NAME];
        let has = |name| available.iter().any(|e| e.extension_name_as_c_str() == Ok(name));
        for name in wanted {
            if !has(name) {
                return Err(format!("no {}", name.to_string_lossy()));
            }
        }
        // SAFETY: the physical device belongs to this instance.
        let families = unsafe { instance.get_physical_device_queue_family_properties(physical) };
        let usable = vk::QueueFlags::TRANSFER | vk::QueueFlags::GRAPHICS | vk::QueueFlags::COMPUTE;
        let family = (0u32..).zip(&families).find(|(_, f)| f.queue_flags.intersects(usable)).map(|(i, _)| i).ok_or("no queue can copy")?;
        let priorities = [1.0];
        let queues = [vk::DeviceQueueCreateInfo::default().queue_family_index(family).queue_priorities(&priorities)];
        let foreign = has(ash::ext::queue_family_foreign::NAME);
        let mut names: Vec<_> = wanted.iter().map(|n| n.as_ptr()).collect();
        if foreign {
            names.push(ash::ext::queue_family_foreign::NAME.as_ptr());
        }
        let info = vk::DeviceCreateInfo::default().queue_create_infos(&queues).enabled_extension_names(&names);
        // SAFETY: the create info and everything it points to live across the call, and the
        // extensions were reported by this physical device.
        let raw = unsafe { instance.create_device(physical, &info, None) }.map_err(|e| format!("vkCreateDevice: {e}"))?;
        // SAFETY: the device was created with one queue of this family.
        let queue = unsafe { raw.get_device_queue(family, 0) };
        let mut device =
            Self { adapter, instance, physical, raw, queue, family, pool: vk::CommandPool::null(), fence: vk::Fence::null(), foreign, stuck: Cell::new(false) };
        let pool = vk::CommandPoolCreateInfo::default().queue_family_index(family);
        // SAFETY: live device, valid create info.
        device.pool = unsafe { device.raw.create_command_pool(&pool, None) }.map_err(|e| format!("vkCreateCommandPool: {e}"))?;
        // SAFETY: live device, valid create info.
        device.fence = unsafe { device.raw.create_fence(&vk::FenceCreateInfo::default(), None) }.map_err(|e| format!("vkCreateFence: {e}"))?;
        Ok(device)
    }

    /// Whether a transfer buffer with a `DMA_BUF` handle has `feature` on this device.
    fn supports(&self, feature: vk::ExternalMemoryFeatureFlags) -> Result<((), String), String> {
        let info =
            vk::PhysicalDeviceExternalBufferInfo::default().usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST).handle_type(HANDLE);
        let mut properties = vk::ExternalBufferProperties::default();
        // SAFETY: the physical device belongs to this instance, which is Vulkan 1.1 or newer
        // (checked in `open`); both structures are live.
        unsafe { self.instance.get_physical_device_external_buffer_properties(self.physical, &info, &mut properties) };
        let features = properties.external_memory_properties.external_memory_features;
        if features.contains(feature) { Ok(((), format!("{features:?}"))) } else { Err(format!("external memory features {features:?}")) }
    }

    fn create_buffer(&self, size: u64, external: bool) -> Result<Buffer<'_>, String> {
        let mut handle = vk::ExternalMemoryBufferCreateInfo::default().handle_types(HANDLE);
        let mut info = vk::BufferCreateInfo::default()
            .size(size)
            .usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST)
            .sharing_mode(vk::SharingMode::EXCLUSIVE);
        if external {
            info = info.push_next(&mut handle);
        }
        // SAFETY: live device; the create info chain is valid.
        let buffer = unsafe { self.raw.create_buffer(&info, None) }.map_err(|e| format!("vkCreateBuffer: {e}"))?;
        Ok(Buffer { device: self, buffer, memory: vk::DeviceMemory::null(), size })
    }

    fn requirements(&self, buffer: &Buffer<'_>) -> vk::MemoryRequirements {
        // SAFETY: the buffer is live and belongs to this device.
        unsafe { self.raw.get_buffer_memory_requirements(buffer.buffer) }
    }

    fn memory_types(&self) -> Vec<vk::MemoryType> {
        // SAFETY: the physical device belongs to this instance.
        let p = unsafe { self.instance.get_physical_device_memory_properties(self.physical) };
        p.memory_types.iter().take(p.memory_type_count as usize).copied().collect()
    }

    fn bind(&self, buffer: &mut Buffer<'_>, info: &vk::MemoryAllocateInfo<'_>) -> Result<(), String> {
        // SAFETY: live device; the allocate info chain is valid.
        buffer.memory = unsafe { self.raw.allocate_memory(info, None) }.map_err(|e| format!("vkAllocateMemory: {e}"))?;
        // SAFETY: buffer and memory are live, unbound and of this device; the caller chose a
        // memory type the buffer's requirements allow.
        unsafe { self.raw.bind_buffer_memory(buffer.buffer, buffer.memory, 0) }.map_err(|e| format!("vkBindBufferMemory: {e}"))
    }

    fn host_buffer(&self, size: u64) -> Result<Buffer<'_>, String> {
        let mut buffer = self.create_buffer(size, false)?;
        let requirements = self.requirements(&buffer);
        let wanted = vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
        let index = memory_type(&self.memory_types(), requirements.memory_type_bits, wanted).ok_or("no host-visible memory type")?;
        let info = vk::MemoryAllocateInfo::default().allocation_size(requirements.size).memory_type_index(index);
        self.bind(&mut buffer, &info)?;
        Ok(buffer)
    }

    fn exportable_buffer(&self, size: u64) -> Result<Buffer<'_>, String> {
        let mut buffer = self.create_buffer(size, true)?;
        let requirements = self.requirements(&buffer);
        let types = self.memory_types();
        let index = memory_type(&types, requirements.memory_type_bits, vk::MemoryPropertyFlags::DEVICE_LOCAL)
            .or_else(|| memory_type(&types, requirements.memory_type_bits, vk::MemoryPropertyFlags::empty()))
            .ok_or("no memory type takes the exportable buffer")?;
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().buffer(buffer.buffer);
        let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(HANDLE);
        let info =
            vk::MemoryAllocateInfo::default().allocation_size(requirements.size).memory_type_index(index).push_next(&mut export).push_next(&mut dedicated);
        self.bind(&mut buffer, &info)?;
        Ok(buffer)
    }

    fn fd_memory_types(&self, fd: &OwnedFd) -> Result<u32, String> {
        let functions = ash::khr::external_memory_fd::Device::new(&self.instance, &self.raw);
        let mut properties = vk::MemoryFdPropertiesKHR::default();
        // SAFETY: the extension is enabled on this device, the descriptor is open for the whole
        // call (borrowed) and is a DMA_BUF; the output structure is live.
        unsafe { functions.get_memory_fd_properties(HANDLE, std::os::fd::AsRawFd::as_raw_fd(fd), &mut properties) }
            .map_err(|e| format!("vkGetMemoryFdPropertiesKHR: {e}"))?;
        Ok(properties.memory_type_bits)
    }

    fn imported_buffer(&self, size: u64, fd: OwnedFd, fd_bits: u32) -> Result<Buffer<'_>, String> {
        let mut buffer = self.create_buffer(size, true)?;
        let requirements = self.requirements(&buffer);
        let index = memory_type(&self.memory_types(), requirements.memory_type_bits & fd_bits, vk::MemoryPropertyFlags::empty())
            .ok_or_else(|| format!("no memory type takes both the buffer ({:#x}) and the descriptor ({fd_bits:#x})", requirements.memory_type_bits))?;
        let raw_fd = fd.into_raw_fd();
        let mut import = vk::ImportMemoryFdInfoKHR::default().handle_type(HANDLE).fd(raw_fd);
        let mut dedicated = vk::MemoryDedicatedAllocateInfo::default().buffer(buffer.buffer);
        let info =
            vk::MemoryAllocateInfo::default().allocation_size(requirements.size).memory_type_index(index).push_next(&mut import).push_next(&mut dedicated);
        // SAFETY: live device; the chain is valid; the descriptor is an open DMA_BUF we own.
        match unsafe { self.raw.allocate_memory(&info, None) } {
            // on success the driver owns the descriptor
            Ok(memory) => buffer.memory = memory,
            Err(e) => {
                // SAFETY: a failed import leaves the descriptor ours; it is closed once, here.
                drop(unsafe { OwnedFd::from_raw_fd(raw_fd) });
                return Err(format!("vkAllocateMemory (import): {e}"));
            }
        }
        // SAFETY: buffer and imported memory are live, unbound and of this device; the memory type
        // was allowed by the buffer's requirements.
        unsafe { self.raw.bind_buffer_memory(buffer.buffer, buffer.memory, 0) }.map_err(|e| format!("vkBindBufferMemory: {e}"))?;
        Ok(buffer)
    }

    /// Copy `size` bytes on the queue and wait for it.
    fn copy(&self, src: vk::Buffer, dst: vk::Buffer, size: u64, side: Side) -> Result<(), String> {
        let allocate = vk::CommandBufferAllocateInfo::default().command_pool(self.pool).level(vk::CommandBufferLevel::PRIMARY).command_buffer_count(1);
        // SAFETY: live device and pool; the pool is only used from this thread. The command buffer
        // is freed with the pool.
        let commands = unsafe { self.raw.allocate_command_buffers(&allocate) }.map_err(|e| format!("vkAllocateCommandBuffers: {e}"))?;
        let cmd = *commands.first().ok_or("no command buffer")?;
        let barrier = |buffer, from_family, to_family, from_access, to_access| {
            vk::BufferMemoryBarrier::default()
                .buffer(buffer)
                .size(size)
                .src_queue_family_index(from_family)
                .dst_queue_family_index(to_family)
                .src_access_mask(from_access)
                .dst_access_mask(to_access)
        };
        // without the extension the run stops before the content is judged (`attempt_inner`)
        let other = if self.foreign { vk::QUEUE_FAMILY_FOREIGN_EXT } else { vk::QUEUE_FAMILY_EXTERNAL };
        let region = [vk::BufferCopy::default().size(size)];
        // SAFETY: the command buffer is new; `src` and `dst` are live buffers of this device of at
        // least `size` bytes, bound to memory.
        unsafe {
            self.raw.begin_command_buffer(cmd, &vk::CommandBufferBeginInfo::default()).map_err(|e| format!("vkBeginCommandBuffer: {e}"))?;
            if side == Side::Acquire {
                let take = [barrier(src, other, self.family, vk::AccessFlags::empty(), vk::AccessFlags::TRANSFER_READ)];
                self.raw.cmd_pipeline_barrier(
                    cmd,
                    vk::PipelineStageFlags::TOP_OF_PIPE,
                    vk::PipelineStageFlags::TRANSFER,
                    vk::DependencyFlags::empty(),
                    &[],
                    &take,
                    &[],
                );
            }
            self.raw.cmd_copy_buffer(cmd, src, dst, &region);
            let (after, stage) = if side == Side::Release {
                (barrier(dst, self.family, other, vk::AccessFlags::TRANSFER_WRITE, vk::AccessFlags::empty()), vk::PipelineStageFlags::BOTTOM_OF_PIPE)
            } else {
                (
                    barrier(dst, vk::QUEUE_FAMILY_IGNORED, vk::QUEUE_FAMILY_IGNORED, vk::AccessFlags::TRANSFER_WRITE, vk::AccessFlags::HOST_READ),
                    vk::PipelineStageFlags::HOST,
                )
            };
            self.raw.cmd_pipeline_barrier(cmd, vk::PipelineStageFlags::TRANSFER, stage, vk::DependencyFlags::empty(), &[], &[after], &[]);
            self.raw.end_command_buffer(cmd).map_err(|e| format!("vkEndCommandBuffer: {e}"))?;
        }
        let submit = [vk::SubmitInfo::default().command_buffers(&commands)];
        // SAFETY: the command buffer is recorded, the queue and fence are this device's, the fence
        // is unsignalled.
        unsafe { self.raw.queue_submit(self.queue, &submit, self.fence) }.map_err(|e| format!("vkQueueSubmit: {e}"))?;
        // SAFETY: the fence is live and was just submitted.
        if let Err(e) = unsafe { self.raw.wait_for_fences(&[self.fence], true, WAIT_NS) } {
            self.stuck.set(true);
            return Err(format!("vkWaitForFences: {e}"));
        }
        // SAFETY: the fence is signalled and not in use by any queue.
        unsafe { self.raw.reset_fences(&[self.fence]) }.map_err(|e| format!("vkResetFences: {e}"))
    }
}

impl Drop for Device<'_> {
    fn drop(&mut self) {
        if self.stuck.get() {
            // the leaked device must not outlive its instance: keep the instance alive as well
            std::mem::forget(self.adapter.clone());
            return;
        }
        // SAFETY: every buffer borrows the device, so they are gone; all submitted work has been
        // waited for. Destroying a null pool or fence is a no-op.
        unsafe {
            self.raw.destroy_fence(self.fence, None);
            self.raw.destroy_command_pool(self.pool, None);
            self.raw.destroy_device(None);
        }
    }
}

struct Buffer<'d> {
    device: &'d Device<'d>,
    buffer: vk::Buffer,
    memory: vk::DeviceMemory,
    size: u64,
}

impl Buffer<'_> {
    /// Map the whole (host-visible) buffer for `use_it`.
    fn mapped<T>(&self, use_it: impl FnOnce(*mut u8, usize) -> T) -> Result<T, String> {
        let len = usize::try_from(self.size).map_err(|_| "buffer too large to map")?;
        // SAFETY: host buffers are bound to host-visible memory that is not mapped, and no queue
        // work on them is pending (`copy` waits).
        let pointer = unsafe { self.device.raw.map_memory(self.memory, 0, self.size, vk::MemoryMapFlags::empty()) }.map_err(|e| format!("vkMapMemory: {e}"))?;
        let result = use_it(pointer.cast::<u8>(), len);
        // SAFETY: mapped just above; `use_it` does not keep the pointer.
        unsafe { self.device.raw.unmap_memory(self.memory) };
        Ok(result)
    }

    fn write(&self, data: &[u8]) -> Result<(), String> {
        self.mapped(|pointer, len| {
            // SAFETY: the mapping is `len` bytes, the copy is bounded by both lengths, and a
            // driver mapping cannot overlap a Rust slice.
            unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), pointer, len.min(data.len())) };
        })
    }

    fn read(&self) -> Result<Vec<u8>, String> {
        self.mapped(|pointer, len| {
            // SAFETY: the mapping is `len` initialised bytes (written by the copy before it) and
            // is coherent host memory.
            unsafe { std::slice::from_raw_parts(pointer, len) }.to_vec()
        })
    }

    fn export(&self) -> Result<OwnedFd, String> {
        let functions = ash::khr::external_memory_fd::Device::new(&self.device.instance, &self.device.raw);
        let get = vk::MemoryGetFdInfoKHR::default().memory(self.memory).handle_type(HANDLE);
        // SAFETY: the extension is enabled and the memory was allocated exportable as DMA_BUF.
        let fd = unsafe { functions.get_memory_fd(&get) }.map_err(|e| format!("vkGetMemoryFdKHR: {e}"))?;
        if fd < 0 {
            return Err("vkGetMemoryFdKHR returned an invalid descriptor".into());
        }
        // SAFETY: vkGetMemoryFdKHR hands the caller a new descriptor it owns.
        Ok(unsafe { OwnedFd::from_raw_fd(fd) })
    }
}

impl Drop for Buffer<'_> {
    fn drop(&mut self) {
        if self.device.stuck.get() {
            return;
        }
        // SAFETY: both belong to this device, are used nowhere else and have no pending work.
        // Freeing null memory is a no-op.
        unsafe {
            self.device.raw.destroy_buffer(self.buffer, None);
            self.device.raw.free_memory(self.memory, None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_type_takes_only_allowed_types_with_the_properties() {
        let host = vk::MemoryPropertyFlags::HOST_VISIBLE;
        let types =
            [vk::MemoryType { property_flags: vk::MemoryPropertyFlags::DEVICE_LOCAL, heap_index: 0 }, vk::MemoryType { property_flags: host, heap_index: 1 }];
        assert_eq!(memory_type(&types, 0b11, host), Some(1));
        assert_eq!(memory_type(&types, 0b01, host), None);
        assert_eq!(memory_type(&types, 0, vk::MemoryPropertyFlags::empty()), None);
        // more types than Vulkan allows must not overflow the bit test
        let many = vec![types[0]; 40];
        assert_eq!(memory_type(&many, u32::MAX, host), None);
    }

    /// Two devices on one adapter (lavapipe included): every step is reported, a refusal is a
    /// result, and data that arrives is the data that was sent. Skips without a Vulkan adapter.
    #[test]
    fn probe_reports_every_step_and_never_mismatches() {
        let Some(adapter) = cfa4_gpu::transfer::vulkan_adapters().into_iter().next() else {
            eprintln!("SKIPPED: no Vulkan adapter");
            return;
        };
        let directions = probe(&[adapter.clone(), adapter]);
        assert_eq!(directions.len(), 2);
        for d in &directions {
            eprintln!("{:?}: {:?}", d.verdict, d.steps);
            assert_ne!(d.verdict, Verdict::Mismatch);
            let last = d.steps.last().expect("a step");
            assert_eq!(last.ok, d.verdict == Verdict::Supported);
        }
        assert!(probe(&[]).is_empty());
    }
}
