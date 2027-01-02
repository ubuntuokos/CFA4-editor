//! F3-7c: the render scheduler (`cfa4_render::scheduler`) takes its resource budget from the
//! machine's one budget (`cfa4_tasks::Budget`, ACS-2) and its cancellation from the export's
//! [`cfa4_export::Progress`], so there is no second budget and no second cancel path
//! (CFA4-RENDER-INTEGRATION-PLAN-001, A12). `cfa4-engine` is the lowest crate that sees all of
//! `cfa4-render`, `cfa4-export` and `cfa4-tasks`.

use std::sync::atomic::Ordering;

use cfa4_export::Progress;
use cfa4_render::scheduler::{Budget as SchedulerBudget, CancelToken};
use cfa4_tasks::Budget;

/// The scheduler's budget from the machine budget. Unknown is never enough: an unknown RAM size
/// gives 0 bytes (the scheduler then admits nothing that needs RAM), and no budgeted GPU gives
/// no VRAM. With several GPUs the scheduler gets the largest card's budget, since one job runs
/// on one card.
pub fn scheduler_budget(budget: &Budget) -> SchedulerBudget {
    SchedulerBudget { ram_bytes: budget.ram_bytes.unwrap_or(0), vram_bytes: budget.gpus.iter().map(|g| g.vram_bytes).max().unwrap_or(0) }
}

/// Pass an export's cancel request on to the scheduler's token. Returns whether the token is
/// now cancelled. Safe to call at any rhythm; it never un-cancels.
pub fn sync_cancel(progress: &Progress, token: &CancelToken) -> bool {
    if progress.cancel.load(Ordering::Relaxed) {
        token.cancel();
    }
    token.is_cancelled()
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_tasks::GpuBudget;

    fn gpu(vram: u64) -> GpuBudget {
        GpuBudget { node: "n".into(), vendor: None, vram_bytes: vram, vram_reserve_bytes: 1, display: false }
    }

    #[test]
    fn unknown_ram_and_no_gpu_give_zero() {
        let b = scheduler_budget(&Budget::default());
        assert_eq!((b.ram_bytes, b.vram_bytes), (0, 0));
    }

    #[test]
    fn ram_and_the_largest_gpu_carry_over() {
        let machine = Budget { ram_bytes: Some(8 << 30), gpus: vec![gpu(4 << 30), gpu(12 << 30), gpu(6 << 30)], ..Default::default() };
        let b = scheduler_budget(&machine);
        assert_eq!((b.ram_bytes, b.vram_bytes), (8 << 30, 12 << 30));
    }

    #[test]
    fn a_cancel_request_reaches_the_token_and_stays() {
        let progress = Progress::default();
        let token = CancelToken::new();
        assert!(!sync_cancel(&progress, &token));
        progress.cancel.store(true, Ordering::Relaxed);
        assert!(sync_cancel(&progress, &token));
        progress.cancel.store(false, Ordering::Relaxed);
        assert!(sync_cancel(&progress, &token), "a cancelled token is never un-cancelled");
    }
}
