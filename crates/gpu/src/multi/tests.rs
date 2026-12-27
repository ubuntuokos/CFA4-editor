//! On any Vulkan adapter (lavapipe included), with two devices of their own; they skip without
//! one. The test matrices hold small integers, so every product is exact in `f32`.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use super::*;
use crate::transfer::{Control, TransferDevice, vulkan_adapters};

fn pair() -> Option<(Arc<TransferDevice>, Arc<TransferDevice>)> {
    let adapters = vulkan_adapters();
    let Some(adapter) = adapters.first() else {
        eprintln!("SKIPPED: no Vulkan adapter");
        return None;
    };
    let open = || Arc::new(TransferDevice::open(adapter).expect("device"));
    Some((open(), open()))
}

/// Two ones in every row of the weights: values at most double per layer.
fn exact_job(n: u32, layers: u32) -> Job {
    let side = n as usize;
    let x = (0..side * side).map(|i| (i * 7 % 8) as f32).collect();
    let weights = (0..layers as usize)
        .map(|layer| {
            let mut w = vec![0.0f32; side * side];
            for row in 0..side {
                w[row * side + (row + layer) % side] += 1.0;
                w[row * side + (row * 3 + 1) % side] += 1.0;
            }
            w
        })
        .collect();
    Job::new(n, x, weights).expect("job")
}

/// The chain on the CPU, the oracle of the single-GPU run.
fn on_cpu(job: &Job) -> Vec<f32> {
    let n = job.n as usize;
    job.weights.iter().fold(job.x.clone(), |input, w| {
        let mut out = vec![0.0; n * n];
        for row in 0..n {
            for column in 0..n {
                out[row * n + column] = (0..n).map(|k| input[row * n + k] * w[k * n + column]).sum();
            }
        }
        out
    })
}

const BOTH: [Strategy; 2] = [Strategy::Split { primary_percent: 50 }, Strategy::Pipeline { first_layers: 1 }];

#[test]
fn shared_runs_equal_the_single_gpu_and_the_cpu() {
    let Some((a, b)) = pair() else { return };
    let control = Control::default();
    // uneven splits, more rows than one submission, a single row and a single layer
    for (n, layers) in [(1, 3), (7, 4), (33, 1), (131, 3), (64, MAX_LAYERS)] {
        let job = exact_job(n, layers);
        let reference = single(&job, &a, &control).expect("single").result;
        assert_eq!(reference, on_cpu(&job), "n {n}, k {layers}");
        for strategy in [
            Strategy::Split { primary_percent: 1 },
            Strategy::Split { primary_percent: 50 },
            Strategy::Split { primary_percent: 99 },
            Strategy::Pipeline { first_layers: 1 },
            Strategy::Pipeline { first_layers: (layers - 1).max(1) },
        ] {
            let outcome = run(&job, strategy, &a, &b, &control).expect("run");
            assert_eq!(outcome.result, reference, "n {n}, k {layers}, {strategy:?}");
            let alone = match strategy {
                Strategy::Split { .. } => n < 2,
                Strategy::Pipeline { .. } => layers < 2,
            };
            assert_eq!(outcome.devices, if alone { 1 } else { 2 }, "n {n}, k {layers}, {strategy:?}");
            assert_eq!(outcome.fallback.is_some(), alone);
        }
    }
}

#[test]
fn generated_jobs_agree_within_the_tolerance() {
    let Some((a, b)) = pair() else { return };
    let job = Job::generate(96, 4, 1).expect("job");
    let control = Control::default();
    let reference = single(&job, &a, &control).expect("single").result;
    assert!(reference.iter().all(|v| v.is_finite() && *v > 0.0));
    for strategy in BOTH {
        let outcome = run(&job, strategy, &a, &b, &control).expect("run");
        assert!(deviation(&reference, &outcome.result) <= TOLERANCE, "{strategy:?}");
    }
}

#[test]
fn hostile_requests_are_refused() {
    for (n, layers) in [(0, 1), (MAX_N + 1, 1), (u32::MAX, 1), (4, 0), (4, MAX_LAYERS + 1), (4, u32::MAX)] {
        assert!(matches!(Job::generate(n, layers, 0), Err(TransferError::InvalidRequest(_))), "{n} {layers}");
    }
    assert!(Job::new(4, vec![0.0; 15], vec![vec![0.0; 16]]).is_err());
    assert!(Job::new(4, vec![0.0; 16], vec![vec![0.0; 17]]).is_err());
    assert!(Job::new(4, vec![0.0; 16], Vec::new()).is_err());

    let Some((a, b)) = pair() else { return };
    let job = exact_job(8, 3);
    let control = Control::default();
    for strategy in [
        Strategy::Split { primary_percent: 0 },
        Strategy::Split { primary_percent: 100 },
        Strategy::Pipeline { first_layers: 0 },
        Strategy::Pipeline { first_layers: 3 },
        Strategy::Pipeline { first_layers: u32::MAX },
    ] {
        assert!(matches!(run(&job, strategy, &a, &b, &control), Err(TransferError::InvalidRequest(_))), "{strategy:?}");
    }
    assert!(matches!(run(&job, BOTH[0], &a, &a, &control), Err(TransferError::InvalidRequest(_))));
    let endless = Control { timeout: Duration::MAX, ..Control::default() };
    assert!(matches!(run(&job, BOTH[0], &a, &b, &endless), Err(TransferError::InvalidRequest(_))));
}

#[test]
fn cancel_and_timeout_stop_a_run_and_the_next_one_succeeds() {
    let Some((a, b)) = pair() else { return };
    let job = exact_job(16, 3);
    for strategy in BOTH {
        let cancelled = Control::default();
        cancelled.cancel.store(true, Ordering::SeqCst);
        assert_eq!(run(&job, strategy, &a, &b, &cancelled).unwrap_err(), TransferError::Cancelled);
        let late = Control { timeout: Duration::ZERO, ..Control::default() };
        assert_eq!(run(&job, strategy, &a, &b, &late).unwrap_err(), TransferError::Timeout);
        assert_eq!(run(&job, strategy, &a, &b, &Control::default()).expect("run").result, on_cpu(&job));
    }
}

#[test]
fn a_lost_secondary_falls_back_with_a_reason_and_a_lost_primary_ends_the_run() {
    let Some((a, b)) = pair() else { return };
    let job = exact_job(16, 3);
    b.exclude("test: gone");
    for strategy in BOTH {
        let outcome = run(&job, strategy, &a, &b, &Control::default()).expect("run");
        assert_eq!((outcome.devices, &outcome.result), (1, &on_cpu(&job)));
        assert!(outcome.fallback.expect("reason").contains("test: gone"));
        // the other way round the excluded device is the primary
        assert!(matches!(run(&job, strategy, &b, &a, &Control::default()), Err(TransferError::DeviceLost(_))));
    }
}

#[test]
fn a_spoiled_result_is_caught() {
    let good = vec![0.0, 1.0, 1000.0, -5.0];
    assert_eq!(deviation(&good, &good), 0.0);
    for (at, value) in [(0, 2e-5), (2, 1000.1), (3, 5.0), (1, f32::NAN), (1, f32::INFINITY)] {
        let mut bad = good.clone();
        bad[at] = value;
        assert!(deviation(&good, &bad) > TOLERANCE, "{at} {value}");
    }
    assert!(deviation(&good, &good[..3]) > TOLERANCE);
}
