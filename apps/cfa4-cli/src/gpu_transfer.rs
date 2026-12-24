//! `cfa4-cli gpu-transfer-check` (CFA4-VRAMSHARE-001 WP-03a): move a known pattern between every
//! ordered pair of hardware GPUs through host memory and verify it bit for bit. Writes no file.

use std::sync::Arc;

use cfa4_gpu::export_renderer::is_software_rasterizer;
use cfa4_gpu::transfer::{Control, GpuTransfer, HostStaging, MAX_CHUNK_BYTES, TransferDevice, TransferRequest, vulkan_adapters};
use cfa4_platform::interop::dmabuf::{PROBE_BYTES, Verdict};
use serde_json::{Value, json};

/// Payload limits in MiB: free VRAM is not known on every driver, so the check stays small.
pub const DEFAULT_MIB: u64 = 64;
pub const MAX_MIB: u64 = 256;
pub const DEFAULT_REPEAT: u32 = 3;
pub const MAX_REPEAT: u32 = 100;

fn pattern(len: usize, seed: u32) -> Vec<u8> {
    let mut x = seed.wrapping_mul(0x9E37_79B9) | 1;
    let mut out = Vec::with_capacity(len);
    while out.len() < len {
        // xorshift32: every repeat differs, so a stale destination cannot pass
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        out.extend_from_slice(&x.to_le_bytes());
    }
    out.truncate(len);
    out
}

fn buffer(on: &TransferDevice, size: u64) -> wgpu::Buffer {
    on.device().create_buffer(&wgpu::BufferDescriptor {
        label: Some("cfa4 transfer check"),
        size,
        usage: wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// One direction: the report entry and whether every repeat was bit exact.
fn direction(from: &Arc<TransferDevice>, to: &Arc<TransferDevice>, bytes: u64, repeat: u32) -> (Value, bool) {
    let transfer = HostStaging::new(from.clone(), to.clone());
    let (src, dst) = (buffer(from, bytes), buffer(to, bytes));
    let mut runs = Vec::new();
    let mut ok = true;
    for n in 0..repeat {
        let data = pattern(usize::try_from(bytes).unwrap_or(0), n);
        from.queue().write_buffer(&src, 0, &data);
        from.queue().submit([]);
        let request = TransferRequest { src: &src, src_offset: 0, dst: &dst, dst_offset: 0, len: bytes };
        match transfer.copy(&request, &Control::default()) {
            // the digest of what was read on the source must be that of what was written there
            Ok(report) if report.digest == *blake3::hash(&data).as_bytes() => {
                runs.push(json!({"ok": true, "seconds": report.elapsed.as_secs_f64(), "chunks": report.chunks}));
            }
            Ok(_) => {
                ok = false;
                runs.push(json!({"ok": false, "error": "the source does not hold the pattern"}));
            }
            Err(e) => {
                ok = false;
                runs.push(json!({"ok": false, "error": e.to_string()}));
                break;
            }
        }
    }
    let name = |d: &TransferDevice| json!({"pci": d.ident().pci, "name": d.ident().name});
    (json!({"from": name(from), "to": name(to), "path": transfer.path(), "ok": ok, "runs": runs}), ok)
}

fn hardware_adapters() -> Vec<wgpu::Adapter> {
    vulkan_adapters()
        .into_iter()
        .filter(|a| {
            let info = a.get_info();
            !is_software_rasterizer(&info.name, info.device_type)
        })
        .collect()
}

/// WP-03b: the DMA-BUF probe between every ordered pair of hardware GPUs. The flag is whether
/// nothing went wrong: a driver that refuses is a finding, data that differs is a failure.
pub fn dmabuf_probe() -> (Value, bool) {
    let adapters = hardware_adapters();
    let directions = cfa4_platform::interop::dmabuf::probe(&adapters);
    let ok = directions.iter().all(|d| d.verdict != Verdict::Mismatch);
    let status = if !ok {
        "mismatch"
    } else if directions.is_empty() {
        "unavailable"
    } else if directions.iter().all(|d| d.verdict == Verdict::Supported) {
        "supported"
    } else {
        "unsupported"
    };
    let directions: Vec<Value> = directions
        .iter()
        .map(|d| {
            let steps: Vec<Value> = d.steps.iter().map(|s| json!({"name": s.name, "ok": s.ok, "detail": s.detail})).collect();
            json!({
                "from": {"pci": d.from.pci, "name": d.from.name},
                "to": {"pci": d.to.pci, "name": d.to.name},
                "supported": d.verdict == Verdict::Supported,
                "steps": steps,
            })
        })
        .collect();
    (json!({"status": status, "bytes": PROBE_BYTES, "directions": directions}), ok)
}

/// The report and whether nothing failed. Fewer than two hardware GPUs is "unavailable", which
/// is not a failure.
pub fn run(mib: u64, repeat: u32) -> (Value, bool) {
    let bytes = mib.clamp(1, MAX_MIB) * 1024 * 1024;
    let repeat = repeat.clamp(1, MAX_REPEAT);
    let adapters = hardware_adapters();
    let mut devices = Vec::new();
    let mut errors = Vec::new();
    for adapter in &adapters {
        match TransferDevice::open(adapter) {
            Ok(d) => devices.push(Arc::new(d)),
            Err(e) => errors.push(e.to_string()),
        }
    }
    let listed: Vec<Value> = devices.iter().map(|d| json!({"pci": d.ident().pci, "name": d.ident().name})).collect();
    let mut pairs = Vec::new();
    let mut ok = errors.is_empty();
    for (i, from) in devices.iter().enumerate() {
        for (j, to) in devices.iter().enumerate() {
            if i != j {
                let (entry, passed) = direction(from, to, bytes, repeat);
                ok &= passed;
                pairs.push(entry);
            }
        }
    }
    let status = if !ok {
        "failed"
    } else if pairs.is_empty() {
        "unavailable"
    } else {
        "ok"
    };
    let report = json!({
        "status": status,
        "bytes": bytes,
        "maxChunkBytes": MAX_CHUNK_BYTES,
        "repeat": repeat,
        "adapters": listed,
        "errors": errors,
        "pairs": pairs,
    });
    (report, ok)
}
