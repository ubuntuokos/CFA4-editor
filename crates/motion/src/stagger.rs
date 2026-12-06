//! Text stagger timing: when does unit `i` of `n` start, and how far along is it?
//!
//! All time is exact [`Tick`] arithmetic (R5.10); only the final progress is a float in `[0, 1]`.

use cfa4_time::Tick;

use crate::error::MotionError;
use crate::limits::MAX_UNITS;

/// In which order the units start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StaggerOrder {
    /// First to last.
    Forward,
    /// Last to first.
    Reverse,
    /// The middle starts first, the ends last.
    FromCenter,
    /// The ends start first, the middle last.
    ToCenter,
}

/// Start rank (0 = starts first) of unit `index` among `count` units.
///
/// Units that share a distance from the centre share a rank, so a symmetric word moves symmetrically.
pub fn unit_rank(index: usize, count: usize, order: StaggerOrder) -> Result<usize, MotionError> {
    if count == 0 || count > MAX_UNITS {
        return Err(MotionError::new("MOTION_STAGGER_COUNT", format!("count must be 1..={MAX_UNITS}, got {count}")));
    }
    if index >= count {
        return Err(MotionError::new("MOTION_STAGGER_INDEX", format!("index {index} is not below count {count}")));
    }
    let last = count - 1;
    // Distance from the centre in half-steps: 0 for the middle, `last` for the ends (integer, exact).
    let from_centre = (2 * index).abs_diff(last);
    let max_centre = last;
    Ok(match order {
        StaggerOrder::Forward => index,
        StaggerOrder::Reverse => last - index,
        // The middle is rank 0 and each step outwards adds 1; the two middle units of an even count
        // share rank 0 (their half-step distances are 1, and 1 / 2 rounds down to 0).
        StaggerOrder::FromCenter => from_centre / 2,
        StaggerOrder::ToCenter => max_centre / 2 - from_centre / 2,
    })
}

/// Progress in `[0, 1]` of a unit that has start `rank`, at time `now`.
///
/// The unit starts at `start + rank * delay` and runs for `duration`. Before it, progress is 0; after
/// it, 1. A zero or negative `duration` is a step: 0 before the start, 1 from the start on.
pub fn unit_progress(rank: usize, now: Tick, start: Tick, duration: Tick, delay: Tick) -> f64 {
    let offset = (rank as i128).saturating_mul(delay.0 as i128);
    let begin = (start.0 as i128).saturating_add(offset);
    let elapsed = (now.0 as i128).saturating_sub(begin);
    if elapsed <= 0 {
        return 0.0;
    }
    if duration.0 <= 0 || elapsed >= duration.0 as i128 {
        return 1.0;
    }
    elapsed as f64 / duration.0 as f64
}
