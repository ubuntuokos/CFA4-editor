use super::*;

fn job(priority: Priority, ram: u64, tag: u32) -> Job<u32> {
    Job { priority, cost: Cost { ram_bytes: ram, vram_bytes: 0 }, cancel: CancelToken::new(), payload: tag }
}

fn budget(ram: u64) -> Budget {
    Budget { ram_bytes: ram, vram_bytes: 0 }
}

fn key(n: u8, t: i64) -> FrameKey {
    FrameKey { graph: GraphHash([n; 32]), time: Tick(t) }
}

#[test]
fn preview_goes_before_export_before_prefetch() {
    let mut s = Scheduler::new(budget(1000));
    s.submit(job(Priority::Prefetch, 1, 1)).unwrap();
    s.submit(job(Priority::Export, 1, 2)).unwrap();
    s.submit(job(Priority::Preview, 1, 3)).unwrap();
    let order: Vec<u32> = std::iter::from_fn(|| s.next_ready().map(|a| a.job.payload)).collect();
    assert_eq!(order, vec![3, 2, 1]);
}

#[test]
fn same_class_is_first_come_first_served() {
    let mut s = Scheduler::new(budget(1000));
    for tag in 0..5 {
        s.submit(job(Priority::Export, 1, tag)).unwrap();
    }
    let order: Vec<u32> = std::iter::from_fn(|| s.next_ready().map(|a| a.job.payload)).collect();
    assert_eq!(order, vec![0, 1, 2, 3, 4]);
}

#[test]
fn ram_budget_is_never_exceeded_and_released_on_finish() {
    let mut s = Scheduler::new(budget(100));
    s.submit(job(Priority::Export, 60, 1)).unwrap();
    s.submit(job(Priority::Export, 60, 2)).unwrap();
    let a = s.next_ready().unwrap();
    assert!(s.next_ready().is_none(), "second job must wait: 60 + 60 > 100");
    assert_eq!(s.reserved().ram_bytes, 60);
    s.finish(a.id);
    assert_eq!(s.reserved().ram_bytes, 0);
    assert_eq!(s.next_ready().unwrap().job.payload, 2);
}

#[test]
fn a_large_job_is_not_overtaken_by_small_ones_in_its_class() {
    let mut s = Scheduler::new(budget(100));
    s.submit(job(Priority::Export, 80, 1)).unwrap();
    s.submit(job(Priority::Export, 80, 2)).unwrap();
    s.submit(job(Priority::Export, 10, 3)).unwrap();
    let first = s.next_ready().unwrap();
    assert_eq!(first.job.payload, 1);
    // 2 does not fit next to 1, and 3 must not jump the queue ahead of it.
    assert!(s.next_ready().is_none());
    s.finish(first.id);
    assert_eq!(s.next_ready().unwrap().job.payload, 2);
}

#[test]
fn job_larger_than_budget_is_refused_at_submit() {
    let mut s: Scheduler<u32> = Scheduler::new(budget(100));
    assert_eq!(s.submit(job(Priority::Export, 101, 1)), Err(SubmitError::ExceedsBudget));
    let mut gpu = job(Priority::Export, 1, 2);
    gpu.cost.vram_bytes = 1;
    assert_eq!(s.submit(gpu), Err(SubmitError::ExceedsBudget), "no VRAM budget means no GPU job");
    assert_eq!(s.queued(), 0);
}

#[test]
fn vram_budget_is_enforced_separately() {
    let mut s = Scheduler::new(Budget { ram_bytes: 1000, vram_bytes: 100 });
    let mut a = job(Priority::Export, 1, 1);
    a.cost.vram_bytes = 70;
    let mut b = job(Priority::Export, 1, 2);
    b.cost.vram_bytes = 70;
    s.submit(a).unwrap();
    s.submit(b).unwrap();
    let first = s.next_ready().unwrap();
    assert!(s.next_ready().is_none());
    s.finish(first.id);
    assert!(s.next_ready().is_some());
}

#[test]
fn full_queue_drops_prefetch_for_a_preview_but_refuses_more_prefetch() {
    let mut s = Scheduler::with_bound(budget(1000), 2);
    s.submit(job(Priority::Export, 1, 1)).unwrap();
    s.submit(job(Priority::Prefetch, 1, 2)).unwrap();
    assert_eq!(s.submit(job(Priority::Prefetch, 1, 3)), Err(SubmitError::QueueFull));
    s.submit(job(Priority::Preview, 1, 4)).unwrap();
    assert_eq!(s.queued(), 2);
    let order: Vec<u32> = std::iter::from_fn(|| s.next_ready().map(|a| a.job.payload)).collect();
    assert_eq!(order, vec![4, 1], "the prefetch job made room");
    // Nothing of lower priority to drop: an export is refused when only exports fill the queue.
    let mut t = Scheduler::with_bound(budget(1000), 1);
    t.submit(job(Priority::Export, 1, 1)).unwrap();
    assert_eq!(t.submit(job(Priority::Export, 1, 2)), Err(SubmitError::QueueFull));
}

#[test]
fn cancelling_a_queued_job_removes_it_and_sets_the_token() {
    let mut s = Scheduler::new(budget(1000));
    let j = job(Priority::Export, 1, 1);
    let token = j.cancel.clone();
    let id = s.submit(j).unwrap();
    s.submit(job(Priority::Export, 1, 2)).unwrap();
    assert!(s.cancel(id));
    assert!(token.is_cancelled());
    assert_eq!(s.queued(), 1);
    assert_eq!(s.next_ready().unwrap().job.payload, 2);
    assert!(!s.cancel(JobId(999)), "unknown id");
}

#[test]
fn cancelling_a_running_job_sets_the_token_and_keeps_the_reservation_until_finish() {
    let mut s = Scheduler::new(budget(100));
    let j = job(Priority::Export, 50, 1);
    let token = j.cancel.clone();
    s.submit(j).unwrap();
    let a = s.next_ready().unwrap();
    assert!(s.cancel(a.id));
    assert!(token.is_cancelled());
    assert_eq!(s.reserved().ram_bytes, 50, "the job has not stopped yet");
    s.finish(a.id);
    s.finish(a.id); // a second finish is harmless
    assert_eq!(s.reserved().ram_bytes, 0);
    assert_eq!(s.running(), 0);
}

#[test]
fn a_job_cancelled_through_its_token_is_skipped() {
    let mut s = Scheduler::new(budget(1000));
    let j = job(Priority::Export, 1, 1);
    j.cancel.cancel();
    s.submit(j).unwrap();
    s.submit(job(Priority::Export, 1, 2)).unwrap();
    assert_eq!(s.next_ready().unwrap().job.payload, 2);
    assert_eq!(s.queued(), 0);
}

#[test]
fn cancel_all_stops_queued_and_running_jobs() {
    let mut s = Scheduler::new(budget(1000));
    let running = job(Priority::Export, 1, 1);
    let running_token = running.cancel.clone();
    let queued = job(Priority::Prefetch, 1, 2);
    let queued_token = queued.cancel.clone();
    s.submit(running).unwrap();
    s.submit(queued).unwrap();
    let a = s.next_ready().unwrap();
    s.cancel_all();
    assert!(running_token.is_cancelled() && queued_token.is_cancelled());
    assert_eq!(s.queued(), 0);
    s.finish(a.id);
    assert_eq!(s.reserved(), Cost::default());
}

#[test]
fn zero_budget_accepts_only_free_jobs() {
    let mut s = Scheduler::new(budget(0));
    assert_eq!(s.submit(job(Priority::Export, 1, 1)), Err(SubmitError::ExceedsBudget));
    s.submit(job(Priority::Export, 0, 2)).unwrap();
    assert!(s.next_ready().is_some());
}

#[test]
fn cache_returns_what_was_stored_and_misses_other_graphs() {
    let mut c = FrameCache::new(100);
    assert!(c.insert(key(1, 0), "a", 10));
    assert_eq!(c.get(&key(1, 0)), Some(&"a"));
    assert_eq!(c.get(&key(2, 0)), None, "a changed graph hash never hits a stale frame");
    assert_eq!(c.get(&key(1, 1)), None);
}

#[test]
fn cache_evicts_least_recently_used_first() {
    let mut c = FrameCache::new(30);
    c.insert(key(1, 0), 1, 10);
    c.insert(key(1, 1), 2, 10);
    c.insert(key(1, 2), 3, 10);
    assert!(c.get(&key(1, 0)).is_some(), "touch the oldest so frame 1 is now the least recent");
    c.insert(key(1, 3), 4, 10);
    assert_eq!(c.len(), 3);
    assert!(c.get(&key(1, 1)).is_none());
    assert!(c.get(&key(1, 0)).is_some());
    assert!(c.bytes() <= 30);
}

#[test]
fn cache_never_exceeds_capacity_and_drops_oversized_frames() {
    let mut c = FrameCache::new(25);
    for t in 0..50 {
        c.insert(key(1, t), t, 10);
        assert!(c.bytes() <= 25);
    }
    assert_eq!(c.len(), 2);
    assert!(!c.insert(key(9, 0), 0, 26), "a frame larger than the cache is not kept");
    assert!(c.bytes() <= 25);
}

#[test]
fn cache_reinsert_replaces_and_keeps_the_byte_count_right() {
    let mut c = FrameCache::new(100);
    c.insert(key(1, 0), "a", 40);
    c.insert(key(1, 0), "b", 10);
    assert_eq!(c.bytes(), 10);
    assert_eq!(c.get(&key(1, 0)), Some(&"b"));
    assert!(c.remove(&key(1, 0)));
    assert!(!c.remove(&key(1, 0)));
    assert_eq!(c.bytes(), 0);
    c.insert(key(1, 1), "c", 5);
    c.clear();
    assert!(c.is_empty());
    assert_eq!(c.bytes(), 0);
}

#[test]
fn cache_with_zero_capacity_keeps_nothing_and_does_not_panic() {
    let mut c = FrameCache::new(0);
    assert!(!c.insert(key(1, 0), 1, 1));
    assert!(c.insert(key(1, 0), 1, 0), "a zero-byte frame fits any cache");
    assert_eq!(c.bytes(), 0);
}
