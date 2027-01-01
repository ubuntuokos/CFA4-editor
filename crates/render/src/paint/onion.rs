//! Onion skin of the Paint effect's drawings (CFA4-IMAGE-INTELLIGENCE-001 K4.1): the drawings
//! before and after the one on screen, as tinted silhouettes. A view of the Program monitor only:
//! it is asked for by [`crate::RenderOptions::onion`], which export never sets.
//!
//! A drawing is the strokes that share one time range. Its silhouette is what the strokes cover
//! (erase strokes take away), whatever tool drew them.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use cfa4_project::paint::{MAX_STROKES, PaintData, PaintRange, PaintStroke, PaintTool};
use cfa4_time::Tick;
use rayon::prelude::*;

use super::{WORK_LIMIT, copies, coverage, finite, path};
use crate::Image;

/// Most drawings shown on each side.
const MAX_NEIGHBOURS: u8 = 5;
/// Silhouettes kept between frames, and the most pixels they may hold together (128 MiB).
const CACHE_ENTRIES: usize = 24;
const CACHE_PIXELS: usize = 1 << 25;

/// What the onion skin shows. Colours are linear RGB.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnionSkin {
    /// Earlier and later drawings shown (0..=5 each). They count drawings, not frames.
    pub before: u8,
    pub after: u8,
    pub before_color: [f32; 3],
    pub after_color: [f32; 3],
    /// Opacity of the nearest drawing (0..=1).
    pub strength: f32,
    /// Each further drawing is this much fainter (0..=1).
    pub step: f32,
    /// Under the drawing on screen instead of over it.
    pub below: bool,
}

impl OnionSkin {
    /// The same view for a clip that plays backwards: its later source times come first.
    #[must_use]
    pub fn reversed(self) -> Self {
        Self { before: self.after, after: self.before, before_color: self.after_color, after_color: self.before_color, ..self }
    }
}

/// The alpha of one drawing's silhouette, for a picture of `w`×`h`.
type Silhouette = Arc<Vec<f32>>;

struct Entry {
    strokes: Vec<Arc<PaintStroke>>,
    size: (usize, usize, u32),
    alpha: Silhouette,
}

static CACHE: Mutex<VecDeque<Entry>> = Mutex::new(VecDeque::new());

pub(super) fn overlay(img: &mut Image, data: &PaintData, t: Tick, scale: f32, o: &OnionSkin) {
    let mut ranges: Vec<PaintRange> = data.strokes.iter().take(MAX_STROKES).filter(|s| s.enabled).filter_map(|s| s.range).collect();
    ranges.sort_unstable_by_key(|r| (r.start, r.end));
    ranges.dedup();
    // where the drawing on screen begins; between drawings, the playhead itself
    let here = ranges.iter().filter(|r| r.contains(t)).map(|r| r.start).max().unwrap_or(t);
    let earlier: Vec<PaintRange> =
        ranges.iter().rev().filter(|r| !r.contains(t) && r.start < here).take(o.before.min(MAX_NEIGHBOURS).into()).copied().collect();
    let later: Vec<PaintRange> = ranges.iter().filter(|r| !r.contains(t) && r.start > here).take(o.after.min(MAX_NEIGHBOURS).into()).copied().collect();
    if earlier.is_empty() && later.is_empty() {
        return;
    }
    let mut work = WORK_LIMIT;
    // under the current drawing: it hides the skin where it has paint
    let current = o.below.then(|| silhouette(data, |r| r.is_some_and(|r| r.contains(t)), scale, img.w, img.h, &mut work));
    let strength = finite(o.strength, 0.0, 1.0, 0.0);
    let step = finite(o.step, 0.0, 1.0, 1.0);
    for (list, color) in [(&earlier, o.before_color), (&later, o.after_color)] {
        // the farthest first, so the nearest is on top
        for (rank, range) in list.iter().enumerate().rev() {
            let opacity = strength * step.powi(i32::try_from(rank).unwrap_or(i32::MAX));
            if opacity <= 0.0 {
                continue;
            }
            let alpha = silhouette(data, |r| r == Some(*range), scale, img.w, img.h, &mut work);
            tint(img, &alpha, current.as_deref().map(Vec::as_slice), color.map(|c| finite(c, 0.0, 1.0, 0.0)), opacity);
        }
    }
}

/// The union of the strokes `pick` chooses by their range, less what later erase strokes remove.
fn silhouette(data: &PaintData, pick: impl Fn(Option<PaintRange>) -> bool, scale: f32, w: usize, h: usize, work: &mut u64) -> Silhouette {
    let strokes: Vec<Arc<PaintStroke>> = data.strokes.iter().take(MAX_STROKES).filter(|s| s.enabled && pick(s.range)).cloned().collect();
    let size = (w, h, scale.to_bits());
    {
        let cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        // the entry keeps its strokes alive, so the same pointers are the same strokes
        let hit = cache.iter().find(|e| e.size == size && e.strokes.len() == strokes.len() && e.strokes.iter().zip(&strokes).all(|(a, b)| Arc::ptr_eq(a, b)));
        if let Some(e) = hit {
            return Arc::clone(&e.alpha);
        }
    }
    let mut alpha = vec![0.0f32; w.saturating_mul(h)];
    for s in &strokes {
        let path = path(s, scale);
        for copy in &copies(s.symmetry, scale) {
            let Some(cov) = coverage(s, &path, copy, scale, w, h, work) else { continue };
            for (row, src) in cov.a.chunks_exact(cov.w).enumerate() {
                let at = (cov.y0 + row) * w + cov.x0;
                let Some(dst) = alpha.get_mut(at..at + cov.w) else { continue };
                for (d, &c) in dst.iter_mut().zip(src) {
                    *d = if s.tool == PaintTool::Erase { *d * (1.0 - c) } else { *d + c * (1.0 - *d) };
                }
            }
        }
    }
    let alpha = Arc::new(alpha);
    // a silhouette cut short by the work limit is not kept
    if *work > 0 && alpha.len() <= CACHE_PIXELS {
        let mut cache = CACHE.lock().unwrap_or_else(PoisonError::into_inner);
        cache.push_front(Entry { strokes, size, alpha: Arc::clone(&alpha) });
        let mut pixels = 0usize;
        let mut kept = 0usize;
        for e in cache.iter().take(CACHE_ENTRIES) {
            pixels = pixels.saturating_add(e.alpha.len());
            if pixels > CACHE_PIXELS {
                break;
            }
            kept += 1;
        }
        cache.truncate(kept);
    }
    alpha
}

/// Lay `color` over the premultiplied picture where `alpha` says.
fn tint(img: &mut Image, alpha: &[f32], hidden: Option<&[f32]>, color: [f32; 3], opacity: f32) {
    if img.w == 0 {
        return;
    }
    let w = img.w;
    img.px.par_chunks_mut(w * 4).zip(alpha.par_chunks(w)).enumerate().for_each(|(y, (row, alpha))| {
        for (x, (px, &a)) in row.chunks_exact_mut(4).zip(alpha).enumerate() {
            let shown = hidden.and_then(|h| h.get(y * w + x)).map_or(1.0, |&h| 1.0 - h);
            let a = a * opacity * shown;
            if a <= 0.0 {
                continue;
            }
            let [r, g, b] = color;
            for (d, s) in px.iter_mut().zip([r, g, b, 1.0]) {
                *d = s * a + *d * (1.0 - a);
            }
        }
    });
}

#[cfg(test)]
#[path = "onion_tests.rs"]
mod tests;
