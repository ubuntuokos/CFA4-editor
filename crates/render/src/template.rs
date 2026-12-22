//! Template tracker: the **Template** mode of `objects.track` / `masks.track`.
//!
//! The simplest classic tracker and the most predictable one: the picture of the object in the
//! first frame is the template, and in every later frame the tracker looks for the place where
//! the picture matches it best. Match quality is the zero-mean normalised cross-correlation
//! (ZNCC, e.g. Lewis, "Fast Normalized Cross-Correlation", 1995 — the textbook definition, no
//! code reused), so a change of brightness or contrast does not matter. The search is
//! coarse-to-fine over an image pyramid (the whole search window at the coarsest level, ±2
//! pixels around the previous answer at each finer one) and the final peak is refined to a
//! fraction of a pixel with a parabola through the scores around it.
//!
//! The template is never updated, so the tracker cannot drift onto something else: it follows
//! the object as long as the object looks like it did at the start, and reports it lost when the
//! best match falls below [`MIN_ZNCC`]. It follows position only (no scale, no rotation).

use crate::track::Gray;
use cfa4_geom::{Affine, Vec2};

/// Best match below this is "lost" (occluded, left the picture, changed too much).
pub const MIN_ZNCC: f32 = 0.7;
/// Pyramid levels at most.
const LEVELS: usize = 3;
/// Template side limits in pixels (the box is cropped to the middle when bigger).
const MIN_SIDE: usize = 8;
const MAX_SIDE: usize = 128;

/// One step's result.
#[derive(Clone, Debug)]
pub struct TemplateStep {
    /// Maps the previous frame's pixels to this frame's (a translation).
    pub transform: Affine,
    /// Match score of the best position, from -1 to 1 (see [`MIN_ZNCC`]).
    pub score: f32,
}

/// A zero-mean, unit-length picture.
struct Tpl {
    w: usize,
    h: usize,
    px: Vec<f32>,
}

impl Tpl {
    fn new(g: &Gray) -> Option<Self> {
        let n = g.px.len();
        if n == 0 {
            return None;
        }
        let mean = g.px.iter().sum::<f32>() / n as f32;
        let mut px: Vec<f32> = g.px.iter().map(|a| a - mean).collect();
        let norm = px.iter().map(|a| a * a).sum::<f32>().sqrt();
        if !norm.is_finite() || norm < 1e-4 {
            return None;
        }
        px.iter_mut().for_each(|a| *a /= norm);
        Some(Self { w: g.w, h: g.h, px })
    }

    /// ZNCC of the template with the patch of `g` whose top-left corner is `(x, y)`; `None` when
    /// the patch is not inside the picture.
    fn score(&self, g: &Gray, x: i64, y: i64) -> Option<f32> {
        let (w, h) = (self.w as i64, self.h as i64);
        if x < 0 || y < 0 || x + w > g.w as i64 || y + h > g.h as i64 {
            return None;
        }
        let (mut s, mut s2, mut dot) = (0.0f32, 0.0f32, 0.0f32);
        for j in 0..self.h {
            let row = g.px.get((y as usize + j) * g.w + x as usize..)?.get(..self.w)?;
            let trow = self.px.get(j * self.w..)?.get(..self.w)?;
            for (p, t) in row.iter().zip(trow) {
                s += p;
                s2 += p * p;
                dot += p * t;
            }
        }
        let n = (self.w * self.h) as f32;
        let var = s2 - s * s / n;
        // a patch with a spread below 1 % of full range is flat: its correlation is noise
        if !var.is_finite() || var < 1e-4 * n {
            return Some(0.0);
        }
        Some((dot / var.sqrt()).clamp(-1.0, 1.0))
    }
}

/// A template tracker following one object.
pub struct TemplateTracker {
    /// The template at every pyramid level (finest first).
    levels: Vec<Tpl>,
    frame: (usize, usize),
    /// Top-left corner of the best match so far (frame pixels, fractional).
    top_left: Vec2,
    /// Frame-to-frame motion (smoothed), the search window follows it.
    velocity: Vec2,
    /// Search radius in frame pixels.
    radius: i64,
}

impl TemplateTracker {
    /// Take the template from the bounding box of `region` in `frame`. `None` when the box is
    /// empty, outside the picture or too flat to match against.
    pub fn new(frame: &Gray, region: &[Vec2]) -> Option<Self> {
        if frame.px.len() != frame.w.checked_mul(frame.h)? || region.is_empty() || region.iter().any(|p| !p.x.is_finite() || !p.y.is_finite()) {
            return None;
        }
        let min = region.iter().fold(Vec2::new(f64::INFINITY, f64::INFINITY), |a, p| Vec2::new(a.x.min(p.x), a.y.min(p.y)));
        let max = region.iter().fold(Vec2::new(f64::NEG_INFINITY, f64::NEG_INFINITY), |a, p| Vec2::new(a.x.max(p.x), a.y.max(p.y)));
        let side = |lo: f64, hi: f64, limit: usize| -> Option<(i64, usize)> {
            let len = ((hi - lo).round().max(0.0) as usize).min(MAX_SIDE);
            if len < MIN_SIDE {
                return None;
            }
            let start = ((lo + hi) * 0.5 - len as f64 * 0.5 + 0.5).floor() as i64;
            (start >= 0 && start as usize + len <= limit).then_some((start, len))
        };
        let (x0, w) = side(min.x, max.x, frame.w)?;
        let (y0, h) = side(min.y, max.y, frame.h)?;
        let mut px = Vec::with_capacity(w * h);
        for j in 0..h {
            let from = (y0 as usize + j) * frame.w + x0 as usize;
            px.extend_from_slice(frame.px.get(from..from + w)?);
        }
        let mut g = Gray::new(w, h, px);
        let mut levels = Vec::new();
        for l in 0..LEVELS {
            if l > 0 {
                if g.w.min(g.h) < 8 {
                    break;
                }
                g = g.down();
            }
            // a level whose template is flat cannot be searched; stop at the last good one
            match Tpl::new(&g) {
                Some(t) => levels.push(t),
                None => {
                    break;
                }
            }
        }
        if levels.is_empty() || levels.first().map(|t| (t.w, t.h)) != Some((w, h)) {
            return None;
        }
        let radius = ((w.max(h) as f64 * 0.75).round() as i64).max(16);
        Some(Self { levels, frame: (frame.w, frame.h), top_left: Vec2::new(x0 as f64, y0 as f64), velocity: Vec2::new(0.0, 0.0), radius })
    }

    /// The template's centre in the last frame tracked (frame pixels).
    pub fn center(&self) -> Vec2 {
        let t = &self.levels[0];
        Vec2::new(self.top_left.x + (t.w as f64 - 1.0) * 0.5, self.top_left.y + (t.h as f64 - 1.0) * 0.5)
    }

    /// Find the object in the next frame. `None` when the best match is below [`MIN_ZNCC`] or
    /// the frame size changed.
    pub fn update(&mut self, frame: &Gray) -> Option<TemplateStep> {
        if (frame.w, frame.h) != self.frame || frame.px.len() != frame.w * frame.h {
            return None;
        }
        let pyr = frame.pyramid();
        let n = self.levels.len().min(pyr.len());
        if n == 0 {
            return None;
        }
        // where to look: the last top-left moved on at the last speed
        let guess = self.top_left + self.velocity;
        let coarse = n - 1;
        let scale = 1i64 << coarse;
        let (mut cx, mut cy) = ((guess.x / scale as f64).round() as i64, (guess.y / scale as f64).round() as i64);
        let mut reach = self.radius / scale + 1;
        let mut best = (f32::NEG_INFINITY, cx, cy);
        for l in (0..n).rev() {
            let (t, g) = (self.levels.get(l)?, pyr.get(l)?);
            best = (f32::NEG_INFINITY, cx, cy);
            for y in cy - reach..=cy + reach {
                for x in cx - reach..=cx + reach {
                    if let Some(s) = t.score(g, x, y)
                        && s > best.0
                    {
                        best = (s, x, y);
                    }
                }
            }
            if !best.0.is_finite() {
                return None;
            }
            cx = best.1 * 2;
            cy = best.2 * 2;
            reach = 2;
        }
        let (score, bx, by) = best;
        if score < MIN_ZNCC {
            return None;
        }
        // a parabola through the scores either side of the peak gives the fraction of a pixel
        let (t, g) = (self.levels.first()?, pyr.first()?);
        let fraction = |lo: Option<f32>, mid: f32, hi: Option<f32>| -> f64 {
            match (lo, hi) {
                (Some(a), Some(c)) => {
                    let d = a - 2.0 * mid + c;
                    if d < -1e-6 { (0.5 * f64::from(a - c) / f64::from(d)).clamp(-0.5, 0.5) } else { 0.0 }
                }
                _ => 0.0,
            }
        };
        let fx = fraction(t.score(g, bx - 1, by), score, t.score(g, bx + 1, by));
        let fy = fraction(t.score(g, bx, by - 1), score, t.score(g, bx, by + 1));
        let now = Vec2::new(bx as f64 + fx, by as f64 + fy);
        let moved = now - self.top_left;
        self.velocity = self.velocity * 0.5 + moved * 0.5;
        self.top_left = now;
        Some(TemplateStep { transform: Affine::translate(moved.x, moved.y), score })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(x: i64, y: i64) -> f32 {
        // splitmix64 finaliser: every output bit depends on every input bit
        let mut v = (x as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (y as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
        v = (v ^ (v >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        v = (v ^ (v >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        v ^= v >> 31;
        ((v >> 40) as f32) / (1u64 << 24) as f32
    }

    /// Smooth value noise at two scales, shifted by `(dx, dy)` (fractional): texture everywhere.
    fn picture(dx: f64, dy: f64) -> Gray {
        fn octave(u: f64, v: f64, cell: f64, seed: i64) -> f32 {
            let (fu, fv) = (u / cell, v / cell);
            let (iu, iv) = (fu.floor(), fv.floor());
            let (tu, tv) = ((fu - iu) as f32, (fv - iv) as f32);
            let (tu, tv) = (tu * tu * (3.0 - 2.0 * tu), tv * tv * (3.0 - 2.0 * tv));
            let h = |a: i64, b: i64| hash(iu as i64 + a + seed, iv as i64 + b);
            let top = h(0, 0) + (h(1, 0) - h(0, 0)) * tu;
            let bot = h(0, 1) + (h(1, 1) - h(0, 1)) * tu;
            top + (bot - top) * tv
        }
        let (w, h) = (160usize, 120usize);
        let mut px = Vec::with_capacity(w * h);
        for y in 0..h {
            for x in 0..w {
                let (u, v) = (x as f64 - dx, y as f64 - dy);
                px.push(0.2 + 0.4 * octave(u, v, 14.0, 0) + 0.25 * octave(u, v, 6.0, 1000) + 0.1 * octave(u, v, 3.0, 2000));
            }
        }
        Gray::new(w, h, px)
    }

    fn square(c: Vec2, r: f64) -> Vec<Vec2> {
        vec![Vec2::new(c.x - r, c.y - r), Vec2::new(c.x + r, c.y - r), Vec2::new(c.x + r, c.y + r), Vec2::new(c.x - r, c.y + r)]
    }

    #[test]
    fn finds_a_known_shift_to_a_fraction_of_a_pixel() {
        let a = picture(0.0, 0.0);
        let mut t = TemplateTracker::new(&a, &square(Vec2::new(80.0, 60.0), 24.0)).expect("tracker");
        for (dx, dy) in [(5.0, -3.0), (12.0, 7.0), (-9.0, 4.0), (3.4, -2.6)] {
            let mut t = TemplateTracker::new(&a, &square(Vec2::new(80.0, 60.0), 24.0)).expect("tracker");
            let step = t.update(&picture(dx, dy)).unwrap_or_else(|| panic!("lost at shift {dx},{dy}"));
            let p = step.transform.apply(Vec2::new(0.0, 0.0));
            assert!((p.x - dx).abs() < 0.35 && (p.y - dy).abs() < 0.35, "shift ({dx},{dy}) found as ({:.2},{:.2})", p.x, p.y);
            assert!(step.score > 0.9, "score {}", step.score);
        }
        // the same picture again: no motion
        let s = t.update(&a).expect("still");
        assert!(s.transform.apply(Vec2::new(0.0, 0.0)).length() < 0.2);
    }

    #[test]
    fn brightness_and_contrast_changes_do_not_matter() {
        let a = picture(0.0, 0.0);
        let mut t = TemplateTracker::new(&a, &square(Vec2::new(80.0, 60.0), 24.0)).expect("tracker");
        let mut b = picture(4.0, 2.0);
        b.px.iter_mut().for_each(|v| *v = *v * 0.6 + 0.2);
        let s = t.update(&b).expect("found");
        let p = s.transform.apply(Vec2::new(0.0, 0.0));
        assert!((p.x - 4.0).abs() < 0.4 && (p.y - 2.0).abs() < 0.4, "{p:?}");
    }

    #[test]
    fn a_different_picture_is_lost() {
        let a = picture(0.0, 0.0);
        let mut t = TemplateTracker::new(&a, &square(Vec2::new(80.0, 60.0), 24.0)).expect("tracker");
        let noise = Gray::new(160, 120, (0..160 * 120).map(|i| hash(i as i64, 7)).collect());
        assert!(t.update(&noise).is_none());
    }

    #[test]
    fn hostile_input_is_refused_not_a_panic() {
        let a = picture(0.0, 0.0);
        assert!(TemplateTracker::new(&a, &[]).is_none());
        assert!(TemplateTracker::new(&a, &square(Vec2::new(f64::NAN, 5.0), 10.0)).is_none());
        assert!(TemplateTracker::new(&a, &square(Vec2::new(80.0, 60.0), 0.5)).is_none(), "too small");
        assert!(TemplateTracker::new(&a, &square(Vec2::new(-50.0, 60.0), 20.0)).is_none(), "outside");
        assert!(TemplateTracker::new(&a, &square(Vec2::new(80.0, 60.0), 1e12)).is_none(), "huge");
        let flat = Gray::new(160, 120, vec![0.5; 160 * 120]);
        assert!(TemplateTracker::new(&flat, &square(Vec2::new(80.0, 60.0), 20.0)).is_none(), "flat");
        let mut t = TemplateTracker::new(&a, &square(Vec2::new(80.0, 60.0), 20.0)).expect("tracker");
        assert!(t.update(&Gray::new(10, 10, vec![0.0; 100])).is_none(), "other size");
    }
}
