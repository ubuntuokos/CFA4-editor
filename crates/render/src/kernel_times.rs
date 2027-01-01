//! Where the GPU backend leaves the run times of its compute kernels for `perf.stats`.
//!
//! Timing is off until something asks for the numbers, so rendering pays nothing by default. An
//! adapter without timestamp queries never records anything.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};

/// The runs of one kernel since timing was switched on.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct KernelTime {
    pub runs: u64,
    pub total_ms: f64,
}

static ENABLED: AtomicBool = AtomicBool::new(false);
static TIMES: Mutex<BTreeMap<&'static str, KernelTime>> = Mutex::new(BTreeMap::new());

pub fn enable() {
    ENABLED.store(true, Ordering::Relaxed);
}

pub fn enabled() -> bool {
    ENABLED.load(Ordering::Relaxed)
}

/// One run of `kernel` took `ms` on the GPU.
pub fn record(kernel: &'static str, ms: f64) {
    if !ms.is_finite() || ms < 0.0 {
        return;
    }
    let mut times = TIMES.lock().unwrap_or_else(PoisonError::into_inner);
    let entry = times.entry(kernel).or_default();
    entry.runs = entry.runs.saturating_add(1);
    entry.total_ms += ms;
}

pub fn snapshot() -> BTreeMap<&'static str, KernelTime> {
    TIMES.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_add_up_and_nonsense_is_dropped() {
        record("test-kernel", 1.5);
        record("test-kernel", 0.5);
        record("test-kernel", f64::NAN);
        record("test-kernel", -1.0);
        assert_eq!(snapshot().get("test-kernel"), Some(&KernelTime { runs: 2, total_ms: 2.0 }));
    }
}
