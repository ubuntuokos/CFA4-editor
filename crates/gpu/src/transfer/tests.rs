//! On any Vulkan adapter (lavapipe included), with two devices of their own; they skip without
//! one.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::*;

fn pair() -> Option<(Arc<TransferDevice>, Arc<TransferDevice>)> {
    let adapters = vulkan_adapters();
    let Some(adapter) = adapters.first() else {
        eprintln!("SKIPPED: no Vulkan adapter");
        return None;
    };
    let open = || Arc::new(TransferDevice::open(adapter).expect("device"));
    Some((open(), open()))
}

fn buffer(on: &TransferDevice, data: &[u8]) -> wgpu::Buffer {
    let buffer = on.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("test"),
        size: data.len() as u64,
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    on.queue().write_buffer(&buffer, 0, data);
    on.queue().submit([]);
    buffer
}

fn contents(on: &TransferDevice, buffer: &wgpu::Buffer) -> Vec<u8> {
    let staging = on.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("test readback"),
        size: buffer.size(),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = on.device().create_command_encoder(&Default::default());
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, buffer.size());
    on.queue().submit([encoder.finish()]);
    let slice = staging.slice(..);
    slice.map_async(wgpu::MapMode::Read, |r| r.expect("map"));
    on.device().poll(wgpu::PollType::wait_indefinitely()).expect("poll");
    slice.get_mapped_range().expect("range").to_vec()
}

fn pattern(len: usize, seed: u32) -> Vec<u8> {
    (0..len as u32).map(|i| (i.wrapping_mul(31).wrapping_add(seed) % 251) as u8).collect()
}

fn request<'a>(src: &'a wgpu::Buffer, src_offset: u64, dst: &'a wgpu::Buffer, dst_offset: u64, len: u64) -> TransferRequest<'a> {
    TransferRequest { src, src_offset, dst, dst_offset, len }
}

/// Unaligned offsets and lengths, one below, at and above the chunk size, and several chunks:
/// the range arrives bit for bit and nothing around it changes.
#[test]
fn copies_are_bit_exact_and_touch_only_their_range() {
    let Some((a, b)) = pair() else { return };
    const CHUNK: u64 = 1024;
    let transfer = HostStaging::with_chunk_bytes(a.clone(), b.clone(), CHUNK);
    let (data, old) = (pattern(8192, 1), pattern(8192, 77));
    let src = buffer(&a, &data);
    for len in [1, 2, 3, 4, 5, CHUNK - 1, CHUNK, CHUNK + 1, 3 * CHUNK + 7] {
        for (from, to) in [(0, 0), (1, 0), (0, 3), (5, 2), (8, 8)] {
            let dst = buffer(&b, &old);
            let report = transfer.copy(&request(&src, from, &dst, to, len), &Control::default()).expect("copy");
            let (from, to, n) = (from as usize, to as usize, len as usize);
            let mut expected = old.clone();
            expected[to..to + n].copy_from_slice(&data[from..from + n]);
            assert_eq!(contents(&b, &dst), expected, "len {len}, from {from} to {to}");
            assert_eq!((report.bytes, report.chunks), (len, len.div_ceil(CHUNK)));
            assert_eq!(report.digest, *blake3::hash(&data[from..from + n]).as_bytes());
        }
    }
}

#[test]
fn hostile_requests_are_refused() {
    let Some((a, b)) = pair() else { return };
    let transfer = HostStaging::new(a.clone(), b.clone());
    let (src, dst) = (buffer(&a, &pattern(64, 1)), buffer(&b, &pattern(64, 2)));
    let copy = |r: &TransferRequest<'_>| transfer.copy(r, &Control::default());
    for (from, to, len) in [(0, 0, 0), (0, 0, 65), (64, 0, 1), (0, 61, 4), (u64::MAX, 0, 1), (0, u64::MAX, 1), (1, 0, u64::MAX)] {
        let result = copy(&request(&src, from, &dst, to, len));
        assert!(matches!(result, Err(TransferError::InvalidRequest(_))), "{from} {to} {len}: {result:?}");
    }
    let write_only =
        b.device().create_buffer(&wgpu::BufferDescriptor { label: None, size: 64, usage: wgpu::BufferUsages::COPY_DST, mapped_at_creation: false });
    assert!(matches!(copy(&request(&src, 0, &write_only, 0, 4)), Err(TransferError::InvalidRequest(_))));
    assert!(matches!(copy(&request(&write_only, 0, &dst, 0, 4)), Err(TransferError::InvalidRequest(_))));
    // a buffer of the wrong device is an error, not a panic, and the devices stay usable
    let foreign = copy(&request(&dst, 0, &src, 0, 16));
    assert!(foreign.is_err(), "{foreign:?}");
    copy(&request(&src, 0, &dst, 0, 64)).expect("still usable");
}

#[test]
fn cancel_and_timeout_stop_and_the_next_transfer_works() {
    let Some((a, b)) = pair() else { return };
    let transfer = HostStaging::new(a.clone(), b.clone());
    let (src, dst) = (buffer(&a, &pattern(4096, 3)), buffer(&b, &pattern(4096, 4)));
    let whole = request(&src, 0, &dst, 0, 4096);
    let cancelled = Control::default();
    cancelled.cancel.store(true, Ordering::SeqCst);
    assert_eq!(transfer.copy(&whole, &cancelled), Err(TransferError::Cancelled));
    let late = Control { timeout: Duration::ZERO, ..Control::default() };
    assert_eq!(transfer.copy(&whole, &late), Err(TransferError::Timeout));
    assert_eq!(contents(&b, &dst), pattern(4096, 4), "nothing was sent");
    transfer.copy(&whole, &Control::default()).expect("copy after them");
    assert_eq!(contents(&b, &dst), pattern(4096, 3));
}

#[test]
fn a_wrong_read_back_is_an_integrity_error() {
    let Some((a, b)) = pair() else { return };
    let transfer = HostStaging::new(a.clone(), b.clone());
    let (src, dst) = (buffer(&a, &pattern(256, 5)), buffer(&b, &pattern(256, 6)));
    transfer.corrupt_next.store(true, Ordering::SeqCst);
    let result = transfer.copy(&request(&src, 0, &dst, 8, 100), &Control::default());
    assert_eq!(result, Err(TransferError::Integrity { offset: 8 }));
}

/// Resident memory of this process in KiB.
fn resident_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.trim().trim_end_matches(" kB").parse().ok()
}

#[test]
fn a_thousand_transfers_do_not_grow_memory() {
    let Some((a, b)) = pair() else { return };
    let transfer = HostStaging::new(a.clone(), b.clone());
    const LEN: u64 = 1 << 20;
    let (src, dst) = (buffer(&a, &pattern(LEN as usize, 7)), buffer(&b, &pattern(LEN as usize, 8)));
    let run = |n: usize| {
        for _ in 0..n {
            transfer.copy(&request(&src, 0, &dst, 0, LEN), &Control::default()).expect("copy");
        }
    };
    run(100);
    let before = resident_kib();
    run(900);
    if let (Some(before), Some(after)) = (before, resident_kib()) {
        // 900 leaked staging buffers would be about 900 MiB; the rest of the test process
        // (tests run in parallel) stays far below this
        assert!(after.saturating_sub(before) < 300 * 1024, "resident memory grew from {before} to {after} KiB");
    }
}
