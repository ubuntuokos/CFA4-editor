//! `cfa4-cli gpu-multi-check` (CFA4-VRAMSHARE-001 WP-04): run a chain of matrix products on each
//! hardware GPU alone, then shared between every ordered pair, and compare. Writes no file.

use std::sync::Arc;
use std::time::Duration;

use cfa4_gpu::export_renderer::is_software_rasterizer;
use cfa4_gpu::multi::{Job, Strategy, TOLERANCE, deviation, run as shared, single};
use cfa4_gpu::transfer::{Control, TransferDevice, vulkan_adapters};
use serde_json::{Value, json};

pub const DEFAULT_N: u32 = 1024;
pub const DEFAULT_LAYERS: u32 = 8;
pub const DEFAULT_REPEAT: u32 = 5;
pub const MAX_REPEAT: u32 = 100;
const TIMEOUT: Duration = Duration::from_secs(120);

pub struct Options {
    pub n: u32,
    pub layers: u32,
    pub repeat: u32,
    /// Two PCI addresses, the first primary in the first order; `None` takes every GPU.
    pub devices: Option<[String; 2]>,
}

fn name(d: &TransferDevice) -> Value {
    json!({"pci": d.ident().pci, "name": d.ident().name})
}

/// The single-GPU runs of one device: the report entry and its first result.
fn alone(job: &Job, on: &TransferDevice, repeat: u32, control: &Control) -> (Value, Option<Vec<f32>>) {
    let mut seconds = Vec::new();
    let mut first = None;
    for _ in 0..repeat {
        match single(job, on, control) {
            Ok(outcome) => {
                seconds.push(outcome.elapsed.as_secs_f64());
                first.get_or_insert(outcome.result);
            }
            Err(e) => return (json!({"device": name(on), "ok": false, "error": e.to_string()}), None),
        }
    }
    (json!({"device": name(on), "ok": true, "seconds": seconds}), first)
}

/// One ordered pair and strategy: the report entry and whether every repeat used both GPUs and
/// agreed with the primary's own result.
fn together(
    job: &Job,
    strategy: Strategy,
    primary: &Arc<TransferDevice>,
    secondary: &Arc<TransferDevice>,
    reference: &[f32],
    repeat: u32,
    control: &Control,
) -> (Value, bool) {
    let mut runs = Vec::new();
    let mut ok = true;
    for _ in 0..repeat {
        match shared(job, strategy, primary, secondary, control) {
            Ok(outcome) => {
                let worst = deviation(reference, &outcome.result);
                // a job that cannot be shared (one row or layer) is not a failure
                let unshareable =
                    matches!(strategy, Strategy::Split { .. }) && job.n() < 2 || matches!(strategy, Strategy::Pipeline { .. }) && job.layers() < 2;
                let good = worst <= TOLERANCE && (outcome.devices == 2 || unshareable);
                ok &= good;
                runs.push(json!({
                    "ok": good,
                    "devices": outcome.devices,
                    "fallback": outcome.fallback,
                    "seconds": outcome.elapsed.as_secs_f64(),
                    "transferSeconds": outcome.transfer.as_secs_f64(),
                    "deviation": worst.is_finite().then_some(worst),
                }));
            }
            Err(e) => {
                ok = false;
                runs.push(json!({"ok": false, "error": e.to_string()}));
                break;
            }
        }
    }
    (json!({"primary": name(primary), "secondary": name(secondary), "strategy": strategy.name(), "ok": ok, "runs": runs}), ok)
}

/// The report and whether nothing failed. Fewer than two hardware GPUs is "unavailable", which
/// is not a failure; an unknown `--devices` address is one.
pub fn run(options: &Options) -> (Value, bool) {
    let repeat = options.repeat.clamp(1, MAX_REPEAT);
    let job = match Job::generate(options.n, options.layers, 1) {
        Ok(job) => job,
        Err(e) => return (json!({"status": "failed", "errors": [e.to_string()]}), false),
    };
    let mut devices = Vec::new();
    let mut errors = Vec::new();
    for adapter in vulkan_adapters() {
        let info = adapter.get_info();
        if is_software_rasterizer(&info.name, info.device_type) {
            continue;
        }
        match TransferDevice::open(&adapter) {
            Ok(d) => devices.push(Arc::new(d)),
            Err(e) => errors.push(e.to_string()),
        }
    }
    if let Some(wanted) = &options.devices {
        let found: Vec<_> = wanted.iter().filter_map(|pci| devices.iter().find(|d| d.ident().pci.as_deref() == Some(pci.as_str())).cloned()).collect();
        if found.len() != wanted.len() {
            errors.push(format!("no GPU at one of the addresses {}", wanted.join(", ")));
        }
        devices = found;
    }
    let control = Control { timeout: TIMEOUT, ..Control::default() };
    let mut ok = errors.is_empty();
    let mut singles = Vec::new();
    let mut references = Vec::new();
    for device in &devices {
        let (entry, result) = alone(&job, device, repeat, &control);
        ok &= result.is_some();
        singles.push(entry);
        references.push(result);
    }
    let mut pairs = Vec::new();
    let strategies = [Strategy::Split { primary_percent: 50 }, Strategy::Pipeline { first_layers: (job.layers() / 2).max(1) }];
    for (i, (primary, reference)) in devices.iter().zip(&references).enumerate() {
        let Some(reference) = reference else { continue };
        for (j, secondary) in devices.iter().enumerate() {
            if i != j {
                for strategy in strategies {
                    let (entry, passed) = together(&job, strategy, primary, secondary, reference, repeat, &control);
                    ok &= passed;
                    pairs.push(entry);
                }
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
    // the paths this build does not take, and why
    let not_used = json!([
        {"path": "dma-buf", "reason": "no transfer code: the driver of the reference machine refused the import (plan chapter 21); gpu-transfer-check --dmabuf-probe asks again"},
        {"path": "cuda-nccl", "reason": "not part of this work package (decision D25)"},
        {"path": "vramshare", "reason": "no adapter (decision M1)"},
    ]);
    let report = json!({
        "status": status,
        "n": job.n(),
        "layers": job.layers(),
        "repeat": repeat,
        "tolerance": TOLERANCE,
        "transferPath": "host-staging",
        "notUsed": not_used,
        "errors": errors,
        "single": singles,
        "pairs": pairs,
    });
    (report, ok)
}
