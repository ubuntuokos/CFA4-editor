//! The engine's heavy background work as a client of the CFA4-wide task queue (ACS-6,
//! `docs/ai/acs-adaptiv-eroforras.md`).
//!
//! [`TaskHost`] keeps a [`cfa4_tasks::Queue`] and the resource [`Manager`] for this session. A
//! module asks [`TaskHost::admit`] before it starts heavy work: the task is submitted once, and
//! starts only when the queue's rules and the machine's budget allow it; otherwise it waits, and
//! the reasons are shown to the user. The module stays the owner of its own list and order (the
//! export queue keeps its user-ordered items, "the export job becomes a client, it is not
//! replaced"), and reports the end with [`TaskHost::end`], which releases the reservation.
//!
//! The media engine always works (VISION 2.4, CPU fallback), so a media task never becomes
//! unavailable here: [`TaskHost::fit`] clamps its request to the budget and asks for nothing it
//! cannot measure (no RAM when the free amount is unknown, no CPU when the CPU count is unknown).
//! It may wait for room, never forever for a number nobody can read. AI tasks plan with
//! `cfa4_tasks::plan` instead, where unknown is never enough.
//!
//! The queue lives in memory here: editing, playback and saving never depend on the database
//! (`docs/rules/never-crash.md` §0). The PostgreSQL store (`cfa4-store`, L5) is wired in by the application as a
//! write-behind [`TaskJournal`] ([`TaskHost::set_journal`]): every change of a task is handed to
//! it after the fact, and the engine never waits for it.

use std::sync::Arc;

use cfa4_tasks::budget::{Budget, BudgetSettings};
use cfa4_tasks::manager::{Class, Denied, Request, WaitReason};
use cfa4_tasks::queue::class_rank;
use cfa4_tasks::{
    Manager, MissedStart, Monitor, NewTask, Note, Priority, Queue, QueueBackend, QueueConfig, QueueEvent, Snapshot, StartMode, State, Task, TaskHistory,
    TaskJournal,
};
use cfa4_tasks::{Outlook, OutlookSettings};

/// Reads the machine's resources (tests install a fixed one).
pub type Sampler = Arc<dyn Fn() -> Snapshot + Send + Sync>;

/// The lease owner of every task this session runs.
pub const OWNER: &str = "cfa4-engine";
/// Resources are read again at most this often while tasks wait or run.
const SAMPLE_EVERY: std::time::Duration = std::time::Duration::from_secs(2);
/// Finished tasks are dropped from memory after this long.
const KEEP_FINISHED_MS: u64 = 60 * 60 * 1000;

/// Whether a task may start now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Admission {
    /// It holds its reservation: start the work, then call [`TaskHost::end`].
    Start,
    /// Not yet; the reasons as the user reads them.
    Wait(Vec<String>),
    /// It cannot be given resources at all (only after a broken restored state).
    Refused(String),
}

/// How a task's work ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Succeeded,
    Failed,
    Cancelled,
}

pub struct TaskHost {
    queue: Box<dyn QueueBackend>,
    manager: Manager,
    monitor: Monitor,
    snap: Snapshot,
    sampler: Sampler,
    settings: BudgetSettings,
    sampled: Option<web_time::Instant>,
    next: u64,
    /// What each task is, as the user knows it (the job's or the export's name).
    labels: std::collections::HashMap<String, String>,
    /// Why a failed task failed.
    errors: std::collections::HashMap<String, String>,
    /// The cards that hold a reservation, by render node: how to recognise each one, and in how
    /// many complete inventories in a row it was missing.
    watched_gpus: std::collections::HashMap<String, WatchedGpu>,
    /// The ended tasks of earlier sessions (`tasks.history`), injected by the application.
    history: Option<Arc<dyn TaskHistory>>,
    /// The durable WorkPlan runs (`workflow.*`), injected by the application.
    workflows: Option<Arc<dyn crate::workflow::WorkflowReader>>,
    /// Where changes are written behind, and what it was last told per task (version, state).
    journal: Option<Box<dyn TaskJournal>>,
    journaled: std::collections::HashMap<String, (u64, State)>,
}

/// What would happen to a task asked for now (ACS-5: the notice before it starts).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    /// "start", "wait" or "never".
    pub verdict: &'static str,
    /// Why it would wait or not run, as the user reads it.
    pub reasons: Vec<String>,
    /// Tasks that would go before it.
    pub ahead: usize,
    /// The time category (`Outlook::of`); `None` while the time is unknown.
    pub outlook: Option<Outlook>,
}

/// One GPU as the AI runtime's card list needs it (`ai_gpu`).
#[derive(Clone, Debug)]
pub(crate) struct AiCard {
    pub node: String,
    pub pci: Option<String>,
    pub vram_total_bytes: Option<u64>,
    /// The user turned it on for AI.
    pub switched_on: bool,
    pub amd: bool,
    /// It is in the central budget.
    pub budgeted: bool,
}

struct WatchedGpu {
    /// PCI address; `None` when it could not be read (then the render node identifies the card).
    pci: Option<String>,
    missing: u32,
}

/// Why a task on a card that is gone is cancelled.
pub const GPU_GONE: &str = "the GPU is not available";
/// A card has vanished once this many complete inventories in a row do not list it.
const GONE_AFTER: u32 = 2;

/// The reason CFA4 itself asked a task to stop, if it did.
fn cancel_reason(t: &Task) -> Option<&str> {
    t.log.iter().rev().find(|l| l.to == State::Cancelling && l.by == cfa4_tasks::Actor::Scheduler).map(|l| l.reason.as_str())
}

/// Longest label kept (labels come from file and sequence names).
const MAX_LABEL: usize = 200;
/// Longest error message kept in the task record.
const MAX_ERROR: usize = 500;

impl Default for TaskHost {
    fn default() -> Self {
        if cfg!(test) { Self::new(Arc::new(test_snapshot)) } else { Self::new(Arc::new(cfa4_tasks::sample)) }
    }
}

/// A roomy, fully known machine: engine tests never wait on the machine they run on.
fn test_snapshot() -> Snapshot {
    use cfa4_tasks::resources::{Current, Nominal};
    const GIB: u64 = 1 << 30;
    Snapshot {
        nominal: Nominal { ram_physical_bytes: Some(64 * GIB), cpus_online: Some(16), ..Nominal::default() },
        current: Current { ram_available_bytes: Some(60 * GIB), ..Current::default() },
        notes: vec![],
    }
}

fn now_ms() -> u64 {
    web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map_or(0, |d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
}

/// A task the scheduler paused because its start was missed: the user decides (run now, next
/// slot, cancel).
fn needs_decision(t: &cfa4_tasks::Task) -> bool {
    t.state == State::Paused && t.log.last().is_some_and(|l| l.by == cfa4_tasks::Actor::Scheduler && l.reason.starts_with("missed start"))
}

/// One wait reason in words.
pub fn describe(reason: &WaitReason) -> String {
    use cfa4_tasks::manager::Resource;
    let what = |r: &Resource| match r {
        Resource::Ram => "memory".to_owned(),
        Resource::Cpu => "processor".to_owned(),
        Resource::Gpu { node } | Resource::Vram { node } => format!("GPU memory{}", node.as_ref().map(|n| format!(" ({n})")).unwrap_or_default()),
    };
    match reason {
        WaitReason::Reserved { resource, .. } => format!("waiting for other CFA4 tasks to free {}", what(resource)),
        WaitReason::InUse { resource, .. } => format!("waiting: other programs are using the {}", what(resource)),
        WaitReason::Pressure { signal, .. } => format!("waiting: the system is under pressure ({signal:?})"),
        WaitReason::Unknown { resource } => format!("waiting: free {} cannot be read", what(resource)),
    }
}

impl TaskHost {
    pub fn new(sampler: Sampler) -> Self {
        Self::with_backend(sampler, Box::new(Queue::new(QueueConfig::default())))
    }

    /// A host over `queue` (the in-memory one by default; the application may pass another).
    pub fn with_backend(sampler: Sampler, queue: Box<dyn QueueBackend>) -> Self {
        TaskHost {
            queue,
            manager: Manager::default(),
            monitor: Monitor::default(),
            snap: Snapshot::default(),
            sampler,
            settings: BudgetSettings::default(),
            sampled: None,
            next: 0,
            labels: std::collections::HashMap::new(),
            errors: std::collections::HashMap::new(),
            watched_gpus: std::collections::HashMap::new(),
            history: None,
            workflows: None,
            journal: None,
            journaled: std::collections::HashMap::new(),
        }
    }

    /// Write every change of every task behind to `journal` from now on (the tasks that exist now
    /// are handed over first). A panic in the journal is caught and drops it: the queue goes on.
    pub fn set_journal(&mut self, journal: Box<dyn TaskJournal>) {
        self.journal = Some(journal);
        self.journaled.clear();
        self.sync_journal();
    }

    /// Where `tasks.history` reads from.
    pub fn set_history(&mut self, history: Arc<dyn TaskHistory>) {
        self.history = Some(history);
    }

    pub fn history(&self) -> Option<&dyn TaskHistory> {
        self.history.as_deref()
    }

    /// Where `workflow.list` and `workflow.get` read from.
    pub fn set_workflows(&mut self, workflows: Arc<dyn crate::workflow::WorkflowReader>) {
        self.workflows = Some(workflows);
    }

    pub fn workflows(&self) -> Option<&dyn crate::workflow::WorkflowReader> {
        self.workflows.as_deref()
    }

    /// Hand the journal the tasks that changed since it was last told.
    fn sync_journal(&mut self) {
        let Some(journal) = self.journal.as_mut() else { return };
        let tasks = match self.queue.tasks() {
            Ok(t) => t,
            Err(e) => {
                log::warn!("task queue unreadable, journal skipped: {e:?}");
                return;
            }
        };
        self.journaled.retain(|id, _| tasks.iter().any(|t| &t.id == id));
        let mut broken = false;
        for t in &tasks {
            let now = (t.version, t.state);
            if self.journaled.get(&t.id) == Some(&now) {
                continue;
            }
            self.journaled.insert(t.id.clone(), now);
            let note = Note { label: self.labels.get(&t.id).map(String::as_str), error: self.errors.get(&t.id).map(String::as_str) };
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| journal.record(t, note))).is_err() {
                broken = true;
                break;
            }
        }
        if broken {
            log::warn!("task journal failed: it is switched off for this session");
            self.journal = None;
        }
    }

    /// A new task id under `prefix` (unique in this session).
    pub fn new_id(&mut self, prefix: &str) -> String {
        self.next = self.next.saturating_add(1);
        format!("{prefix}-{}", self.next)
    }

    fn refresh(&mut self, force: bool) {
        if !force && self.sampled.is_some_and(|t| t.elapsed() < SAMPLE_EVERY) {
            return;
        }
        self.snap = (self.sampler)();
        self.manager.set_budget(Budget::new(&self.snap.nominal, &self.settings));
        self.monitor.observe(&self.snap);
        self.manager.observe_sample();
        self.sampled = Some(web_time::Instant::now());
        self.watch_gpus();
    }

    /// Ask the running tasks of a vanished card to stop. A card the user turned off is still in
    /// the inventory, and an inventory that was not fully read cancels nothing. The reservation is
    /// released when the task's work ends, as for any cancel; nothing is moved or restarted.
    fn watch_gpus(&mut self) {
        let complete = cfa4_tasks::gpu_inventory_complete(&self.snap);
        let nodes = self.manager.reserved_gpu_nodes();
        self.watched_gpus.retain(|node, _| nodes.contains(node));
        let mut gone = Vec::new();
        for node in nodes {
            let listed = self.snap.nominal.gpus.iter().find(|g| g.node == node);
            let watched = self.watched_gpus.entry(node.clone()).or_insert_with(|| WatchedGpu { pci: listed.and_then(|g| g.pci.clone()), missing: 0 });
            let present = match &watched.pci {
                Some(pci) => self.snap.nominal.gpus.iter().any(|g| g.pci.as_ref() == Some(pci)),
                None => listed.is_some(),
            };
            watched.missing = if present || !complete { 0 } else { watched.missing.saturating_add(1) };
            if watched.missing >= GONE_AFTER {
                gone.extend(self.manager.vram_grants(&node).map(|(id, ..)| id));
            }
        }
        if gone.is_empty() {
            return;
        }
        let now = now_ms();
        for t in self.all() {
            if t.state == State::Running
                && t.reservation.is_some_and(|r| gone.contains(&r))
                && let Err(e) = self.queue.cancel_as(&t.id, t.version, now, cfa4_tasks::Actor::Scheduler, GPU_GONE)
            {
                log::warn!("task {}: could not be cancelled after its GPU vanished: {e:?}", t.id);
            }
        }
        self.sync_journal();
    }

    /// Each card's memory and reservations (`tasks.gpuMemory`, CFA4-VRAMSHARE-001 WP-05). It only
    /// reads; a number nobody can read is `null`.
    pub fn gpu_memory(&mut self) -> serde_json::Value {
        self.refresh(false);
        serde_json::to_value(cfa4_tasks::ledger(&self.manager, &self.snap, &self.monitor)).unwrap_or_else(|e| {
            log::warn!("GPU memory ledger could not be written: {e}");
            serde_json::Value::Null
        })
    }

    /// Every GPU of the machine, and whether the inventory was fully read.
    pub(crate) fn ai_cards(&mut self) -> (bool, Vec<AiCard>) {
        self.refresh(false);
        let budget = self.manager.budget();
        let cards = self
            .snap
            .nominal
            .gpus
            .iter()
            .map(|g| AiCard {
                node: g.node.clone(),
                pci: g.pci.clone(),
                vram_total_bytes: g.vram_total_bytes,
                switched_on: g.ai_key().and_then(|k| self.settings.ai_gpus.get(&k).copied()) == Some(true),
                amd: g.vendor == cfa4_route::Vendor::Amd,
                budgeted: budget.gpu(&g.node).is_some(),
            })
            .collect();
        (cfa4_tasks::gpu_inventory_complete(&self.snap), cards)
    }

    /// The VRAM ledger, read now.
    pub(crate) fn gpu_ledger(&mut self) -> cfa4_tasks::Ledger {
        self.refresh(true);
        cfa4_tasks::ledger(&self.manager, &self.snap, &self.monitor)
    }

    /// Submit `id` to start at `at` (UTC ms) with nothing to reserve: a trigger for work that
    /// starts at a time (the export queue's scheduled start). `missed` says what happens when the
    /// time passed while CFA4 could not start it (the computer slept); `time_zone` (IANA) keeps
    /// the next slot at the same local time.
    pub fn schedule(&mut self, id: &str, at: u64, time_zone: Option<String>, missed: MissedStart) -> Result<(), String> {
        let new = NewTask {
            id: id.to_owned(),
            request: Request { class: Class::FinalRender, ram_bytes: 0, cpu_milli: 0, gpu: None },
            priority: Priority::Normal,
            start: StartMode::At { at },
            missed,
            resumable: false,
            time_zone,
        };
        let r = self.queue.submit(new, now_ms()).map(|_| ()).map_err(|e| format!("{e:?}"));
        self.sync_journal();
        r
    }

    /// Whether `id` waits for the user's decision after a missed start.
    pub fn needs_decision(&self, id: &str) -> bool {
        self.get(id).as_ref().is_some_and(needs_decision)
    }

    /// The user's decision on a task that has not started (ACS-5): `run_now`, `next_slot` (the
    /// same local time on the next day it is still ahead) or `cancel`. Returns the new state.
    pub fn decide(&mut self, id: &str, action: &str) -> Result<State, String> {
        let now = now_ms();
        let t = self.get(id).ok_or_else(|| format!("no task `{id}`"))?;
        let (state, version, at, zone) = (t.state, t.version, t.start.at(), t.time_zone.clone());
        if !matches!(state, State::Scheduled | State::Paused | State::Queued | State::Waiting) {
            return Err(format!("task `{id}` has already started or ended ({state:?})"));
        }
        let r = match action {
            "cancel" => self.queue.cancel(id, version, now).map(|_| ()),
            "runNow" => match state {
                State::Paused => self.queue.resume(id, version, now),
                State::Scheduled => self.queue.reschedule(id, version, now, now),
                _ => Ok(()), // already waiting for its turn
            },
            "nextSlot" => {
                let Some(at) = at else { return Err(format!("task `{id}` has no start time")) };
                let next = cfa4_tasks::schedule::next_slot(at, zone.as_deref().unwrap_or("UTC"), now).map_err(|e| format!("{e:?}"))?;
                self.queue.reschedule(id, version, next, now)
            }
            other => return Err(format!("unknown decision `{other}` (runNow, nextSlot, cancel)")),
        };
        r.map_err(|e| format!("{e:?}"))?;
        self.tick();
        self.get(id).map(|t| t.state).ok_or_else(|| format!("task `{id}` was dropped"))
    }

    /// The user moves `id` (at `version`) within its class before it starts (`low`, `normal`,
    /// `high`), then runs a scheduler step.
    pub fn set_priority(&mut self, id: &str, version: u64, priority: &str) -> Result<(), String> {
        let priority = match priority {
            "low" => Priority::Low,
            "normal" => Priority::Normal,
            "high" => Priority::High,
            other => return Err(format!("unknown priority `{other}` (low, normal, high)")),
        };
        self.queue.set_priority(id, version, priority).map_err(|e| format!("{e:?}"))?;
        self.tick();
        Ok(())
    }

    /// What is free and what CFA4 holds, for the Task Manager's header (`tasks.resources`). It
    /// reads the sample the queue itself uses (at most one every [`SAMPLE_EVERY`]); a number
    /// nobody can read is `null`, never 0.
    pub fn resources(&mut self) -> serde_json::Value {
        self.refresh(false);
        let budget = self.manager.budget();
        let gpus: Vec<serde_json::Value> = self
            .snap
            .nominal
            .gpus
            .iter()
            .map(|g| {
                serde_json::json!({
                    "node": g.node,
                    "vramTotalBytes": g.vram_total_bytes,
                    "vramFreeBytes": self.snap.vram_free_bytes(&g.node),
                    "vramReservedBytes": self.manager.reserved_vram_bytes(&g.node),
                })
            })
            .collect();
        serde_json::json!({
            "ramFreeBytes": self.snap.ram_free_effective_bytes(),
            "ramReservedBytes": self.manager.reserved_ram_bytes(),
            "cpuBudgetMilli": budget.cpu_milli,
            "cpuReservedMilli": self.manager.reserved_cpu_milli(),
            "gpus": gpus,
        })
    }

    /// Name task `id` for the user (shown by `tasks.list`).
    pub fn set_label(&mut self, id: &str, label: &str) {
        let label: String = label.chars().take(MAX_LABEL).collect();
        if self.labels.get(id) != Some(&label) {
            self.labels.insert(id.to_owned(), label);
            // the record must name it even if the process dies before its next change
            self.journaled.remove(id);
            self.sync_journal();
        }
    }

    /// Would a media task asking for `ram_bytes` and `cpu_milli` start now? Nothing is submitted or
    /// reserved: this is the notice before the user starts it (`tasks.check`).
    pub fn preview(&mut self, class: Class, ram_bytes: u64, cpu_milli: u64, settings: &OutlookSettings) -> Preview {
        self.refresh(false);
        let request = self.fit(class, ram_bytes, cpu_milli);
        // a new task has normal priority: a lowered one of its class does not go before it
        let ahead = self
            .all()
            .iter()
            .filter(|t| {
                let rank = class_rank(t.request.class);
                matches!(t.state, State::Queued | State::Waiting) && (rank < class_rank(class) || (rank == class_rank(class) && t.priority >= Priority::Normal))
            })
            .count();
        // no media task has a time estimate: only "not executable" can be said about one
        let outlook = |available| Outlook::of(available, None, settings);
        let queued = |ahead: usize| if ahead == 1 { "1 task is ahead in the queue".to_owned() } else { format!("{ahead} tasks are ahead in the queue") };
        match self.manager.check(&request, &self.snap, &self.monitor) {
            Ok(_) if ahead == 0 => Preview { verdict: "start", reasons: Vec::new(), ahead, outlook: outlook(true) },
            Ok(_) => Preview { verdict: "wait", reasons: vec![queued(ahead)], ahead, outlook: outlook(true) },
            Err(Denied::Wait { reasons }) => {
                let mut reasons: Vec<String> = reasons.iter().map(describe).collect();
                if ahead > 0 {
                    reasons.push(queued(ahead));
                }
                Preview { verdict: "wait", reasons, ahead, outlook: outlook(true) }
            }
            Err(Denied::NeverFits { resource, .. }) => {
                Preview { verdict: "never", reasons: vec![format!("not enough {resource:?} on this machine")], ahead, outlook: outlook(false) }
            }
            Err(Denied::IdsExhausted) => Preview { verdict: "never", reasons: vec!["no reservation can be granted".into()], ahead, outlook: outlook(false) },
        }
    }

    /// What a media task may ask for: `ram_bytes` and `cpu_milli` clamped to the budget, and
    /// nothing for a resource whose amount cannot be read (see the module notes).
    pub fn fit(&mut self, class: Class, ram_bytes: u64, cpu_milli: u64) -> Request {
        if self.sampled.is_none() {
            self.refresh(true);
        }
        let budget = self.manager.budget();
        let ram = match (budget.ram_bytes, self.snap.ram_free_effective_bytes()) {
            (Some(b), Some(_)) => ram_bytes.min(b),
            _ => 0,
        };
        let cpu = budget.cpu_milli.map_or(0, |b| cpu_milli.min(b));
        Request { class, ram_bytes: ram, cpu_milli: cpu, gpu: None }
    }

    /// Submit `id` once (with `request`), run a scheduler step, and say whether it may start.
    pub fn admit(&mut self, id: &str, request: impl FnOnce(&mut Self) -> Request) -> Admission {
        self.admit_with(id, Priority::Normal, request)
    }

    /// [`TaskHost::admit`] at another priority than normal.
    pub fn admit_with(&mut self, id: &str, priority: Priority, request: impl FnOnce(&mut Self) -> Request) -> Admission {
        if self.get(id).is_none() {
            let request = request(self);
            let new = NewTask { id: id.to_owned(), request, priority, start: StartMode::Now, missed: MissedStart::RunLate, resumable: false, time_zone: None };
            if let Err(e) = self.queue.submit(new, now_ms()) {
                return Admission::Refused(format!("{e:?}"));
            }
        }
        self.tick();
        match self.get(id) {
            Some(t) if t.state == State::Running => Admission::Start,
            Some(t) if t.state == State::Blocked => Admission::Refused(match &t.blocked_by {
                Some(Denied::NeverFits { resource, .. }) => format!("not enough {resource:?} on this machine"),
                Some(d) => format!("{d:?}"),
                None => "no resources".into(),
            }),
            Some(t) => Admission::Wait(t.wait_reasons.iter().map(describe).collect()),
            None => Admission::Refused("the task was dropped".into()),
        }
    }

    /// Renew the leases of the running tasks and run one scheduler step.
    pub fn tick(&mut self) -> Vec<QueueEvent> {
        let events = self.step();
        self.sync_journal();
        events
    }

    fn step(&mut self) -> Vec<QueueEvent> {
        let busy = self.all().iter().any(|t| matches!(t.state, State::Scheduled | State::Queued | State::Waiting | State::Running | State::Cancelling));
        if !busy {
            return Vec::new();
        }
        self.refresh(false);
        let now = now_ms();
        // this process runs them: its leases lapse only when it stops
        let running: Vec<String> = self.all().iter().filter(|t| t.state == State::Running).map(|t| t.id.clone()).collect();
        for id in running {
            let _ = self.queue.renew(&id, OWNER, now);
        }
        let events = match self.queue.tick(now, OWNER, &mut self.manager, &self.snap, &self.monitor) {
            Ok(events) => events,
            Err(e) => {
                log::warn!("task queue step failed: {e:?}");
                Vec::new()
            }
        };
        let _ = self.queue.prune(now.saturating_sub(KEEP_FINISHED_MS));
        let present: std::collections::HashSet<String> = self.all().into_iter().map(|t| t.id).collect();
        self.labels.retain(|id, _| present.contains(id));
        self.errors.retain(|id, _| present.contains(id));
        events
    }

    /// [`TaskHost::end`] for failed work, keeping `error` in the task record.
    pub fn fail(&mut self, id: &str, error: &str) {
        if self.get(id).is_some_and(|t| !t.state.is_terminal()) {
            self.errors.insert(id.to_owned(), error.chars().take(MAX_ERROR).collect());
        }
        self.end(id, Outcome::Failed);
    }

    /// The work of `id` ended: release its resources. Unknown ids are ignored.
    pub fn end(&mut self, id: &str, outcome: Outcome) {
        let now = now_ms();
        let Some(t) = self.get(id) else { return };
        let (state, version) = (t.state, t.version);
        let r = match (state, outcome) {
            (State::Running, Outcome::Succeeded) => self.queue.finish(id, OWNER, State::Succeeded, now, "done", &mut self.manager),
            (State::Running, Outcome::Failed) => self.queue.finish(id, OWNER, State::Failed, now, "failed", &mut self.manager),
            (State::Running, Outcome::Cancelled) => self.queue.cancel(id, version, now).and_then(|_| self.queue.cancelled(id, OWNER, now, &mut self.manager)),
            (State::Cancelling, _) => self.queue.cancelled(id, OWNER, now, &mut self.manager),
            (s, _) if s.is_terminal() => Ok(()),
            // not started yet: it will not run
            _ => self.queue.cancel(id, version, now).map(|_| ()),
        };
        if let Err(e) = r {
            log::warn!("task {id}: could not record its end: {e:?}");
        }
        self.sync_journal();
    }

    /// Withdraw every task under `prefix` that has not started, except `keep`.
    pub fn withdraw(&mut self, prefix: &str, keep: Option<&str>) {
        let ids: Vec<String> = self
            .all()
            .iter()
            .filter(|t| {
                t.id.starts_with(prefix)
                    && Some(t.id.as_str()) != keep
                    && matches!(t.state, State::Queued | State::Waiting | State::Blocked | State::Scheduled | State::Paused)
            })
            .map(|t| t.id.clone())
            .collect();
        for id in ids {
            self.end(&id, Outcome::Cancelled);
        }
    }

    pub fn state(&self, id: &str) -> Option<State> {
        self.get(id).map(|t| t.state)
    }

    /// Reservations held now.
    pub fn held(&self) -> usize {
        self.manager.held_count()
    }

    /// Every task the queue holds now (empty, with a warning, when the backend is unreachable).
    pub fn tasks(&self) -> Vec<Task> {
        self.all()
    }

    /// One task by id.
    pub fn task(&self, id: &str) -> Option<Task> {
        self.get(id)
    }

    fn all(&self) -> Vec<Task> {
        self.queue.tasks().unwrap_or_else(|e| {
            log::warn!("task queue unreadable: {e:?}");
            Vec::new()
        })
    }

    fn get(&self, id: &str) -> Option<Task> {
        self.queue.get(id).unwrap_or_else(|e| {
            log::warn!("task queue unreadable: {e:?}");
            None
        })
    }

    /// The tasks, their states and wait reasons, for `tasks.list`.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::Value::Array(
            self.all()
                .iter()
                .map(|t| {
                    let started = t.log.iter().rev().find(|l| l.to == State::Running).map(|l| l.at);
                    let ended = t.log.iter().rev().find(|l| l.to.is_terminal()).map(|l| l.at);
                    serde_json::json!({
                        "id": t.id,
                        "label": self.labels.get(&t.id),
                        "state": t.state,
                        "class": t.request.class,
                        "priority": t.priority,
                        "version": t.version,
                        "ramBytes": t.request.ram_bytes,
                        "cpuMilli": t.request.cpu_milli,
                        "submittedAt": t.submitted_at,
                        "startedAt": started,
                        "endedAt": ended,
                        "waitingFor": t.wait_reasons.iter().map(describe).collect::<Vec<_>>(),
                        "startAt": t.start.at(),
                        "timeZone": t.time_zone,
                        "ifMissed": t.missed,
                        "cancelReason": cancel_reason(t),
                        "needsDecision": needs_decision(t),
                        "decisions": if needs_decision(t) { serde_json::json!(["runNow", "nextSlot", "cancel"]) } else { serde_json::json!([]) },
                    })
                })
                .collect(),
        )
    }

    /// Read the resources again at the next step (after the machine or its settings changed).
    pub fn resample(&mut self) {
        self.sampled = None;
    }

    /// The budget's settings (Preferences ▸ Resources, later); applied at the next sample.
    pub fn set_settings(&mut self, settings: BudgetSettings) {
        self.settings = settings;
        self.sampled = None;
    }

    /// Read the machine with `sampler` from now on (the application installs one that also reads
    /// NVIDIA's VRAM, which lives above this layer).
    pub fn set_sampler(&mut self, sampler: Sampler) {
        self.sampler = sampler;
        self.sampled = None;
    }

    /// The user's per-card AI switches (`hardware.aiGpus`). Running tasks keep their reservation;
    /// new ones are planned with the new switches.
    pub fn set_ai_gpus(&mut self, ai_gpus: &std::collections::BTreeMap<String, bool>) {
        if self.settings.ai_gpus != *ai_gpus {
            self.set_settings(BudgetSettings { ai_gpus: ai_gpus.clone(), ..self.settings.clone() });
        }
    }

    pub fn settings(&self) -> &BudgetSettings {
        &self.settings
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1 << 30;

    fn host_with(ram_available: Option<u64>) -> TaskHost {
        use cfa4_tasks::resources::{Current, Nominal};
        TaskHost::new(Arc::new(move || Snapshot {
            nominal: Nominal { ram_physical_bytes: Some(16 * GIB), cpus_online: Some(8), ..Nominal::default() },
            current: Current { ram_available_bytes: ram_available, ..Current::default() },
            notes: vec![],
        }))
    }

    #[test]
    fn a_task_waits_for_room_and_starts_when_the_other_ends() {
        let mut h = host_with(Some(14 * GIB));
        let big = |h: &mut TaskHost| h.fit(Class::FinalRender, 10 * GIB, 4000);
        assert_eq!(h.admit("export-1", big), Admission::Start);
        let second = h.admit("export-2", big);
        assert!(matches!(&second, Admission::Wait(r) if r.iter().any(|r| r.contains("memory"))), "{second:?}");
        assert_eq!(h.held(), 1);
        h.end("export-1", Outcome::Succeeded);
        assert_eq!(h.held(), 0);
        assert_eq!(h.admit("export-2", big), Admission::Start);
        h.end("export-2", Outcome::Cancelled);
        assert_eq!((h.state("export-2"), h.held()), (Some(State::Cancelled), 0));
    }

    #[test]
    fn media_work_never_waits_on_a_number_nobody_can_read() {
        // free RAM unreadable, and a request larger than the whole budget: clamped, not refused
        let mut h = host_with(None);
        let r = h.fit(Class::FinalRender, 999 * GIB, 999_000);
        assert_eq!((r.ram_bytes, r.cpu_milli), (0, 7000));
        assert_eq!(h.admit("export-1", |_| r), Admission::Start);
        let mut unknown = TaskHost::new(Arc::new(Snapshot::default));
        let r = unknown.fit(Class::FinalRender, GIB, 1000);
        assert_eq!((r.ram_bytes, r.cpu_milli), (0, 0));
        assert_eq!(unknown.admit("t", |_| r), Admission::Start);
    }

    #[test]
    fn withdrawn_and_ended_tasks_release_everything() {
        let mut h = host_with(Some(14 * GIB));
        let big = |h: &mut TaskHost| h.fit(Class::FinalRender, 10 * GIB, 1000);
        assert_eq!(h.admit("export-1", big), Admission::Start);
        assert!(matches!(h.admit("export-2", big), Admission::Wait(_)));
        assert!(matches!(h.admit("export-3", big), Admission::Wait(_)));
        h.withdraw("export-", Some("export-3"));
        assert_eq!(h.state("export-2"), Some(State::Cancelled));
        assert_eq!(h.state("export-1"), Some(State::Running), "a running task is not withdrawn");
        h.end("export-1", Outcome::Failed);
        h.end("export-1", Outcome::Failed); // twice: ignored
        h.end("missing", Outcome::Succeeded);
        assert_eq!(h.admit("export-3", big), Admission::Start);
        assert_eq!(h.held(), 1);
    }

    #[test]
    fn preview_tells_before_a_task_starts_and_reserves_nothing() {
        let mut h = host_with(Some(14 * GIB));
        let p = h.preview(Class::FinalRender, 10 * GIB, 4000, &OutlookSettings::default());
        assert_eq!((p.verdict, p.ahead, h.held()), ("start", 0, 0), "{p:?}");
        h.set_label("export-1", "Export: Main");
        assert_eq!(h.admit("export-1", |h| h.fit(Class::FinalRender, 10 * GIB, 4000)), Admission::Start);
        let p = h.preview(Class::FinalRender, 10 * GIB, 4000, &OutlookSettings::default());
        assert_eq!(p.verdict, "wait");
        assert!(p.reasons.iter().any(|r| r.contains("memory")), "{p:?}");
        // a second one waits too: a third would be behind it
        assert!(matches!(h.admit("export-2", |h| h.fit(Class::FinalRender, 10 * GIB, 4000)), Admission::Wait(_)));
        let p = h.preview(Class::Background, GIB, 1000, &OutlookSettings::default());
        assert_eq!((p.verdict, p.ahead), ("wait", 1), "{p:?}");
        assert!(p.reasons.iter().any(|r| r.contains("ahead")), "{p:?}");
        // speculative work goes after background work, an interactive task before it
        assert_eq!(h.preview(Class::Interactive, GIB, 1000, &OutlookSettings::default()).ahead, 0);
        assert_eq!(h.held(), 1, "preview reserves nothing");
        let json = h.to_json();
        let first = json.as_array().and_then(|a| a.first()).cloned().unwrap_or_default();
        assert_eq!(first["label"], "Export: Main");
        assert_eq!(first["priority"], "normal");
        assert!(first["startedAt"].is_u64() && first["endedAt"].is_null(), "{first}");
        h.set_label("x", &"a".repeat(1000));
        assert_eq!(h.labels.get("x").map(String::len), Some(MAX_LABEL));
    }

    #[test]
    fn a_missed_start_waits_for_the_users_decision() {
        const MIN: u64 = 60_000;
        let mut h = host_with(Some(14 * GIB));
        let now = now_ms();
        // the computer slept through the start time
        h.schedule("ask", now - 10 * MIN, None, MissedStart::AskUser).unwrap();
        h.tick();
        assert_eq!(h.state("ask"), Some(State::Paused));
        assert!(h.needs_decision("ask"));
        let json = h.to_json();
        assert_eq!(json[0]["needsDecision"], true, "{json}");
        assert_eq!(json[0]["decisions"], serde_json::json!(["runNow", "nextSlot", "cancel"]));
        assert_eq!(h.decide("ask", "runNow"), Ok(State::Running));
        assert!(!h.needs_decision("ask"));
        h.end("ask", Outcome::Succeeded);
        assert_eq!(h.held(), 0);

        h.schedule("later", now - 10 * MIN, Some("Europe/Budapest".into()), MissedStart::AskUser).unwrap();
        h.tick();
        assert_eq!(h.decide("later", "nextSlot"), Ok(State::Scheduled));
        let at = h.task("later").and_then(|t| t.start.at()).unwrap_or(0);
        assert!(at > now && at <= now + 24 * 60 * MIN, "the same local time within a day: {at}");
        assert_eq!(h.decide("later", "cancel"), Ok(State::Cancelled));
        assert!(h.decide("later", "runNow").is_err(), "ended");

        // a start ahead: run it now instead
        h.schedule("night", now + 60 * MIN, None, MissedStart::RunLate).unwrap();
        h.tick();
        assert_eq!((h.state("night"), h.needs_decision("night")), (Some(State::Scheduled), false));
        assert_eq!(h.decide("night", "runNow"), Ok(State::Running));
        h.end("night", Outcome::Succeeded);

        assert!(h.decide("missing", "runNow").is_err());
        h.schedule("x", now + MIN, None, MissedStart::RunLate).unwrap();
        assert!(h.decide("x", "explode").is_err());
        assert!(h.schedule("tz", now, Some("Nowhere/Atlantis".into()), MissedStart::RunLate).is_err());
    }

    #[test]
    fn a_lowered_task_is_not_ahead_of_a_new_one() {
        let mut h = host_with(Some(14 * GIB));
        let big = |h: &mut TaskHost| h.fit(Class::Background, 10 * GIB, 1000);
        assert_eq!(h.admit("job-1", big), Admission::Start);
        assert!(matches!(h.admit("job-2", big), Admission::Wait(_)));
        assert_eq!(h.preview(Class::Background, GIB, 1000, &OutlookSettings::default()).ahead, 1);
        let version = h.task("job-2").map_or(0, |t| t.version);
        h.set_priority("job-2", version, "low").expect("lowered");
        assert_eq!(h.preview(Class::Background, GIB, 1000, &OutlookSettings::default()).ahead, 0);
    }

    #[test]
    fn resources_show_what_is_read_and_reserved_and_sample_no_faster() {
        use cfa4_tasks::resources::{Current, GpuCurrent, GpuNominal, Nominal};
        let reads = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = reads.clone();
        let gpu = |node: &str, total| GpuNominal {
            node: node.into(),
            vendor: cfa4_route::Vendor::Amd,
            driver: "amdgpu".into(),
            vram_total_bytes: total,
            drives_display: Some(false),
            pci: None,
            pci_id: None,
        };
        let mut h = TaskHost::new(Arc::new(move || {
            count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            Snapshot {
                nominal: Nominal {
                    ram_physical_bytes: Some(32 * GIB),
                    cpus_online: Some(8),
                    gpus: vec![gpu("renderD128", Some(8 * GIB)), gpu("renderD129", None)],
                    ..Nominal::default()
                },
                current: Current {
                    ram_available_bytes: Some(20 * GIB),
                    gpus: vec![GpuCurrent { node: "renderD128".into(), vram_used_bytes: Some(GIB), busy_percent: None }],
                    ..Current::default()
                },
                notes: vec![],
            }
        }));
        let small = |h: &mut TaskHost| h.fit(Class::Background, 2 * GIB, 1000);
        assert_eq!(h.admit("job-1", small), Admission::Start);
        let got = h.resources();
        assert_eq!((got["ramFreeBytes"].as_u64(), got["ramReservedBytes"].as_u64()), (Some(20 * GIB), Some(2 * GIB)));
        assert_eq!(got["cpuReservedMilli"], 1000);
        assert_eq!(got["gpus"][0]["vramFreeBytes"].as_u64(), Some(7 * GIB));
        assert!(got["gpus"][1]["vramFreeBytes"].is_null() && got["gpus"][1]["vramTotalBytes"].is_null());
        for _ in 0..50 {
            h.resources();
        }
        assert_eq!(reads.load(std::sync::atomic::Ordering::Relaxed), 1, "one sample per SAMPLE_EVERY");

        let mut empty = TaskHost::new(Arc::new(Snapshot::default));
        let got = empty.resources();
        assert!(got["ramFreeBytes"].is_null() && got["cpuBudgetMilli"].is_null());
        assert_eq!(got["gpus"], serde_json::json!([]));
    }

    /// A journal that keeps what it was told.
    #[derive(Clone, Default)]
    struct Recorded(Arc<std::sync::Mutex<Vec<(String, State, u64)>>>);

    impl TaskJournal for Recorded {
        fn record(&mut self, task: &cfa4_tasks::Task, _: cfa4_tasks::Note<'_>) {
            self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).push((task.id.clone(), task.state, task.version));
        }
    }

    impl Recorded {
        fn states(&self, id: &str) -> Vec<State> {
            self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner).iter().filter(|(i, ..)| i == id).map(|(_, s, _)| *s).collect()
        }
    }

    #[test]
    fn every_change_of_a_task_is_written_behind_once() {
        let mut h = host_with(Some(14 * GIB));
        let journal = Recorded::default();
        h.set_journal(Box::new(journal.clone()));
        let small = |h: &mut TaskHost| h.fit(Class::FinalRender, GIB, 1000);
        assert_eq!(h.admit("export-1", small), Admission::Start);
        h.end("export-1", Outcome::Succeeded);
        let seen = journal.states("export-1");
        assert_eq!(seen.last(), Some(&State::Succeeded), "{seen:?}");
        assert!(seen.contains(&State::Running), "{seen:?}");
        // nothing changed: nothing is written again
        let n = seen.len();
        h.tick();
        h.end("export-1", Outcome::Succeeded);
        assert_eq!(journal.states("export-1").len(), n);
    }

    #[test]
    fn tasks_that_exist_when_the_journal_arrives_are_handed_over() {
        let mut h = host_with(Some(14 * GIB));
        h.schedule("export-9", now_ms() + 3_600_000, None, MissedStart::RunLate).expect("scheduled");
        let journal = Recorded::default();
        h.set_journal(Box::new(journal.clone()));
        assert_eq!(journal.states("export-9"), vec![State::Scheduled]);
    }

    #[test]
    fn a_journal_that_panics_is_dropped_and_the_queue_goes_on() {
        struct Broken;
        impl TaskJournal for Broken {
            fn record(&mut self, _: &cfa4_tasks::Task, _: cfa4_tasks::Note<'_>) {
                std::panic::resume_unwind(Box::new("journal down"));
            }
        }
        let mut h = host_with(Some(14 * GIB));
        h.set_journal(Box::new(Broken));
        let small = |h: &mut TaskHost| h.fit(Class::FinalRender, GIB, 1000);
        assert_eq!(h.admit("export-1", small), Admission::Start);
        h.end("export-1", Outcome::Succeeded);
        assert_eq!(h.state("export-1"), Some(State::Succeeded));
    }

    /// A host whose machine the test changes: one 16 GiB compute card, with a running task that
    /// holds 4 GiB of it.
    fn gpu_host() -> (TaskHost, Arc<std::sync::Mutex<Snapshot>>) {
        use cfa4_tasks::manager::GpuRequest;
        use cfa4_tasks::resources::{Current, GpuCurrent, GpuNominal, Nominal};
        let machine = Arc::new(std::sync::Mutex::new(Snapshot {
            nominal: Nominal {
                ram_physical_bytes: Some(64 * GIB),
                cpus_online: Some(8),
                gpus: vec![GpuNominal {
                    node: "renderD129".into(),
                    vendor: cfa4_route::Vendor::Nvidia,
                    driver: "nvidia".into(),
                    vram_total_bytes: Some(16 * GIB),
                    drives_display: Some(false),
                    pci: Some("0000:03:00.0".into()),
                    pci_id: Some("10de:24b0".into()),
                }],
                ..Nominal::default()
            },
            current: Current {
                ram_available_bytes: Some(60 * GIB),
                gpus: vec![GpuCurrent { node: "renderD129".into(), vram_used_bytes: Some(0), busy_percent: None }],
                ..Current::default()
            },
            notes: vec![],
        }));
        let source = machine.clone();
        let mut h = TaskHost::new(Arc::new(move || source.lock().unwrap().clone()));
        let request = Request { class: Class::Background, ram_bytes: 0, cpu_milli: 0, gpu: Some(GpuRequest { vram_bytes: 4 * GIB, node: None, vendor: None }) };
        assert_eq!(h.admit("ai-1", |_| request), Admission::Start);
        (h, machine)
    }

    fn sample_again(h: &mut TaskHost) {
        h.resample();
        h.tick();
    }

    #[test]
    fn a_task_on_a_vanished_gpu_is_asked_to_stop() {
        let (mut h, machine) = gpu_host();
        let ledger = h.gpu_memory();
        assert_eq!(ledger["gpus"][0]["reservedBytes"], 4 * GIB);
        let gone = machine.lock().unwrap().nominal.gpus.pop().unwrap();
        sample_again(&mut h);
        assert_eq!(h.state("ai-1"), Some(State::Running), "one inventory is not enough");
        sample_again(&mut h);
        assert_eq!(h.state("ai-1"), Some(State::Cancelling));
        assert_eq!(h.to_json()[0]["cancelReason"], GPU_GONE);
        assert_eq!(h.held(), 1, "held until the work ends");
        h.end("ai-1", Outcome::Cancelled);
        assert_eq!((h.state("ai-1"), h.held()), (Some(State::Cancelled), 0));
        drop(gone);
    }

    #[test]
    fn a_turned_off_card_or_a_failed_reading_cancels_nothing() {
        let (mut h, machine) = gpu_host();
        h.set_ai_gpus(&[("0000:03:00.0/10de:24b0".to_owned(), false)].into_iter().collect());
        for _ in 0..3 {
            sample_again(&mut h);
        }
        assert_eq!(h.state("ai-1"), Some(State::Running), "turned off is not vanished");

        let card = machine.lock().unwrap().nominal.gpus.clone();
        {
            let mut m = machine.lock().unwrap();
            m.nominal.gpus.clear();
            m.notes = vec!["/sys/class/drm: input/output error".into()];
        }
        for _ in 0..3 {
            sample_again(&mut h);
        }
        assert_eq!(h.state("ai-1"), Some(State::Running), "no data is not a vanished card");

        // missing, back, missing: never twice in a row
        for gpus in [Vec::new(), card, Vec::new()] {
            let mut m = machine.lock().unwrap();
            m.nominal.gpus = gpus;
            m.notes.clear();
            drop(m);
            sample_again(&mut h);
        }
        assert_eq!(h.state("ai-1"), Some(State::Running));
    }
}
