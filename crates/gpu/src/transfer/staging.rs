//! Host staging: GPU A → host memory → GPU B, chunk by chunk, each chunk read back from B and
//! compared before the next one starts. Host and staging memory is bounded by the chunk size,
//! whatever the request's size.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::time::Instant;

use super::{Control, GpuTransfer, TransferDevice, TransferError, TransferReport, TransferRequest};

/// The largest part moved at once.
pub const MAX_CHUNK_BYTES: u64 = 64 * 1024 * 1024;
const ALIGN: u64 = wgpu::COPY_BUFFER_ALIGNMENT;

pub struct HostStaging {
    source: Arc<TransferDevice>,
    destination: Arc<TransferDevice>,
    chunk: u64,
    /// Test hook: flip a byte of the next read-back.
    #[cfg(test)]
    pub(super) corrupt_next: std::sync::atomic::AtomicBool,
}

/// `[start, start + len)` rounded out to the copy alignment, inside a buffer of `size` bytes.
fn window(start: u64, len: u64, size: u64) -> Option<(u64, u64)> {
    let end = start.checked_add(len)?.checked_next_multiple_of(ALIGN)?;
    let begin = start - start % ALIGN;
    (end <= size).then_some((begin, end - begin))
}

impl HostStaging {
    pub fn new(source: Arc<TransferDevice>, destination: Arc<TransferDevice>) -> Self {
        Self::with_chunk_bytes(source, destination, MAX_CHUNK_BYTES)
    }

    /// Parts of at most `chunk` bytes, kept within [`MAX_CHUNK_BYTES`] and both devices' largest
    /// buffer.
    pub fn with_chunk_bytes(source: Arc<TransferDevice>, destination: Arc<TransferDevice>, chunk: u64) -> Self {
        let largest = source.device().limits().max_buffer_size.min(destination.device().limits().max_buffer_size);
        // room for the alignment bytes on both ends
        let chunk = chunk.min(MAX_CHUNK_BYTES).min(largest.saturating_sub(2 * ALIGN));
        let chunk = (chunk - chunk % ALIGN).max(ALIGN);
        Self {
            source,
            destination,
            chunk,
            #[cfg(test)]
            corrupt_next: Default::default(),
        }
    }

    fn validate(&self, r: &TransferRequest<'_>) -> Result<(), TransferError> {
        let bad = |why: &str| Err(TransferError::InvalidRequest(why.into()));
        if r.len == 0 {
            return bad("nothing to copy");
        }
        if window(r.src_offset, r.len, r.src.size()).is_none() {
            return bad("the source range is outside the buffer");
        }
        if window(r.dst_offset, r.len, r.dst.size()).is_none() {
            return bad("the destination range is outside the buffer");
        }
        if !r.src.usage().contains(wgpu::BufferUsages::COPY_SRC) {
            return bad("the source buffer lacks COPY_SRC");
        }
        if !r.dst.usage().contains(wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST) {
            return bad("the destination buffer lacks COPY_SRC | COPY_DST");
        }
        Ok(())
    }

    fn run(&self, r: &TransferRequest<'_>, control: &Control) -> Result<TransferReport, TransferError> {
        let started = Instant::now();
        let deadline = started.checked_add(control.timeout).ok_or_else(|| TransferError::InvalidRequest("the timeout is too long".into()))?;
        let stop = || {
            if control.cancelled() {
                Err(TransferError::Cancelled)
            } else if Instant::now() >= deadline {
                Err(TransferError::Timeout)
            } else {
                Ok(())
            }
        };
        let mut hash = blake3::Hasher::new();
        let (mut done, mut chunks) = (0u64, 0u64);
        while done < r.len {
            stop()?;
            let len = self.chunk.min(r.len - done);
            // cannot overflow: validate() checked offset + len against the buffers
            let (src_at, dst_at) = (r.src_offset + done, r.dst_offset + done);
            let outside = || TransferError::InvalidRequest("a range is outside its buffer".into());
            let (src_begin, src_size) = window(src_at, len, r.src.size()).ok_or_else(outside)?;
            let (dst_begin, dst_size) = window(dst_at, len, r.dst.size()).ok_or_else(outside)?;
            let skip = |at: u64, begin: u64| usize::try_from(at - begin).map_err(|_| outside());
            let (src_skip, dst_skip) = (skip(src_at, src_begin)?, skip(dst_at, dst_begin)?);
            let count = usize::try_from(len).map_err(|_| outside())?;
            let short = || TransferError::Backend("short read from the GPU".into());

            let read = read_back(&self.source, r.src, src_begin, src_size, deadline)?;
            let data = read.get(src_skip..).and_then(|s| s.get(..count)).ok_or_else(short)?;
            stop()?;

            // a destination window wider than the range keeps its surrounding bytes
            let merged;
            let sent: &[u8] = if dst_skip == 0 && dst_size == len {
                data
            } else {
                let mut around = read_back(&self.destination, r.dst, dst_begin, dst_size, deadline)?;
                around.get_mut(dst_skip..).and_then(|s| s.get_mut(..count)).ok_or_else(short)?.copy_from_slice(data);
                merged = around;
                &merged
            };
            self.destination.queue().write_buffer(r.dst, dst_begin, sent);
            self.destination.queue().submit([]);
            self.destination.check()?;

            #[cfg_attr(not(test), expect(unused_mut, reason = "the test hook changes it"))]
            let mut back = read_back(&self.destination, r.dst, dst_begin, dst_size, deadline)?;
            #[cfg(test)]
            if self.corrupt_next.swap(false, std::sync::atomic::Ordering::SeqCst)
                && let Some(byte) = back.get_mut(dst_skip)
            {
                *byte = !*byte;
            }
            if back != sent {
                let at = back.iter().zip(sent).position(|(a, b)| a != b).unwrap_or(back.len().min(sent.len()));
                return Err(TransferError::Integrity { offset: dst_begin.saturating_add(at as u64) });
            }
            hash.update(data);
            done += len;
            chunks += 1;
        }
        stop()?;
        Ok(TransferReport { path: self.path(), bytes: done, chunks, elapsed: started.elapsed(), digest: *hash.finalize().as_bytes() })
    }
}

/// `size` bytes of `buffer` from `offset` (both aligned), through a staging buffer that is freed
/// before this returns.
pub(crate) fn read_back(on: &TransferDevice, buffer: &wgpu::Buffer, offset: u64, size: u64, deadline: Instant) -> Result<Vec<u8>, TransferError> {
    let device = on.device();
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("cfa4 transfer staging"),
        size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let result = (|| {
        on.check()?;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("cfa4 transfer") });
        encoder.copy_buffer_to_buffer(buffer, offset, &staging, 0, size);
        let submission = on.queue().submit([encoder.finish()]);
        on.check()?;
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        let left = deadline.saturating_duration_since(Instant::now());
        match device.poll(wgpu::PollType::Wait { submission_index: Some(submission), timeout: Some(left) }) {
            Ok(_) => {}
            Err(wgpu::PollError::Timeout) => return Err(TransferError::Timeout),
            Err(e) => return Err(TransferError::Backend(format!("waiting for the GPU: {e}"))),
        }
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .map_err(|_| TransferError::Timeout)?
            .map_err(|e| TransferError::Backend(format!("mapping the staging buffer: {e}")))?;
        let mapped = slice.get_mapped_range().map_err(|e| TransferError::Backend(format!("reading the staging buffer: {e}")))?;
        let mut bytes = Vec::new();
        bytes.try_reserve_exact(mapped.len()).map_err(|e| TransferError::OutOfMemory(e.to_string()))?;
        bytes.extend_from_slice(&mapped);
        Ok(bytes)
    })();
    // also unmaps; nothing is left allocated after an error either
    staging.destroy();
    result
}

impl GpuTransfer for HostStaging {
    fn path(&self) -> &'static str {
        "host-staging"
    }

    fn copy(&self, request: &TransferRequest<'_>, control: &Control) -> Result<TransferReport, TransferError> {
        self.validate(request)?;
        // one lock order for any pair, so two opposite transfers cannot deadlock
        let (a, b) = (&self.source, &self.destination);
        let (first, second) = if Arc::as_ptr(a) <= Arc::as_ptr(b) { (a, b) } else { (b, a) };
        let _first = first.hold();
        let _second = (!Arc::ptr_eq(first, second)).then(|| second.hold());
        // faults left over from work outside a transfer are not this one's
        a.take_fault();
        b.take_fault();
        a.check()?;
        b.check()?;
        let result = catch_unwind(AssertUnwindSafe(|| self.run(request, control))).unwrap_or_else(|_| {
            a.exclude("a transfer panicked");
            b.exclude("a transfer panicked");
            Err(TransferError::Backend("the transfer panicked".into()))
        });
        // a fault the device reported explains the failure better than what followed from it
        match b.take_fault().or_else(|| a.take_fault()) {
            Some(fault) => Err(fault),
            None => result,
        }
    }
}
