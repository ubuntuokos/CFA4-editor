//! A/B comparison: two variants rendered at the same quality over the same range, so a frame of A and
//! the frame of B at the same time can be shown side by side.

use cfa4_time::Tick;

use crate::error::PreviewError;
use crate::key::PreviewKey;
use crate::quality::Quality;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ComparePlan {
    pub a: PreviewKey,
    pub b: PreviewKey,
    pub start: Tick,
    pub duration: Tick,
}

impl ComparePlan {
    /// Both variants get the same quality (a comparison at different qualities would compare the
    /// quality, not the variants). Identical content is refused: there is nothing to compare.
    pub fn new(a_hash: &str, b_hash: &str, quality: Quality, start: Tick, duration: Tick) -> Result<Self, PreviewError> {
        if duration.0 <= 0 {
            return Err(PreviewError::new("PREVIEW_COMPARE_RANGE", "the compare range must have a positive duration"));
        }
        if a_hash == b_hash {
            return Err(PreviewError::new("PREVIEW_COMPARE_SAME", "both variants have identical content"));
        }
        Ok(Self { a: PreviewKey::new(a_hash, quality)?, b: PreviewKey::new(b_hash, quality)?, start, duration })
    }

    /// Time inside the range for the shared playhead `now`: `None` outside `[start, start + duration)`.
    pub fn offset(&self, now: Tick) -> Option<Tick> {
        let off = now - self.start;
        (off.0 >= 0 && off < self.duration).then_some(off)
    }
}
