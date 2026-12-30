//! Per-frame statistics of the dynamic metadata (T/UWA 005.1-2022 Annex A.4, A.6 and A.7): the
//! lowest, average, "variance" and highest maxRGB of a frame, and the time-domain filtering of the
//! results. The statistical mode of the metadata generation (no curve parameters).
//!
//! `maxRGB` of a pixel is the highest of its PQ-coded R, G and B. Everything is computed on the
//! 12-bit codes (`v * 4095`), the resolution of the metadata fields, so the memory is bounded and
//! no input can make it grow. Pure and total: an empty frame gives zeros.

use std::collections::VecDeque;

use crate::apply::pq_oetf;
use crate::tonemap::pq_eotf;
use crate::{Body, Dynamic};

/// The four 12-bit statistics of a frame or a scene (`minimum_maxrgb_pq` and its three siblings).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameStats {
    pub minimum: u16,
    pub average: u16,
    pub variance: u16,
    pub maximum: u16,
}

impl FrameStats {
    /// Writes the statistics into the metadata body.
    pub fn apply(&self, body: &mut Body) {
        body.minimum_maxrgb_pq = self.minimum;
        body.average_maxrgb_pq = self.average;
        body.variance_maxrgb_pq = self.variance;
        body.maximum_maxrgb_pq = self.maximum;
    }
}

/// The statistical-mode dynamic metadata of a frame: the four statistics and no curve parameters
/// (`tone_mapping_enable_mode_flag` 0), `system_start_code` 1.
pub fn statistical_dynamic(stats: &FrameStats) -> Dynamic {
    let mut body = Body::default();
    stats.apply(&mut body);
    Dynamic { system_start_code: 1, body: Some(body) }
}

const CODES: usize = 4096;

/// The 12-bit code of a PQ-coded value in `0..=1`.
fn code_of(v: f64) -> u16 {
    if v.is_finite() { (v.clamp(0.0, 1.0) * 4095.0).round() as u16 } else { 0 }
}

/// Collects the maxRGB codes of the pixels of one frame (or one scene).
#[derive(Debug, Clone)]
pub struct StatsAccumulator {
    histogram: Vec<u64>,
    count: u64,
}

impl Default for StatsAccumulator {
    fn default() -> Self {
        Self { histogram: vec![0; CODES], count: 0 }
    }
}

impl StatsAccumulator {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a pixel of PQ-coded R, G, B in `0..=1`.
    pub fn push_rgb(&mut self, rgb: [f64; 3]) {
        let m = rgb.iter().fold(0.0_f64, |a, &v| if v.is_finite() { a.max(v) } else { a });
        self.push_code(code_of(m));
    }

    /// Adds a pixel whose maxRGB is already a 12-bit code (clamped to 4095).
    pub fn push_code(&mut self, code: u16) {
        let i = usize::from(code).min(CODES - 1);
        if let Some(slot) = self.histogram.get_mut(i) {
            *slot = slot.saturating_add(1);
        }
        self.count = self.count.saturating_add(1);
    }

    /// Number of pixels added.
    pub fn count(&self) -> u64 {
        self.count
    }

    /// The statistics: minimum and maximum code (Annex 7.4.2, 7.4.5), the average of the linear
    /// maxRGB converted back to PQ (A.6), and the difference of the 90 % and 10 % points (A.7, taken
    /// on the PQ values, so no conversion is needed, step 5 does not apply).
    pub fn finish(&self) -> FrameStats {
        if self.count == 0 {
            return FrameStats::default();
        }
        let first = self.histogram.iter().position(|&n| n > 0).unwrap_or(0);
        let last = self.histogram.iter().rposition(|&n| n > 0).unwrap_or(0);
        let mut lin = 0.0_f64;
        for (code, &n) in self.histogram.iter().enumerate() {
            if n > 0 {
                lin += pq_eotf(code as f64 / 4095.0) * n as f64;
            }
        }
        let avg = pq_oetf(lin / self.count as f64);
        let a = self.percentile(0.10);
        let b = self.percentile(0.90);
        FrameStats { minimum: first as u16, average: code_of(avg), variance: b.saturating_sub(a), maximum: last as u16 }
    }

    /// The smallest code with at least `p` of the pixels at or below it.
    fn percentile(&self, p: f64) -> u16 {
        let need = (self.count as f64 * p).ceil().max(1.0) as u64;
        let mut seen = 0u64;
        for (code, &n) in self.histogram.iter().enumerate() {
            seen = seen.saturating_add(n);
            if seen >= need {
                return code as u16;
            }
        }
        (CODES - 1) as u16
    }
}

/// The time-domain filtering of A.4: a FIFO of the last frames' statistics, cleared at a scene
/// change, whose element-wise average is the updated metadata. The standard does not give the FIFO
/// length; it is a parameter (see the README).
#[derive(Debug, Clone)]
pub struct TemporalFilter {
    fifo: VecDeque<FrameStats>,
    capacity: usize,
}

impl TemporalFilter {
    /// A filter over at most `capacity` frames (at least 1).
    pub fn new(capacity: usize) -> Self {
        Self { fifo: VecDeque::new(), capacity: capacity.clamp(1, 1024) }
    }

    /// Adds the frame's statistics (clearing the queue first at a scene change) and returns the
    /// filtered statistics.
    pub fn push(&mut self, stats: FrameStats, scene_change: bool) -> FrameStats {
        if scene_change {
            self.fifo.clear();
        }
        if self.fifo.len() >= self.capacity {
            self.fifo.pop_front();
        }
        self.fifo.push_back(stats);
        let n = self.fifo.len() as u32;
        let avg = |f: fn(&FrameStats) -> u16| -> u16 {
            let sum: u32 = self.fifo.iter().map(|s| u32::from(f(s))).sum();
            ((sum + n / 2) / n.max(1)) as u16
        };
        FrameStats { minimum: avg(|s| s.minimum), average: avg(|s| s.average), variance: avg(|s| s.variance), maximum: avg(|s| s.maximum) }
    }
}
