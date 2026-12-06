//! A fixed set of picture slots in GPU memory both CUDA and the GPU compositor see
//! (CFA4-GPU-INTEROP-001 M3): each slot is a wgpu buffer on the compositor's device, exported once
//! and imported into CUDA once. NVDEC copies a decoded picture into a free slot device to device;
//! the picture leaves as a [`SharedBiplanar`] frame holding the slot until its last user drops it.
//! The slot count bounds the GPU memory (N5): with every slot taken the decoder reads back to the
//! host as before.
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use cfa4_frame::VideoFrame;
use cfa4_frame::biplanar::Geometry;
use cfa4_gpu::shared::{ROW_ALIGNMENT, SharedBiplanar, SharedLayout};

use super::cuda::{Cuda, External, MappedBuffer};
use super::vulkan;
use crate::nvenc::device::Device;

/// Slots of one picture size and depth.
pub struct SlotPool {
    cuda: Cuda,
    device: wgpu::Device,
    queue: wgpu::Queue,
    /// Every slot's layout but its crop (the decoder's surface: `rows` coded rows, `pitch` bytes).
    pitch: u32,
    /// Bytes of samples per row (the coded width).
    row: u32,
    rows: u32,
    bits: u32,
    /// Slot `i`: its CUDA mapping and its wgpu buffer. Dropped in [`Drop`] with the context current.
    slots: Vec<Slot>,
    /// Free slots and, for a slot given back, the queue submission after which the GPU no longer
    /// reads it.
    free: Mutex<Vec<(usize, Option<wgpu::SubmissionIndex>)>>,
    /// Keeps CUDA device 0's primary context (the NVDEC sessions' context) alive for the drop.
    context: Context,
    _cuda_library: libloading::Library,
}

/// CUDA device 0's retained primary context, only ever made current (from whichever thread drops
/// the pool).
struct Context(Device);

// SAFETY: the primary context is retained for the process and only pushed (`push_current`, which
// takes `&self`) and released through the driver, which allows that from any thread.
#[allow(unsafe_code)]
unsafe impl Send for Context {}
// SAFETY: as above; `push_current` does not mutate the handle.
#[allow(unsafe_code)]
unsafe impl Sync for Context {}

struct Slot {
    // field order is drop order: the mapping, the import, then the buffer (wgpu frees the memory)
    mapped: MappedBuffer,
    _external: External,
    buffer: wgpu::Buffer,
}

// SAFETY: a slot's CUDA handles (imported memory, its device address) are process-wide driver
// objects, usable from any thread with the context current; the pool makes it current for every
// CUDA call and the drop, and hands slots out exclusively (the free list), so no two threads write
// one slot at a time.
#[allow(unsafe_code)]
unsafe impl Send for Slot {}
// SAFETY: as above; shared access only reads the device address and the buffer handle.
#[allow(unsafe_code)]
unsafe impl Sync for Slot {}

impl SlotPool {
    /// Bytes one slot takes for a `coded` picture of `bits`: rows padded to wgpu's alignment.
    pub fn slot_bytes(coded: (u32, u32), bits: u32) -> Option<(u32, u64)> {
        let row = coded.0.checked_mul(if bits > 8 { 2 } else { 1 })?;
        let pitch = row.checked_next_multiple_of(ROW_ALIGNMENT)?;
        let bytes = u64::from(pitch).checked_mul(u64::from(coded.1) + u64::from(coded.1).div_ceil(2))?;
        Some((pitch, bytes))
    }

    /// Slots for `coded` pictures of `bits` on the shared compositor device, as many as fit in
    /// `budget` bytes (at least 2, at most 64). `Err` with the reason when interop cannot work
    /// here: no compositor device, another GPU than CUDA device 0, no exportable memory, an import
    /// that fails. The NVDEC context must be current.
    pub fn new(coded: (u32, u32), bits: u32, budget: u64) -> Result<Arc<Self>, String> {
        let (device, queue) = cfa4_gpu::shared_device().ok_or("the GPU compositor is not running on a hardware adapter")?;
        let (cuda, library) = Cuda::load()?;
        let target = cuda.devices()?.into_iter().next().ok_or("no CUDA device")?;
        if vulkan::device_uuid(&device) != Some(target.uuid) {
            return Err(format!("the GPU compositor is not on CUDA device 0 ({})", target.name));
        }
        if !matches!(bits, 8 | 10) || !coded.1.is_multiple_of(2) {
            return Err("only 8- and 10-bit 4:2:0 pictures of even height share GPU memory".into());
        }
        let (pitch, bytes) = Self::slot_bytes(coded, bits).ok_or("picture size overflows")?;
        let count = (budget / bytes.max(1)).clamp(2, 64) as usize;
        let context = Context(Device::new()?);
        let mut slots = Vec::with_capacity(count);
        for _ in 0..count {
            let exported = vulkan::export_buffer(&device, bytes)?;
            let external = cuda.import(exported.fd, exported.allocation)?;
            let mapped = external.mapped_buffer(bytes)?;
            slots.push(Slot { mapped, _external: external, buffer: exported.buffer });
        }
        log::info!("GPU interop: {count} picture slots of {bytes} bytes on {}", target.name);
        let free = Mutex::new((0..count).map(|i| (i, None)).collect());
        let row = coded.0 * if bits > 8 { 2 } else { 1 };
        Ok(Arc::new(Self { cuda, device, queue, pitch, row, rows: coded.1, bits, slots, free, context, _cuda_library: library }))
    }

    /// Whether the pool takes pictures of this size and depth.
    pub fn fits(&self, coded: (u32, u32), bits: u32) -> bool {
        Self::slot_bytes(coded, bits).is_some_and(|(p, _)| p == self.pitch) && coded.1 == self.rows && bits == self.bits
    }

    /// Copy the mapped NVDEC surface (`address`, `pitch`) into a free slot and hand it out as a
    /// frame in GPU memory; `None` when every slot is taken (or the GPU is still reading the one
    /// given back). The NVDEC context must be current; on `Err` the slot goes back.
    pub fn picture(self: &Arc<Self>, address: u64, pitch: u32, geometry: &Geometry) -> Result<Option<VideoFrame>, String> {
        let Some((index, after)) = self.free.lock().unwrap_or_else(PoisonError::into_inner).pop() else {
            return Ok(None);
        };
        let lease = Lease { pool: Arc::clone(self), index };
        if let Some(submission) = after {
            // the compositor's last reads of this slot must be done before CUDA overwrites it
            let waited = self.device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(Duration::from_secs(1)) });
            if let Err(e) = waited {
                log::warn!("GPU interop: a slot is still in use ({e})");
                return Ok(None);
            }
        }
        let slot = self.slots.get(index).ok_or("GPU interop slot index out of range")?;
        let width = self.row as usize;
        if width > pitch as usize {
            return Err("the NVDEC surface rows are narrower than the coded width".into());
        }
        let rows = self.rows as usize;
        let (src, dst) = (address, slot.mapped.address);
        let chroma_offset = |p: u32| u64::from(p) * u64::from(self.rows);
        self.cuda.copy_device(src, pitch as usize, dst, self.pitch as usize, width, rows)?;
        self.cuda.copy_device(src + chroma_offset(pitch), pitch as usize, dst + chroma_offset(self.pitch), self.pitch as usize, width, rows / 2)?;
        // device-to-device copies do not wait for the host: finish them before the GPU reads
        self.cuda.synchronize()?;
        let layout = SharedLayout { offset: 0, pitch: self.pitch, rows: self.rows, crop: geometry.crop, bits: self.bits };
        let lease: Arc<dyn std::any::Any + Send + Sync> = Arc::new(lease);
        let picture = SharedBiplanar::new(slot.buffer.clone(), self.device.clone(), self.queue.clone(), layout, geometry.color, geometry.par, Some(lease))
            .ok_or("the picture does not fit its slot")?;
        Ok(Some(picture.into_frame(cfa4_time::Tick::ZERO)))
    }

    /// Slots in all, and slots free right now.
    pub fn occupancy(&self) -> (usize, usize) {
        (self.slots.len(), self.free.lock().unwrap_or_else(PoisonError::into_inner).len())
    }
}

/// A slot handed out with a picture; given back (with the submission that orders it after the
/// GPU's reads) when the picture's last user drops it.
struct Lease {
    pool: Arc<SlotPool>,
    index: usize,
}

impl Drop for Lease {
    fn drop(&mut self) {
        // an empty submission completes after every submission before it, including the copies
        // that read this slot
        let after = self.pool.queue.submit(std::iter::empty());
        self.pool.free.lock().unwrap_or_else(PoisonError::into_inner).push((self.index, Some(after)));
    }
}

impl Drop for SlotPool {
    fn drop(&mut self) {
        // the CUDA mappings and imports go first, with the context current; wgpu frees the memory
        match self.context.0.push_current() {
            Ok(_current) => self.slots.clear(),
            Err(e) => {
                log::warn!("GPU interop: no CUDA context to release the slots ({e}); leaking them");
                std::mem::forget(std::mem::take(&mut self.slots));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_pad_rows_for_texture_copies() {
        assert_eq!(SlotPool::slot_bytes((1920, 1088), 8), Some((2048, 2048 * (1088 + 544))));
        assert_eq!(SlotPool::slot_bytes((3840, 2176), 10), Some((7680, 7680 * (2176 + 1088))));
        assert_eq!(SlotPool::slot_bytes((720, 576), 10), Some((1536, 1536 * (576 + 288))));
        assert_eq!(SlotPool::slot_bytes((u32::MAX, 2), 10), None);
    }
}
