//! Picture/sound sync measurement (CFA4-LIVE-STUDIO-001 S2e): how far a sound lags a picture.
//!
//! The physical test plays a flash-and-beep clip and records the picture of a screen source and the
//! level of an output-monitor sound source, each with the time it was seen. [`flash_to_beep_ms`]
//! finds the first flash and the first beep in those two series and gives the offset in
//! milliseconds (positive: the sound comes after the picture). S3's sync offset starts from this
//! number. The series are checked data from another process: nothing here panics, and a series
//! without an edge answers `None`.

/// Most samples of one series that are looked at.
pub const MAX_SAMPLES: usize = 1 << 20;

/// The time, in ns, at which `series` (time ns, value) first rises through the middle between its
/// quietest and loudest value, found at the first sample at or above the middle. `None` for an
/// empty series, one that is flat (a range below `min_range`) or has no finite values.
fn first_rise_ns(series: &[(u64, f32)], min_range: f32) -> Option<u64> {
    let values = series.iter().take(MAX_SAMPLES).filter(|(_, v)| v.is_finite());
    let (lo, hi) = values.clone().fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), (_, v)| (lo.min(*v), hi.max(*v)));
    if (hi - lo).partial_cmp(&min_range).is_none_or(|o| o.is_lt()) {
        return None;
    }
    let middle = lo + (hi - lo) / 2.0;
    series.iter().take(MAX_SAMPLES).filter(|(_, v)| v.is_finite()).find(|(_, v)| *v >= middle).map(|(t, _)| *t)
}

/// How many milliseconds after the first flash of `brightness` (time ns, 0..1) the first beep of
/// `level_db` (time ns, dB) came: positive, the sound lags the picture. Both times come from one
/// clock. `None` when either series shows no edge (a flat picture, silence).
pub fn flash_to_beep_ms(brightness: &[(u64, f32)], level_db: &[(u64, f32)]) -> Option<f64> {
    let flash = first_rise_ns(brightness, 0.2)?;
    let beep = first_rise_ns(level_db, 12.0)?;
    Some((beep as f64 - flash as f64) / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A series at `step_ns` that is `low` before `edge_ns` and `high` from it.
    fn edge(low: f32, high: f32, edge_ns: u64, step_ns: u64, n: u64) -> Vec<(u64, f32)> {
        (0..n).map(|i| (i * step_ns, if i * step_ns >= edge_ns { high } else { low })).collect()
    }

    #[test]
    fn a_sound_after_the_picture_is_a_positive_offset() {
        let picture = edge(0.05, 0.95, 400_000_000, 16_666_667, 90);
        let sound = edge(-90.0, -12.0, 460_000_000, 50_000_000, 40);
        let ms = flash_to_beep_ms(&picture, &sound).expect("offset");
        // the picture is seen at the first frame at or after 400 ms (400.0 ms), the sound at the
        // first level at or after 460 ms (500 ms at 50 ms steps)
        assert!((ms - 100.0).abs() < 20.0, "{ms}");
        let early = edge(-90.0, -12.0, 100_000_000, 10_000_000, 100);
        assert!(flash_to_beep_ms(&picture, &early).expect("offset") < 0.0, "a sound before the picture");
    }

    #[test]
    fn flat_empty_and_hostile_series_have_no_offset() {
        let flash = edge(0.0, 1.0, 100, 10, 50);
        assert_eq!(flash_to_beep_ms(&[], &flash), None);
        assert_eq!(flash_to_beep_ms(&flash, &[]), None);
        assert_eq!(flash_to_beep_ms(&flash, &edge(-100.0, -100.0, 0, 10, 50)), None, "silence");
        assert_eq!(flash_to_beep_ms(&edge(0.5, 0.5, 0, 10, 50), &edge(-90.0, -10.0, 0, 10, 50)), None, "a flat picture");
        let nan = [(1u64, f32::NAN), (2, f32::INFINITY), (3, f32::NEG_INFINITY)];
        assert_eq!(flash_to_beep_ms(&nan, &flash), None);
        assert_eq!(flash_to_beep_ms(&[(u64::MAX, 0.0), (0, 1.0)], &[(u64::MAX, -90.0), (0, -10.0)]).map(f64::is_finite), Some(true));
    }
}
