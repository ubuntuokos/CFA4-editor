//! The first measured checks (G-7), as pure functions over the shots of a cut. Each one has a correct
//! answer a machine may give; all start in OBSERVE mode, so a BLOCK is only recorded as a warning.

use std::collections::BTreeMap;

use crate::rules::Verdict;

/// What a check needs to know about one shot on the video tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shot {
    /// The source item (any stable id).
    pub item: u64,
    pub source_in: i64,
    pub duration: i64,
    pub still: bool,
}

const MIN_SHOTS: usize = 4;
/// Shot lengths with a spread (coefficient of variation) under this are a metronome.
const MIN_SPREAD: f64 = 0.10;
/// A cut of which this share or more is stills is a slideshow.
const SLIDESHOW_SHARE: f64 = 0.8;

/// `clips.tempo_distribution`: not every shot the same length.
pub fn tempo_distribution(shots: &[Shot]) -> (Verdict, String) {
    let lens: Vec<f64> = shots.iter().map(|s| s.duration.max(0) as f64).collect();
    if lens.len() < MIN_SHOTS {
        return (Verdict::Pass, format!("only {} shots: too few to judge the tempo", lens.len()));
    }
    let mean = lens.iter().sum::<f64>() / lens.len() as f64;
    if mean <= 0.0 {
        return (Verdict::Block, "the shots have no length".into());
    }
    let var = lens.iter().map(|l| (l - mean).powi(2)).sum::<f64>() / lens.len() as f64;
    let spread = var.sqrt() / mean;
    if spread < MIN_SPREAD {
        (Verdict::Block, format!("the {} shots are almost all the same length (spread {:.0}%)", lens.len(), spread * 100.0))
    } else {
        (Verdict::Pass, format!("spread {:.0}%", spread * 100.0))
    }
}

/// `clips.slideshow_risk`: not a cut made of stills.
pub fn slideshow_risk(shots: &[Shot]) -> (Verdict, String) {
    if shots.len() < MIN_SHOTS {
        return (Verdict::Pass, format!("only {} shots: too few to judge", shots.len()));
    }
    let stills = shots.iter().filter(|s| s.still).count();
    let share = stills as f64 / shots.len() as f64;
    if share >= SLIDESHOW_SHARE {
        (Verdict::Block, format!("{stills} of {} shots are stills", shots.len()))
    } else {
        (Verdict::Pass, format!("{stills} of {} shots are stills", shots.len()))
    }
}

/// `keyframes.repeated_variant`: the same part of the same source is not shown twice.
pub fn repeated_variant(shots: &[Shot]) -> (Verdict, String) {
    let mut seen: BTreeMap<(u64, i64, i64), usize> = BTreeMap::new();
    for s in shots {
        let n = seen.entry((s.item, s.source_in, s.duration)).or_insert(0);
        *n = n.saturating_add(1);
    }
    let repeated = seen.values().filter(|n| **n > 1).count();
    if repeated > 0 {
        (Verdict::Block, format!("{repeated} shot(s) appear more than once with the same source and length"))
    } else {
        (Verdict::Pass, "no repeated shot".into())
    }
}

/// The rule ids this module can answer.
pub const MEASURED: [&str; 3] = ["clips.tempo_distribution", "clips.slideshow_risk", "keyframes.repeated_variant"];

/// Run the check behind `rule`, or `None` when this module does not measure it.
pub fn measure(rule: &str, shots: &[Shot]) -> Option<(Verdict, String)> {
    match rule {
        "clips.tempo_distribution" => Some(tempo_distribution(shots)),
        "clips.slideshow_risk" => Some(slideshow_risk(shots)),
        "keyframes.repeated_variant" => Some(repeated_variant(shots)),
        _ => None,
    }
}
