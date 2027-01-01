// SPDX-License-Identifier: GPL-3.0-or-later
//! How many render workers to start, and where (KDN-14, slice S4 of
//! `CFA4-KDENLIVE-EXECUTION-PLAN-001` chapter 8C).
//!
//! A pure function of a resource [`Snapshot`] and what one worker needs: no hardware is read here,
//! so the choice is testable with a made-up snapshot. Rules:
//!
//! - **The smallest limit wins:** CPUs (the effective share, so cgroup quota and affinity count),
//!   free RAM, the caller's own cap, and [`MAX_WORKERS`]. A limit that is **unknown** counts as
//!   room for **one** worker, never as plenty (the same rule as the rest of the resource model).
//! - **Pressure:** memory or CPU stall at or above [`PRESSURE_HIGH_BP`] halves the count, never
//!   below one: a machine that is already stalling is not given more work.
//! - **GPU (no vendor is preferred, R5.3):** when the job can use a GPU, each GPU with enough free
//!   VRAM gets one worker, the one with the most free VRAM first; a GPU that drives a display is
//!   left out (ADR-0008). The other workers, and every worker when there is no usable GPU, run on
//!   the CPU: the CPU path is always there ([`Choice::gpu_fallback`] says it was used).
//! - **At least one worker** is always chosen: the render is never refused for lack of resources
//!   here (waiting for a lease is the manager's job, not this function's).

use crate::resources::Snapshot;
use crate::slice_run::MAX_WORKERS;

/// A memory or CPU stall share (basis points of time, `some avg10`) at which the count is halved.
pub const PRESSURE_HIGH_BP: u32 = 2500;

/// What one worker needs and how many the caller wants at most.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkerNeed {
    /// RAM one worker takes, in bytes (at least 1).
    pub ram_bytes: u64,
    /// CPU one worker takes, in thousandths of a CPU (at least 1).
    pub cpu_milli: u64,
    /// The job can use a GPU.
    pub gpu: bool,
    /// VRAM one GPU worker takes, in bytes.
    pub vram_bytes: u64,
    /// The most workers the caller wants (0 is read as 1).
    pub cap: usize,
}

impl Default for WorkerNeed {
    fn default() -> Self {
        Self { ram_bytes: 1 << 30, cpu_milli: 1000, gpu: false, vram_bytes: 0, cap: MAX_WORKERS }
    }
}

/// What limited the number of workers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    Cap,
    Cpu,
    Ram,
    Pressure,
    /// A figure needed to decide was not known, so one worker.
    Unknown,
}

/// One worker's place: a GPU render node, or `None` for the CPU.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Assignment {
    pub gpu_node: Option<String>,
}

/// The choice: one assignment per worker (never empty).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub workers: Vec<Assignment>,
    /// The limits that held the count where it is (the smallest ones).
    pub limited_by: Vec<Limit>,
    /// The job could use a GPU but at least one worker runs on the CPU for lack of a usable one.
    pub gpu_fallback: bool,
}

/// Choose the workers for `need` on the machine described by `snap`.
#[must_use]
pub fn choose_workers(snap: &Snapshot, need: &WorkerNeed) -> Choice {
    let cap = need.cap.clamp(1, MAX_WORKERS);
    let cpu_milli = need.cpu_milli.max(1);
    let ram = need.ram_bytes.max(1);
    let by_cpu = snap.nominal.cpus_effective_milli().map(|m| usize::try_from(m / cpu_milli).unwrap_or(usize::MAX));
    let by_ram = snap.ram_free_effective_bytes().map(|b| usize::try_from(b / ram).unwrap_or(usize::MAX));
    let mut limits: Vec<(Limit, usize)> = vec![(Limit::Cap, cap), (Limit::Cpu, by_cpu.unwrap_or(1)), (Limit::Ram, by_ram.unwrap_or(1))];
    let unknown = by_cpu.is_none() || by_ram.is_none();
    let mut n = limits.iter().map(|(_, v)| *v).min().unwrap_or(1).clamp(1, MAX_WORKERS);
    let high = |p: Option<crate::system::Pressure>| p.is_some_and(|p| p.some_avg10_bp >= PRESSURE_HIGH_BP);
    let stalled = high(snap.current.memory_pressure) || high(snap.current.cpu_pressure);
    if stalled {
        n = (n / 2).max(1);
        limits.push((Limit::Pressure, n));
    }
    let mut limited_by: Vec<Limit> = limits.iter().filter(|(_, v)| *v <= n).map(|(l, _)| *l).collect();
    if unknown {
        limited_by.push(Limit::Unknown);
    }
    // GPUs: most free VRAM first, display GPUs left out, enough VRAM for one worker
    let mut gpus: Vec<(&str, u64)> = Vec::new();
    if need.gpu {
        for g in &snap.nominal.gpus {
            if g.drives_display == Some(true) {
                continue;
            }
            let free = snap.vram_free_bytes(&g.node);
            if free.is_some_and(|f| f >= need.vram_bytes) {
                gpus.push((g.node.as_str(), free.unwrap_or(0)));
            }
        }
        gpus.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    }
    let on_gpu = gpus.len().min(n);
    let workers: Vec<Assignment> = (0..n).map(|i| Assignment { gpu_node: gpus.get(i).filter(|_| i < on_gpu).map(|(node, _)| (*node).to_string()) }).collect();
    let gpu_fallback = need.gpu && on_gpu < n;
    Choice { workers, limited_by, gpu_fallback }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::{Current, GpuCurrent, GpuNominal, Nominal};
    use crate::system::Pressure;
    use cfa4_route::Vendor;

    const GIB: u64 = 1 << 30;

    fn gpu(node: &str, vendor: Vendor, total_gib: u64, used_gib: u64, display: Option<bool>) -> (GpuNominal, GpuCurrent) {
        (
            GpuNominal {
                node: node.into(),
                vendor,
                driver: "x".into(),
                vram_total_bytes: Some(total_gib * GIB),
                drives_display: display,
                pci: None,
                pci_id: None,
            },
            GpuCurrent { node: node.into(), vram_used_bytes: Some(used_gib * GIB), busy_percent: None },
        )
    }

    fn machine(cpus: u32, free_gib: u64, gpus: Vec<(GpuNominal, GpuCurrent)>) -> Snapshot {
        let mut nominal = Nominal { ram_physical_bytes: Some(64 * GIB), cpus_online: Some(cpus), cpus_allowed: Some(cpus), ..Nominal::default() };
        let mut current = Current { ram_available_bytes: Some(free_gib * GIB), ..Current::default() };
        for (n, c) in gpus {
            nominal.gpus.push(n);
            current.gpus.push(c);
        }
        Snapshot { nominal, current, notes: Vec::new() }
    }

    fn need() -> WorkerNeed {
        WorkerNeed { ram_bytes: 2 * GIB, ..WorkerNeed::default() }
    }

    #[test]
    fn the_smallest_limit_wins() {
        let c = choose_workers(&machine(16, 6, vec![]), &need());
        assert_eq!(c.workers.len(), 3, "6 GiB free, 2 GiB each");
        assert!(c.limited_by.contains(&Limit::Ram));
        let c = choose_workers(&machine(2, 64, vec![]), &need());
        assert_eq!(c.workers.len(), 2);
        assert!(c.limited_by.contains(&Limit::Cpu));
        let c = choose_workers(&machine(32, 64, vec![]), &WorkerNeed { cap: 4, ..need() });
        assert_eq!(c.workers.len(), 4);
        assert!(c.limited_by.contains(&Limit::Cap));
    }

    #[test]
    fn an_unknown_figure_is_one_worker_never_plenty() {
        let mut s = machine(16, 64, vec![]);
        s.current.ram_available_bytes = None;
        let c = choose_workers(&s, &need());
        assert_eq!(c.workers.len(), 1);
        assert!(c.limited_by.contains(&Limit::Unknown));
        let c = choose_workers(&Snapshot::default(), &need());
        assert_eq!(c.workers.len(), 1);
    }

    #[test]
    fn pressure_halves_the_count_but_never_below_one() {
        let mut s = machine(16, 64, vec![]);
        s.current.memory_pressure = Some(Pressure { some_avg10_bp: PRESSURE_HIGH_BP, full_avg10_bp: 0 });
        let c = choose_workers(&s, &WorkerNeed { cap: 8, ..need() });
        assert_eq!(c.workers.len(), 4);
        assert!(c.limited_by.contains(&Limit::Pressure));
        let c = choose_workers(&s, &WorkerNeed { cap: 1, ..need() });
        assert_eq!(c.workers.len(), 1);
        s.current.memory_pressure = Some(Pressure { some_avg10_bp: PRESSURE_HIGH_BP - 1, full_avg10_bp: 0 });
        assert_eq!(choose_workers(&s, &WorkerNeed { cap: 8, ..need() }).workers.len(), 8);
    }

    #[test]
    fn gpus_get_one_worker_each_most_free_vram_first_any_vendor() {
        let s = machine(
            16,
            64,
            vec![
                gpu("renderD128", Vendor::Nvidia, 12, 10, Some(false)),
                gpu("renderD129", Vendor::Amd, 24, 2, Some(false)),
                gpu("renderD130", Vendor::Intel, 16, 0, Some(true)),
            ],
        );
        let c = choose_workers(&s, &WorkerNeed { gpu: true, vram_bytes: GIB, cap: 4, ..need() });
        let nodes: Vec<Option<&str>> = c.workers.iter().map(|w| w.gpu_node.as_deref()).collect();
        // the display GPU (D130) is left out; D129 has the most free VRAM
        assert_eq!(nodes, vec![Some("renderD129"), Some("renderD128"), None, None]);
        assert!(c.gpu_fallback, "two workers run on the CPU");
    }

    #[test]
    fn no_usable_gpu_means_cpu_workers_not_a_refusal() {
        let s = machine(8, 32, vec![gpu("renderD128", Vendor::Nvidia, 4, 4, Some(false))]);
        let c = choose_workers(&s, &WorkerNeed { gpu: true, vram_bytes: GIB, ..need() });
        assert!(!c.workers.is_empty());
        assert!(c.workers.iter().all(|w| w.gpu_node.is_none()));
        assert!(c.gpu_fallback);
        // a job that does not want a GPU is not a fallback
        assert!(!choose_workers(&s, &need()).gpu_fallback);
    }

    #[test]
    fn hostile_needs_do_not_panic() {
        let s = machine(4, 8, vec![]);
        let zero = WorkerNeed { ram_bytes: 0, cpu_milli: 0, gpu: true, vram_bytes: u64::MAX, cap: 0 };
        assert!(!choose_workers(&s, &zero).workers.is_empty());
        let huge = WorkerNeed { ram_bytes: u64::MAX, cpu_milli: u64::MAX, gpu: false, vram_bytes: 0, cap: usize::MAX };
        assert_eq!(choose_workers(&s, &huge).workers.len(), 1);
        let many = machine(100_000, 1 << 20, vec![]);
        assert_eq!(choose_workers(&many, &WorkerNeed { ram_bytes: 1, cpu_milli: 1, cap: usize::MAX, ..need() }).workers.len(), MAX_WORKERS);
    }
}
