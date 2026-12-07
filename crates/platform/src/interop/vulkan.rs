//! Vulkan side of the CUDA ↔ Vulkan interop (CFA4-GPU-INTEROP-001): a wgpu adapter's device UUID
//! (to find the GPU CUDA uses), and a wgpu buffer whose memory is exportable as an opaque file
//! descriptor (`VK_KHR_external_memory_fd`, wgpu's `VULKAN_EXTERNAL_MEMORY_FD` feature).
use std::os::fd::{FromRawFd, OwnedFd};

use ash::vk;
use wgpu::hal::api::Vulkan;

/// The Vulkan physical device's UUID (`VkPhysicalDeviceIDProperties::deviceUUID`, the same bytes
/// as CUDA's `cuDeviceGetUuid` for the same GPU), `None` for a non-Vulkan adapter or a Vulkan 1.0
/// instance.
pub fn adapter_uuid(adapter: &wgpu::Adapter) -> Option<[u8; 16]> {
    // SAFETY: the guard is only read while it lives; nothing is destroyed through it.
    let hal = unsafe { adapter.as_hal::<Vulkan>() }?;
    let shared = hal.shared_instance();
    if shared.instance_api_version() < vk::API_VERSION_1_1 {
        return None;
    }
    let mut id = vk::PhysicalDeviceIDProperties::default();
    {
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        // SAFETY: the physical device belongs to this instance (both come from the adapter), the
        // instance is Vulkan 1.1 or newer (checked above), and the output chain is live.
        unsafe { shared.raw_instance().get_physical_device_properties2(hal.raw_physical_device(), &mut properties) };
    }
    Some(id.device_uuid)
}

/// The UUID of the physical device a wgpu device runs on (see [`adapter_uuid`]).
pub fn device_uuid(device: &wgpu::Device) -> Option<[u8; 16]> {
    // SAFETY: the guard is only read while it lives; nothing is destroyed through it.
    let hal = unsafe { device.as_hal::<Vulkan>() }?;
    let shared = hal.shared_instance();
    if shared.instance_api_version() < vk::API_VERSION_1_1 {
        return None;
    }
    let mut id = vk::PhysicalDeviceIDProperties::default();
    {
        let mut properties = vk::PhysicalDeviceProperties2::default().push_next(&mut id);
        // SAFETY: the device's physical device belongs to its instance, the instance is Vulkan
        // 1.1 or newer (checked above), and the output chain is live.
        unsafe { shared.raw_instance().get_physical_device_properties2(hal.raw_physical_device(), &mut properties) };
    }
    Some(id.device_uuid)
}

/// A wgpu buffer on exportable memory, and that memory as a file descriptor for another API.
pub struct ExportedBuffer {
    /// The buffer, usable as `COPY_SRC | COPY_DST | STORAGE`; wgpu frees it and its memory when it
    /// is dropped (after the importer has released the memory).
    pub buffer: wgpu::Buffer,
    /// The memory as an opaque file descriptor (`VK_EXTERNAL_MEMORY_HANDLE_TYPE_OPAQUE_FD_BIT`).
    pub fd: OwnedFd,
    /// The allocation's size (what the importer must be told), at least the buffer's size.
    pub allocation: u64,
}

const HANDLE: vk::ExternalMemoryHandleTypeFlags = vk::ExternalMemoryHandleTypeFlags::OPAQUE_FD;

/// Allocate `size` bytes of device-local, exportable memory as a wgpu buffer. The device must
/// have been created with `wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD`.
pub fn export_buffer(device: &wgpu::Device, size: u64) -> Result<ExportedBuffer, String> {
    if size == 0 {
        return Err("an exported buffer cannot be empty".into());
    }
    if !device.features().contains(wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD) {
        return Err("the Vulkan device was created without external memory (VK_KHR_external_memory_fd)".into());
    }
    let (raw, instance, physical) = {
        // SAFETY: the guard is only read while it lives; the cloned function tables refer to the
        // device and instance wgpu keeps alive as long as `device`.
        let hal = unsafe { device.as_hal::<Vulkan>() }.ok_or("not a Vulkan device")?;
        (hal.raw_device().clone(), hal.shared_instance().raw_instance().clone(), hal.raw_physical_device())
    };
    let mut external = vk::ExternalMemoryBufferCreateInfo::default().handle_types(HANDLE);
    let info = vk::BufferCreateInfo::default()
        .size(size)
        .usage(vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST | vk::BufferUsageFlags::STORAGE_BUFFER)
        .sharing_mode(vk::SharingMode::EXCLUSIVE)
        .push_next(&mut external);
    // SAFETY: `raw` is wgpu's live device; the create info chain is live and valid.
    let buffer = unsafe { raw.create_buffer(&info, None) }.map_err(|e| format!("vkCreateBuffer: {e}"))?;
    let destroy_buffer = |raw: &ash::Device| {
        // SAFETY: the buffer was created above on this device and is not used anywhere else.
        unsafe { raw.destroy_buffer(buffer, None) }
    };
    // SAFETY: the buffer is live and belongs to `raw`.
    let requirements = unsafe { raw.get_buffer_memory_requirements(buffer) };
    // SAFETY: the physical device belongs to this instance.
    let memory_properties = unsafe { instance.get_physical_device_memory_properties(physical) };
    let types = &memory_properties.memory_types[..(memory_properties.memory_type_count as usize).min(vk::MAX_MEMORY_TYPES)];
    let allowed = |i: usize| requirements.memory_type_bits & (1 << i) != 0;
    let Some(type_index) = (0..types.len())
        .find(|&i| allowed(i) && types[i].property_flags.contains(vk::MemoryPropertyFlags::DEVICE_LOCAL))
        .or_else(|| (0..types.len()).find(|&i| allowed(i)))
    else {
        destroy_buffer(&raw);
        return Err("no Vulkan memory type takes the exportable buffer".into());
    };
    let mut export = vk::ExportMemoryAllocateInfo::default().handle_types(HANDLE);
    let allocate = vk::MemoryAllocateInfo::default().allocation_size(requirements.size).memory_type_index(type_index as u32).push_next(&mut export);
    // SAFETY: the allocate info chain is live and valid for this device.
    let memory = match unsafe { raw.allocate_memory(&allocate, None) } {
        Ok(m) => m,
        Err(e) => {
            destroy_buffer(&raw);
            return Err(format!("vkAllocateMemory (exportable): {e}"));
        }
    };
    let free = |raw: &ash::Device| {
        destroy_buffer(raw);
        // SAFETY: the memory was allocated above and nothing else refers to it.
        unsafe { raw.free_memory(memory, None) }
    };
    // SAFETY: buffer and memory are live, unbound, of this device; the memory type was allowed.
    if let Err(e) = unsafe { raw.bind_buffer_memory(buffer, memory, 0) } {
        free(&raw);
        return Err(format!("vkBindBufferMemory: {e}"));
    }
    let fd_functions = ash::khr::external_memory_fd::Device::new(&instance, &raw);
    let get = vk::MemoryGetFdInfoKHR::default().memory(memory).handle_type(HANDLE);
    // SAFETY: the device was created with VK_KHR_external_memory_fd (the wgpu feature, checked
    // above) and the memory was allocated exportable as this handle type.
    let fd = match unsafe { fd_functions.get_memory_fd(&get) } {
        Ok(fd) if fd >= 0 => fd,
        Ok(_) => {
            free(&raw);
            return Err("vkGetMemoryFdKHR returned an invalid descriptor".into());
        }
        Err(e) => {
            free(&raw);
            return Err(format!("vkGetMemoryFdKHR: {e}"));
        }
    };
    // SAFETY: vkGetMemoryFdKHR hands the caller a new descriptor it owns.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    // SAFETY: from here on wgpu owns buffer and memory exclusively (it destroys both when the
    // buffer drops); offset 0 and `size` lie inside the allocation (`requirements.size`).
    let hal_buffer = unsafe { wgpu::hal::vulkan::Buffer::from_raw_managed(buffer, memory, 0, size) };
    let descriptor = wgpu::BufferDescriptor {
        label: Some("cfa4 exported (CUDA interop)"),
        size,
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    };
    // SAFETY: the hal buffer was created on this device's raw device, matches the descriptor
    // (size, transfer and storage usage), is bound to memory, and is not empty.
    let buffer = unsafe { device.create_buffer_from_hal::<Vulkan>(hal_buffer, &descriptor) };
    Ok(ExportedBuffer { buffer, fd, allocation: requirements.size })
}

/// The Vulkan adapters (name, UUID, whether they offer exportable memory) and a device on the one
/// whose UUID is `uuid`, with external memory enabled.
pub struct Opened {
    pub adapters: Vec<(String, Option<[u8; 16]>, bool)>,
    pub device: Option<(wgpu::Adapter, wgpu::Device, wgpu::Queue)>,
    pub why: Option<String>,
}

/// Enumerate the Vulkan adapters and open the one with `uuid` (the CUDA device's).
pub fn open_matching(uuid: [u8; 16]) -> Opened {
    let mut opened = Opened { adapters: Vec::new(), device: None, why: None };
    if !wgpu::Instance::enabled_backend_features().contains(wgpu::Backends::VULKAN) {
        opened.why = Some("this build has no Vulkan backend".into());
        return opened;
    }
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::VULKAN;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
    let mut chosen = None;
    for adapter in adapters {
        let id = adapter_uuid(&adapter);
        let external = adapter.features().contains(wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD);
        opened.adapters.push((adapter.get_info().name, id, external));
        if chosen.is_none() && id == Some(uuid) {
            chosen = Some(adapter);
        }
    }
    let Some(adapter) = chosen else {
        opened.why = Some("no Vulkan adapter has the CUDA device's UUID".into());
        return opened;
    };
    if !adapter.features().contains(wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD) {
        opened.why = Some("the matching Vulkan adapter offers no VK_KHR_external_memory_fd".into());
        return opened;
    }
    let descriptor = wgpu::DeviceDescriptor { required_features: wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD, ..Default::default() };
    match pollster::block_on(adapter.request_device(&descriptor)) {
        Ok((device, queue)) => opened.device = Some((adapter, device, queue)),
        Err(e) => opened.why = Some(format!("the Vulkan device with external memory did not open: {e}")),
    }
    opened
}

/// Copy `size` bytes of `buffer` back to the host (a staging buffer, mapped).
pub fn read_back(device: &wgpu::Device, queue: &wgpu::Queue, buffer: &wgpu::Buffer, size: u64) -> Result<Vec<u8>, String> {
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cfa4 interop readback"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cfa4 interop readback") });
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
    queue.submit([encoder.finish()]);
    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |r| {
        let _ = tx.send(r);
    });
    device
        .poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(std::time::Duration::from_secs(30)) })
        .map_err(|e| format!("waiting for the readback: {e}"))?;
    rx.recv().map_err(|e| e.to_string())?.map_err(|e| format!("mapping the readback: {e}"))?;
    let bytes = slice.get_mapped_range().map_err(|e| format!("reading the readback: {e}"))?.to_vec();
    staging.unmap();
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// On any Vulkan adapter with external memory (lavapipe included): the exported buffer is a
    /// working wgpu buffer and its memory comes out as a descriptor. Skips without one.
    #[test]
    fn exported_buffers_work_as_wgpu_buffers() {
        if !wgpu::Instance::enabled_backend_features().contains(wgpu::Backends::VULKAN) {
            eprintln!("SKIPPED: no Vulkan backend in this build");
            return;
        }
        let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
        descriptor.backends = wgpu::Backends::VULKAN;
        let instance = wgpu::Instance::new(descriptor);
        let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::VULKAN));
        let Some(adapter) = adapters.into_iter().find(|a| a.features().contains(wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD)) else {
            eprintln!("SKIPPED: no Vulkan adapter with external memory");
            return;
        };
        assert!(adapter_uuid(&adapter).is_some(), "a Vulkan 1.1 adapter has a UUID");
        let descriptor = wgpu::DeviceDescriptor { required_features: wgpu::Features::VULKAN_EXTERNAL_MEMORY_FD, ..Default::default() };
        let (device, queue) = pollster::block_on(adapter.request_device(&descriptor)).expect("device");
        let exported = export_buffer(&device, 4096 + 13).expect("exported buffer");
        assert!(exported.allocation >= 4096 + 13);
        let data: Vec<u8> = (0..4096u32 + 16).map(|i| (i * 7 % 251) as u8).collect();
        queue.write_buffer(&exported.buffer, 0, &data[..4096]);
        let back = read_back(&device, &queue, &exported.buffer, 4096).expect("readback");
        assert_eq!(back, data[..4096]);
        // a device without the feature refuses instead of failing in the driver
        let (plain, _) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).expect("device");
        assert!(export_buffer(&plain, 16).is_err());
        assert!(export_buffer(&device, 0).is_err());
    }
}
