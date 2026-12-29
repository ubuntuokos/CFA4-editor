//! The shot stage of an index task (layer L2): from the cut points a scene detector found to the
//! contiguous shot anchors of one media file (`mi.segment`, kind `shot`, class `MACHINE_EXTRACTED`).
//!
//! The detector itself (`cfa4_render::scene`: frame signatures and `detect_cuts`) lives above this
//! crate; the application implements [`ShotDetector`] with it (plan L7: an adapter, the render
//! crate and the `clip.sceneEditDetection` command stay unchanged). This module checks what the
//! detector says, because it comes from decoding a hostile file, and turns cut points into shots
//! that tile the whole duration without gaps or overlaps, in exact [`Tick`]s.

use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_time::Tick;

use crate::{MiError, TimeAnchor};

/// At most this many shots of one file are kept (a hostile or noisy detector must not fill the
/// database). A two-hour film has a few thousand cuts.
pub const MAX_SHOTS: usize = 100_000;

/// Finds the cut points of a media file; the application implements it with the scene detector.
pub trait ShotDetector: Send + Sync {
    /// The start time of every shot after the first, in any order, as the detector found them.
    /// `cancel` is polled by long detectors; a detector that stops early returns
    /// [`MiError::Cancelled`].
    fn cuts(&self, path: &str, cancel: &AtomicBool) -> Result<Vec<Tick>, MiError>;
}

/// The shots of `path` over `[0, duration)`: the first shot starts at zero, every cut starts the
/// next one, the last ends at `duration`.
///
/// Cuts outside `(0, duration)`, duplicates and cuts that would leave a shot shorter than
/// `min_shot` ticks (the previous cut wins) are dropped, so the result is always a valid tiling.
/// A zero or negative `duration` is [`MiError::BadFacts`]; a file with no cuts is one shot.
pub fn shots_stage(detector: &dyn ShotDetector, path: &str, duration: Tick, min_shot: Tick, cancel: &AtomicBool) -> Result<Vec<TimeAnchor>, MiError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(MiError::Cancelled);
    }
    if duration.0 <= 0 {
        return Err(MiError::BadFacts("shots need a positive duration"));
    }
    let mut cuts = detector.cuts(path, cancel)?;
    if cancel.load(Ordering::Relaxed) {
        return Err(MiError::Cancelled);
    }
    cuts.sort_by_key(|t| t.0);
    let min = min_shot.0.max(1);
    let mut kept: Vec<i64> = vec![0];
    for cut in cuts.iter().map(|t| t.0) {
        let last = kept.last().copied().unwrap_or(0);
        // `duration - cut` cannot overflow: both are positive here
        if cut <= 0 || cut >= duration.0 || cut.saturating_sub(last) < min || duration.0 - cut < min {
            continue;
        }
        if kept.len() >= MAX_SHOTS {
            return Err(MiError::BadFacts("the detector found too many shots"));
        }
        kept.push(cut);
    }
    let mut shots = Vec::with_capacity(kept.len());
    for (i, start) in kept.iter().enumerate() {
        let end = kept.get(i + 1).copied().unwrap_or(duration.0);
        shots.push(TimeAnchor::new(Tick(*start), Tick(end))?);
    }
    Ok(shots)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fixed(Vec<Tick>);
    impl ShotDetector for Fixed {
        fn cuts(&self, _: &str, _: &AtomicBool) -> Result<Vec<Tick>, MiError> {
            Ok(self.0.clone())
        }
    }

    fn run(cuts: &[i64], duration: i64, min: i64) -> Result<Vec<(i64, i64)>, MiError> {
        let det = Fixed(cuts.iter().map(|c| Tick(*c)).collect());
        shots_stage(&det, "x", Tick(duration), Tick(min), &AtomicBool::new(false)).map(|v| v.iter().map(|a| (a.start().0, a.end().0)).collect())
    }

    #[test]
    fn cuts_become_shots_that_tile_the_duration() {
        assert_eq!(run(&[40, 10, 70], 100, 1).expect("shots"), vec![(0, 10), (10, 40), (40, 70), (70, 100)], "unsorted cuts are sorted");
        assert_eq!(run(&[], 100, 1).expect("no cuts"), vec![(0, 100)]);
    }

    #[test]
    fn cuts_outside_the_file_duplicates_and_too_short_shots_are_dropped() {
        assert_eq!(run(&[-5, 0, 100, 250, 30, 30], 100, 1).expect("shots"), vec![(0, 30), (30, 100)]);
        assert_eq!(
            run(&[10, 14, 40, 98], 100, 5).expect("min length"),
            vec![(0, 10), (10, 40), (40, 100)],
            "14 follows 10 too closely, 98 leaves a 2-tick tail"
        );
        assert_eq!(run(&[10], 100, 0).expect("zero min counts as one tick"), vec![(0, 10), (10, 100)]);
    }

    #[test]
    fn hostile_input_is_an_error_not_a_panic() {
        assert!(run(&[], 0, 1).is_err());
        assert!(run(&[], -1, 1).is_err());
        assert_eq!(run(&[i64::MIN, i64::MAX, 50], i64::MAX, i64::MAX).expect("huge min"), vec![(0, i64::MAX)]);
        let many: Vec<i64> = (1..=(MAX_SHOTS as i64 + 5)).collect();
        assert!(run(&many, MAX_SHOTS as i64 * 10, 1).is_err(), "too many shots");
    }

    #[test]
    fn cancelling_stops_before_and_after_detection() {
        let det = Fixed(vec![Tick(10)]);
        let flag = AtomicBool::new(true);
        assert!(matches!(shots_stage(&det, "x", Tick(100), Tick(1), &flag), Err(MiError::Cancelled)));
        struct Stops;
        impl ShotDetector for Stops {
            fn cuts(&self, _: &str, cancel: &AtomicBool) -> Result<Vec<Tick>, MiError> {
                cancel.store(true, Ordering::Relaxed);
                Ok(vec![Tick(10)])
            }
        }
        assert!(matches!(shots_stage(&Stops, "x", Tick(100), Tick(1), &AtomicBool::new(false)), Err(MiError::Cancelled)));
    }
}
