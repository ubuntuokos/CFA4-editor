//! CFA4-wide task and resource infrastructure, the Adaptive Capability System (ACS; layer L2,
//! no UI, no FFI, no `unsafe`).
//!
//! One crate for every resource-hungry CFA4 module (AI, render, proxies, codec conversion, Media
//! Intelligence), so none of them builds its own competing resource manager (ADR-0008, decision
//! 2026-11-07; `cfa4-ai-jobs` will be a client of it). It grows phase by phase
//! (`docs/ai/acs-adaptiv-eroforras.md`):
//!
//! - **ACS-1 (done): hardware discovery and runtime resource monitor.** [`sample`] reads the
//!   machine's **nominal** resources (RAM, CPUs, cgroup limits, every GPU's VRAM) and its
//!   **current** ones (free memory, swap, PSI pressure, VRAM in use) as separate types;
//!   [`class`] places the machine against the owner's floors (16 / 32 GB RAM, 12 GB VRAM for
//!   AI); [`Monitor`] turns samples into events and tells a spike from a sustained limit.
//! - **ACS-2 (done): resource availability manager.** [`Budget`] turns the nominal
//!   resources and the user's [`BudgetSettings`] into what heavy work may take at most (reserves for
//!   the desktop, display GPU left out); [`Manager::try_reserve`] grants a [`Request`] all at once or
//!   not at all, against the budget, the other reservations, the current load and the monitor's
//!   pressure levels, and tells [`Denied::NeverFits`] (pick another path) from [`Denied::Wait`].
//! - **ACS-3 (done): adaptive execution planner.** [`plan()`] takes a task's validated
//!   [`ExecutionPath`]s (SDK manifest v5 `paths`, resolved for the job) and decides: run the
//!   reference path, switch on its own only to a result-preserving (`automatic`) path, wait, or
//!   offer a result-changing path for the user's approval; "currently not executable" when none
//!   fits. Every path gets a time [`Estimate`] as a range with its confidence.
//! - **ACS-4 (here now): task queue and scheduler.** [`Queue`] holds the rules every store
//!   follows: states (SDK host report v2), order (class, user priority, age) with starvation
//!   protection, four [`StartMode`]s, leases that never restart a task from the beginning, version
//!   checks and missed starts. The PostgreSQL store (`tasks` schema, PG-2) applies the same
//!   operations in transactions and must pass the same tests.
//! - **AI-job display mapping (§5.4):** [`JobDisplayState`] names are display names for AI jobs.
//!   The authoritative AI-job state stays the AI-JOBS 1.6 machine (`queue::State`, run stages,
//!   `cfa4-approval`). [`display_ai_job`] maps those names; it is not a second state machine.
//!   Non-AI tasks keep the §5.4 lifecycle on the same queue states.
//!
//! - **KDN-14 S2a: slice runner.** [`run_slices`] runs the slices of a render on a bounded local
//!   pool, retries a failed slice from its own start, survives a panicking worker and gives the
//!   outputs back in slice order; the worker itself is a [`SliceWorker`] trait.
//!
//! GPU discovery is `cfa4-route`'s probe; the VRAM and display reading from sysfs is [`gpumem`]; this crate adds the system
//! side (`/proc`, cgroup v2, PSI) and the policy. Unknown numbers stay `None` everywhere: unknown
//! is never treated as free or as enough.

#![deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable)]

pub mod backend;
pub mod budget;
pub mod class;
pub mod gpumem;
pub mod history;
pub mod index;
pub mod journal;
pub mod ledger;
pub mod lifecycle;
pub mod manager;
pub mod monitor;
pub mod plan;
pub mod queue;
pub mod render;
pub mod render_workers;
pub mod resources;
pub mod schedule;
pub mod slice_run;
mod system;

pub use backend::QueueBackend;
pub use budget::{Budget, BudgetSettings, GpuBudget, GpuExcluded};
pub use class::{AiFloor, FloorReason, RamProfile, ai_floor, cpu_llm_floor, ram_profile};
pub use history::{HistoryCursor, HistoryEntry, HistoryPage, MAX_HISTORY, TaskHistory};
pub use index::{IndexJob, IndexStage};
pub use journal::{Note, TaskJournal};
pub use ledger::{GpuLedger, Ledger, LedgerGrant, PeerAccess, RamLedger, gpu_inventory_complete, ledger};
pub use lifecycle::{
    AiApproval, AiJobObservation, AiJobsName, AiRunStage, JobDisplayState, LicenseSubject, NEEDS_ACCEPTANCE, ResourceSituation, ai_jobs_name, display_ai_job,
    display_non_ai, is_sdk_capability_id, is_transitional_capability_alias, outer_layer_may_retry,
};
pub use manager::{Class, Denied, GpuRequest, Grant, Manager, Request, ReservationId, Resource, WaitReason};
pub use monitor::{Event, Level, Monitor, MonitorConfig, NominalChange, Signal};
pub use plan::{Assessment, Confidence, Decision, Estimate, ExecutionPath, Fit, Job, Metric, Outlook, OutlookSettings, Plan, Provider, Tolerance, plan};
pub use queue::{Actor, MissedStart, NewTask, Priority, Queue, QueueConfig, QueueError, QueueEvent, StartMode, State, Task, Transition, UtcMs};
pub use render::{RenderEvent, RenderEventKind, RenderFallback, RenderProgress, RenderState};
pub use render_workers::{Assignment, Choice, Limit, PRESSURE_HIGH_BP, WorkerNeed, choose_workers};
pub use resources::{Current, GpuCurrent, GpuNominal, Nominal, Snapshot, sample, sample_root};
pub use slice_run::{MAX_ATTEMPTS, MAX_JOBS, MAX_WORKERS, RunError, RunPolicy, RunReport, SliceJob, SliceOutput, SliceWorker, WorkerFailure, run_slices};
pub use system::Pressure;

#[cfg(test)]
mod slice_run_tests;
