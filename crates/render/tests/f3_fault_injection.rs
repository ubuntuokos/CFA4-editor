//! Fault injection for the F3 render pieces (CFA4-RENDER-INTEGRATION-PLAN-001, F3-5): memory
//! pressure on the scheduler, damaged checkpoints, and SIGKILL while a checkpoint is written.
//! Slow I/O needs a slow file system and is a deferred physical test (see
//! `CFA4-Plans docs/plans/CFA4-RENDER-INTEGRATION-PLAN-001/render-f3/F3-fault-injection.md`).

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

use cfa4_render::checkpoint::{self, Checkpoint};
use cfa4_render::graph::GraphHash;
use cfa4_render::scheduler::{Budget, CancelToken, Cost, Job, JobId, Priority, Scheduler};

/// A small deterministic generator, so a failure repeats.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

fn h(n: u8) -> GraphHash {
    GraphHash([n; 32])
}

// --------------------------------------------------------------------------- memory pressure

#[test]
fn scheduler_never_exceeds_its_budget_under_random_load_and_cancels() {
    for seed in 1..=20u64 {
        let mut rng = Lcg(seed);
        let budget = Budget { ram_bytes: 1_000 + rng.below(9_000), vram_bytes: rng.below(2_000) };
        let mut s: Scheduler<u32> = Scheduler::with_bound(budget, 64);
        let mut running: Vec<JobId> = Vec::new();
        let mut known: Vec<JobId> = Vec::new();
        for step in 0..20_000u32 {
            match rng.below(6) {
                0 | 1 => {
                    let class = [Priority::Preview, Priority::Export, Priority::Prefetch][rng.below(3) as usize];
                    // Costs up to 1.5x the whole budget: some can never run and must be refused.
                    let cost = Cost { ram_bytes: rng.below(budget.ram_bytes * 3 / 2 + 1), vram_bytes: rng.below(budget.vram_bytes * 3 / 2 + 1) };
                    if let Ok(id) = s.submit(Job { priority: class, cost, cancel: CancelToken::new(), payload: step }) {
                        known.push(id);
                    }
                }
                2 | 3 => {
                    if let Some(a) = s.next_ready() {
                        running.push(a.id);
                    }
                }
                4 => {
                    if !running.is_empty() {
                        let i = rng.below(running.len() as u64) as usize;
                        s.finish(running.swap_remove(i));
                    }
                }
                _ => {
                    if let Some(id) = known.get(rng.below(known.len() as u64 + 1) as usize) {
                        s.cancel(*id);
                    }
                }
            }
            let r = s.reserved();
            assert!(r.ram_bytes <= budget.ram_bytes && r.vram_bytes <= budget.vram_bytes, "seed {seed} step {step}: {r:?} over {budget:?}");
            assert!(s.queued() <= 64, "seed {seed} step {step}: queue bound broken");
        }
        s.cancel_all();
        for id in running {
            s.finish(id);
        }
        assert_eq!((s.reserved().ram_bytes, s.reserved().vram_bytes), (0, 0), "seed {seed}: reservation leaked");
    }
}

// --------------------------------------------------------------------------- damaged checkpoints

#[test]
fn random_damage_to_a_checkpoint_is_never_accepted_as_something_else() {
    let good = Checkpoint::new(h(1), h(2), 1_000, 400, 400_000);
    let other = Checkpoint::new(h(3), h(4), 1_000, 900, 900_000);
    let good_bytes = checkpoint::encode(&good).unwrap();
    let other_bytes = checkpoint::encode(&other).unwrap();
    let mut rng = Lcg(7);
    let mut accepted_unchanged = 0;
    for round in 0..20_000 {
        let mut b = good_bytes.clone();
        match rng.below(6) {
            0 => {
                for _ in 0..=rng.below(8) {
                    let i = rng.below(b.len() as u64) as usize;
                    b[i] = rng.next() as u8;
                }
            }
            1 => b.truncate(rng.below(b.len() as u64) as usize),
            2 => {
                let i = rng.below(b.len() as u64 + 1) as usize;
                b.insert(i, rng.next() as u8);
            }
            3 => {
                let i = rng.below(b.len() as u64) as usize;
                b.remove(i);
            }
            4 => {
                // splice: the head of one valid file on the tail of another
                let cut = rng.below(b.len() as u64) as usize;
                b = good_bytes[..cut.min(good_bytes.len())].iter().chain(other_bytes.get(cut..).unwrap_or(&[])).copied().collect();
            }
            _ => b = (0..rng.below(300)).map(|_| rng.next() as u8).collect(),
        }
        match checkpoint::decode(&b) {
            Err(_) => {}
            Ok(cp) => {
                // Only a byte-identical file (or the other valid one) may decode.
                assert!(b == good_bytes || b == other_bytes, "round {round}: damaged bytes were accepted as {cp:?}");
                accepted_unchanged += 1;
            }
        }
    }
    assert!(accepted_unchanged > 0, "the generator never produced an unchanged file; the test is not exercising the accept path");
}

// --------------------------------------------------------------------------- SIGKILL

const CHILD_DIR: &str = "CFA4_F3_CKPT_DIR";

/// The writer the SIGKILL test starts as a child process: it resumes from the checkpoint on disk and
/// saves a newer one in a tight loop until it is killed. A normal test run (variable unset) does
/// nothing here.
#[test]
fn sigkill_child_writer() {
    let Ok(dir) = std::env::var(CHILD_DIR) else { return };
    let path = PathBuf::from(dir).join("job.ckpt");
    let mut done = match checkpoint::load(&path) {
        Ok(Some(cp)) => cp.frames_done,
        _ => 0,
    };
    loop {
        done += 1;
        let cp = Checkpoint::new(h(1), h(2), u64::MAX / 2, done, done * 1_000);
        // A failed save (for example a full disk) must not end the writer; the next try may work.
        let _ = checkpoint::save(&path, &cp);
    }
}

#[test]
fn a_killed_writer_never_leaves_a_damaged_or_older_checkpoint() {
    let dir = std::env::temp_dir().join(format!("cfa4-f3-kill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("job.ckpt");
    let exe = std::env::current_exe().unwrap();
    let mut rng = Lcg(11);
    let mut last = 0u64;
    let mut progressed = 0;
    for round in 0..30 {
        let mut child = Command::new(&exe)
            .args(["--exact", "sigkill_child_writer", "--test-threads=1", "--nocapture"])
            .env(CHILD_DIR, &dir)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(20 + rng.below(80)));
        child.kill().unwrap(); // SIGKILL on Linux
        child.wait().unwrap();
        match checkpoint::load(&path) {
            Ok(None) => assert_eq!(last, 0, "round {round}: the checkpoint vanished after {last} frames"),
            Ok(Some(cp)) => {
                assert_eq!((cp.graph_root, cp.settings), (h(1), h(2)));
                assert_eq!(cp.output_bytes, cp.frames_done * 1_000, "round {round}: numbers do not belong together");
                assert!(cp.frames_done >= last, "round {round}: went back from {last} to {}", cp.frames_done);
                if cp.frames_done > last {
                    progressed += 1;
                }
                last = cp.frames_done;
            }
            Err(e) => panic!("round {round}: a kill left a damaged checkpoint: {e}"),
        }
    }
    assert!(progressed >= 10, "the writer made progress in only {progressed} of 30 rounds; the kill test is not exercising writes");
    let _ = std::fs::remove_dir_all(&dir);
}
