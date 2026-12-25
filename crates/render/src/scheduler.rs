//! Render scheduler and frame cache (F3-2 of CFA4-RENDER-INTEGRATION-PLAN-001).
//!
//! [`Scheduler`] decides *which* render job may start *now*: a bounded queue with three priority
//! classes (preview before export before prefetch), admission against a RAM budget and an
//! optional VRAM budget (the GPU side of the budget is filled in by F4), and cancellation through
//! a shared token the running job polls. It never runs anything and holds no thread: the caller
//! asks [`Scheduler::next_ready`] for the next job it may start and calls [`Scheduler::finish`] when the
//! job is over. That keeps it deterministic and testable; wrap it in a `Mutex` to share it (treat
//! a poisoned lock as recoverable, R2.5).
//!
//! [`FrameCache`] keeps rendered frames under the render graph hash ([`crate::graph::GraphHash`])
//! and the frame time, within a byte budget, evicting the least recently used first. A changed
//! graph has a different hash, so a stale frame can never be returned for it; the cache needs no
//! explicit invalidation.
//!
//! Like [`crate::graph`], this is not connected to the renderer yet.

use std::collections::{HashMap, VecDeque};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_time::Tick;

use crate::graph::GraphHash;

/// Upper bound on the jobs waiting in one scheduler.
pub const DEFAULT_QUEUE_BOUND: usize = 256;

/// Scheduling class, highest first.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Priority {
    /// A frame the user is waiting for (playback, scrubbing).
    Preview,
    /// An export job.
    Export,
    /// Work done ahead of time; dropped first when the queue is full.
    Prefetch,
}

/// What a job holds while it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cost {
    pub ram_bytes: u64,
    pub vram_bytes: u64,
}

/// The resources the scheduler may hand out. `vram_bytes == 0` means "no GPU budget": a job that
/// asks for VRAM is then refused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Budget {
    pub ram_bytes: u64,
    pub vram_bytes: u64,
}

/// A shared flag a running job polls to stop early.
#[derive(Clone, Debug, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Identifies a submitted job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct JobId(pub u64);

/// A job to schedule. `T` is whatever the caller needs to run it.
#[derive(Clone, Debug)]
pub struct Job<T> {
    pub priority: Priority,
    pub cost: Cost,
    pub cancel: CancelToken,
    pub payload: T,
}

/// Why a job was not accepted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubmitError {
    /// The queue is full and nothing of lower priority could make room.
    QueueFull,
    /// The job asks for more than the whole budget; it could never start.
    ExceedsBudget,
}

impl fmt::Display for SubmitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SubmitError::QueueFull => write!(f, "render queue is full"),
            SubmitError::ExceedsBudget => write!(f, "job needs more memory than the render budget"),
        }
    }
}

impl std::error::Error for SubmitError {}

/// A job the scheduler lets the caller start.
#[derive(Clone, Debug)]
pub struct Admitted<T> {
    pub id: JobId,
    pub job: Job<T>,
}

struct Queued<T> {
    id: JobId,
    job: Job<T>,
}

/// See the module docs.
pub struct Scheduler<T> {
    budget: Budget,
    bound: usize,
    next_id: u64,
    /// One FIFO per class, indexed by [`Priority`] order.
    queues: [VecDeque<Queued<T>>; 3],
    running: HashMap<JobId, (Cost, CancelToken)>,
    reserved: Cost,
}

impl<T> Scheduler<T> {
    pub fn new(budget: Budget) -> Self {
        Self::with_bound(budget, DEFAULT_QUEUE_BOUND)
    }

    pub fn with_bound(budget: Budget, bound: usize) -> Self {
        Scheduler { budget, bound, next_id: 1, queues: [VecDeque::new(), VecDeque::new(), VecDeque::new()], running: HashMap::new(), reserved: Cost::default() }
    }

    pub fn budget(&self) -> Budget {
        self.budget
    }

    /// Resources held by running jobs.
    pub fn reserved(&self) -> Cost {
        self.reserved
    }

    pub fn queued(&self) -> usize {
        self.queues.iter().map(VecDeque::len).sum()
    }

    pub fn running(&self) -> usize {
        self.running.len()
    }

    /// Add a job. When the queue is full, a queued prefetch job (the newest first) is dropped to
    /// make room for anything that is not itself a prefetch job, so a preview request is never
    /// refused because of speculative work.
    pub fn submit(&mut self, job: Job<T>) -> Result<JobId, SubmitError> {
        if job.cost.ram_bytes > self.budget.ram_bytes || job.cost.vram_bytes > self.budget.vram_bytes {
            return Err(SubmitError::ExceedsBudget);
        }
        if self.queued() >= self.bound {
            let dropped = job.priority != Priority::Prefetch && self.queues[Priority::Prefetch as usize].pop_back().is_some();
            if !dropped {
                return Err(SubmitError::QueueFull);
            }
        }
        let id = JobId(self.next_id);
        self.next_id = self.next_id.saturating_add(1);
        self.queues[job.priority as usize].push_back(Queued { id, job });
        Ok(id)
    }

    /// The next job that may start now, or `None`. The job of the highest class that has waited
    /// longest goes first, and a job that does not fit the free budget blocks the ones behind it
    /// (no skipping ahead, so a large job cannot be starved by small ones). Cancelled jobs are
    /// dropped on the way. The job's cost is reserved until [`finish`](Self::finish).
    pub fn next_ready(&mut self) -> Option<Admitted<T>> {
        for class in 0..self.queues.len() {
            while self.queues[class].front().is_some_and(|q| q.job.cancel.is_cancelled()) {
                self.queues[class].pop_front();
            }
            let Some(front) = self.queues[class].front() else { continue };
            let cost = front.job.cost;
            let ram = self.reserved.ram_bytes.saturating_add(cost.ram_bytes);
            let vram = self.reserved.vram_bytes.saturating_add(cost.vram_bytes);
            if ram > self.budget.ram_bytes || vram > self.budget.vram_bytes {
                return None;
            }
            let q = self.queues[class].pop_front()?;
            self.reserved = Cost { ram_bytes: ram, vram_bytes: vram };
            self.running.insert(q.id, (cost, q.job.cancel.clone()));
            return Some(Admitted { id: q.id, job: q.job });
        }
        None
    }

    /// A running job is over (finished, failed or stopped): its reservation is released. Calling
    /// it again, or for an unknown id, does nothing.
    pub fn finish(&mut self, id: JobId) {
        if let Some((cost, _)) = self.running.remove(&id) {
            self.reserved.ram_bytes = self.reserved.ram_bytes.saturating_sub(cost.ram_bytes);
            self.reserved.vram_bytes = self.reserved.vram_bytes.saturating_sub(cost.vram_bytes);
        }
    }

    /// Cancel a job: a queued one is removed, a running one gets its token set (it still has to
    /// stop and call [`finish`](Self::finish)). Returns whether the job was known.
    pub fn cancel(&mut self, id: JobId) -> bool {
        if let Some((_, token)) = self.running.get(&id) {
            token.cancel();
            return true;
        }
        for q in &mut self.queues {
            if let Some(pos) = q.iter().position(|x| x.id == id) {
                if let Some(x) = q.remove(pos) {
                    x.job.cancel.cancel();
                }
                return true;
            }
        }
        false
    }

    /// Cancel everything (shutdown, project close).
    pub fn cancel_all(&mut self) {
        for q in &mut self.queues {
            for x in q.drain(..) {
                x.job.cancel.cancel();
            }
        }
        for (_, token) in self.running.values() {
            token.cancel();
        }
    }
}

/// Key of a cached frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FrameKey {
    pub graph: GraphHash,
    pub time: Tick,
}

struct Entry<V> {
    value: V,
    bytes: u64,
    /// Use counter value at the last get or insert.
    used: u64,
}

/// Rendered frames under a byte budget, least recently used evicted first.
pub struct FrameCache<V> {
    capacity: u64,
    bytes: u64,
    clock: u64,
    map: HashMap<FrameKey, Entry<V>>,
}

impl<V> FrameCache<V> {
    pub fn new(capacity_bytes: u64) -> Self {
        FrameCache { capacity: capacity_bytes, bytes: 0, clock: 0, map: HashMap::new() }
    }

    pub fn bytes(&self) -> u64 {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn get(&mut self, key: &FrameKey) -> Option<&V> {
        self.clock = self.clock.saturating_add(1);
        let clock = self.clock;
        let e = self.map.get_mut(key)?;
        e.used = clock;
        Some(&e.value)
    }

    /// Store a frame of `bytes` bytes. A frame larger than the whole cache is not kept (the call
    /// returns `false`); otherwise the least recently used frames are evicted until it fits.
    pub fn insert(&mut self, key: FrameKey, value: V, bytes: u64) -> bool {
        if bytes > self.capacity {
            self.remove(&key);
            return false;
        }
        self.remove(&key);
        while self.bytes.saturating_add(bytes) > self.capacity {
            let Some(oldest) = self.map.iter().min_by_key(|(_, e)| e.used).map(|(k, _)| *k) else { break };
            self.remove(&oldest);
        }
        self.clock = self.clock.saturating_add(1);
        self.bytes = self.bytes.saturating_add(bytes);
        self.map.insert(key, Entry { value, bytes, used: self.clock });
        true
    }

    pub fn remove(&mut self, key: &FrameKey) -> bool {
        match self.map.remove(key) {
            Some(e) => {
                self.bytes = self.bytes.saturating_sub(e.bytes);
                true
            }
            None => false,
        }
    }

    /// Drop every frame (low-memory response, project close).
    pub fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }
}

#[cfg(test)]
#[path = "scheduler_tests.rs"]
mod tests;
