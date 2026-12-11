//! Per-character animation (F10-C18c): letters, words or lines move, scale, turn and fade in one
//! after another as a progress value runs from 0 to 1.
//!
//! Every unit starts in a *start state* (offset, scale, rotation, opacity) and eases to the text
//! as laid out. `progress` 0 shows every unit in its start state, 1 shows the text as it is.
//! `overlap` 0 animates the units one after another, 1 animates them all together. The order runs
//! forwards, backwards, from the centre outwards, or in a fixed pseudo-random order.
//!
//! The effects work on the laid-out glyph outlines, so shaping, line breaks and style runs stay;
//! each glyph turns and scales about the centre of its own outline. A [`WarpFrame`] is applied
//! after the per-glyph movement, so animated letters follow an arc or a perspective. Underlines
//! and strikethroughs stay where they are.

use crate::layout::Layout;
use crate::raster::{Mask, Path, Xform, apply, compose, fill_into, xform_scale};
use crate::render::glyph_path;
use crate::warp::WarpFrame;

/// Largest start-state scale (×).
pub const MAX_SCALE: f32 = 100.0;
/// Opacity levels per-glyph fades are drawn in.
const ALPHA_LEVELS: f32 = 32.0;

/// What moves as one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Letter,
    Word,
    Line,
}

/// The order the units animate in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    Forward,
    Backward,
    FromCenter,
    Random,
}

/// The settings of a per-character animation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CharAnim {
    pub unit: Unit,
    pub order: Order,
    /// 0 every unit in its start state … 1 the text as laid out.
    pub progress: f32,
    /// 0 one unit after another … 1 all together.
    pub overlap: f32,
    /// Start-state offset in layer pixels.
    pub offset: (f32, f32),
    /// Start-state scale (1 = unchanged).
    pub scale: f32,
    /// Start-state rotation in degrees (clockwise on screen).
    pub rotation: f32,
    /// Start-state opacity (0 transparent … 1 opaque).
    pub opacity: f32,
}

/// The state of one glyph: moved by (`dx`, `dy`) layer pixels, scaled and turned (degrees) about
/// its centre, and faded to `alpha`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlyphFx {
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    pub rotation: f32,
    pub alpha: f32,
}

impl GlyphFx {
    /// The glyph as laid out.
    pub const NONE: GlyphFx = GlyphFx { dx: 0.0, dy: 0.0, scale: 1.0, rotation: 0.0, alpha: 1.0 };
}

fn finite(v: f32, or: f32) -> f32 {
    if v.is_finite() { v } else { or }
}

fn is_space(text: &str, cluster: usize) -> bool {
    text.get(cluster..).and_then(|s| s.chars().next()).is_none_or(char::is_whitespace)
}

/// The unit each glyph belongs to, and the number of units. Spaces belong to the unit before
/// them (they draw nothing).
pub fn units(l: &Layout, text: &str, unit: Unit) -> (Vec<usize>, usize) {
    let mut idx = Vec::with_capacity(l.glyphs.len());
    let line_of = |gi: usize| l.lines.iter().position(|ln| ln.glyphs.contains(&gi)).unwrap_or(0);
    let mut count = 0usize;
    let mut prev_space = true;
    let mut prev_line = usize::MAX;
    for (gi, g) in l.glyphs.iter().enumerate() {
        let space = is_space(text, g.cluster);
        let line = line_of(gi);
        let starts = match unit {
            Unit::Letter => !space,
            Unit::Word => !space && (prev_space || line != prev_line),
            Unit::Line => line != prev_line,
        };
        if starts || count == 0 {
            count += 1;
        }
        idx.push(count - 1);
        prev_space = space;
        prev_line = line;
    }
    (idx, count)
}

/// A fixed pseudo-random value in 0..1 for unit `i` (the same on every frame and machine).
fn shuffle(i: usize) -> f32 {
    let mut x = (i as u64).wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// How far (0 start state … 1 done) unit `i` of `n` has animated.
pub fn unit_progress(a: &CharAnim, i: usize, n: usize) -> f32 {
    let n = n.max(1);
    let p = finite(a.progress, 1.0).clamp(0.0, 1.0);
    let o = finite(a.overlap, 1.0).clamp(0.0, 1.0);
    let last = (n - 1) as f32;
    let k = if n == 1 {
        0.0
    } else {
        match a.order {
            Order::Forward => i as f32 / last,
            Order::Backward => (last - i as f32) / last,
            Order::FromCenter => ((2.0 * i as f32 - last).abs() / last).clamp(0.0, 1.0),
            Order::Random => shuffle(i),
        }
    };
    let w = 1.0 / (1.0 + last * (1.0 - o));
    let local = ((p - k * (1.0 - w)) / w).clamp(0.0, 1.0);
    // ease in and out
    local * local * (3.0 - 2.0 * local)
}

/// The state of every glyph of `l` (set from `text`) under the animation.
pub fn glyph_fx(l: &Layout, text: &str, a: &CharAnim) -> Vec<GlyphFx> {
    let (idx, n) = units(l, text, a.unit);
    let off = (finite(a.offset.0, 0.0), finite(a.offset.1, 0.0));
    let scale = finite(a.scale, 1.0).clamp(0.0, MAX_SCALE);
    let rot = finite(a.rotation, 0.0);
    let op = finite(a.opacity, 1.0).clamp(0.0, 1.0);
    idx.iter()
        .map(|&i| {
            let f = 1.0 - unit_progress(a, i, n);
            GlyphFx { dx: off.0 * f, dy: off.1 * f, scale: 1.0 + (scale - 1.0) * f, rotation: rot * f, alpha: 1.0 + (op - 1.0) * f }
        })
        .collect()
}

/// How far (layer pixels) the animated glyphs can reach beyond the laid-out text.
pub fn reach(l: &Layout, fx: &[GlyphFx]) -> f32 {
    let size = l.glyphs.iter().map(|g| g.size).fold(0.0f32, f32::max);
    fx.iter().map(|f| f.dx.abs().max(f.dy.abs()) + size * f.scale.max(1.0) * if f.rotation != 0.0 { 1.5 } else { 1.0 }).fold(0.0f32, f32::max)
}

/// Add the coverage of the animated glyphs (style `run`, all with None) and the layout's
/// underlines under `m` into `out`, whose pixel (0, 0) is device pixel `origin`. A `warp` bends
/// them after the per-glyph movement. Glyphs without an entry in `fx` are drawn as laid out.
pub fn draw_run(l: &Layout, fx: &[GlyphFx], warp: Option<&WarpFrame>, m: &Xform, out: &mut Mask, origin: (i32, i32), run: Option<u16>) {
    let s = xform_scale(m).max(1e-6);
    // scaled layer space → device
    let to_dev = compose(m, &[1.0 / s, 0.0, 0.0, 1.0 / s, 0.0, 0.0]);
    let finish = |p: &mut Path| match warp {
        Some(w) => w.warp_scaled(p, s, m),
        None => p.transform(&to_dev),
    };
    let mut levels: Vec<(u16, Path)> = Vec::new();
    for (gi, g) in l.glyphs.iter().enumerate() {
        if run.is_some_and(|r| r != g.run) {
            continue;
        }
        let f = fx.get(gi).copied().unwrap_or(GlyphFx::NONE);
        let level = (finite(f.alpha, 1.0).clamp(0.0, 1.0) * ALPHA_LEVELS).round() as u16;
        if level == 0 || f.scale <= 0.0 {
            continue;
        }
        let mut p = glyph_path(g, &[s, 0.0, 0.0, s, g.x * s, g.y * s]);
        if f != GlyphFx::NONE
            && let Some((x0, y0, x1, y1)) = p.bounds()
        {
            let (cx, cy) = ((x0 + x1) * 0.5, (y0 + y1) * 0.5);
            let (sin, cos) = finite(f.rotation, 0.0).to_radians().sin_cos();
            let k = finite(f.scale, 1.0).clamp(0.0, MAX_SCALE);
            let (tx, ty) = (cx + finite(f.dx, 0.0) * s, cy + finite(f.dy, 0.0) * s);
            // about the glyph's centre: scale, turn, then move
            let t: Xform = [k * cos, k * sin, -k * sin, k * cos, tx, ty];
            for c in &mut p.contours {
                for q in c.iter_mut() {
                    *q = apply(&t, q.0 - cx, q.1 - cy);
                }
            }
        }
        match levels.iter_mut().find(|(lv, _)| *lv == level) {
            Some((_, acc)) => acc.extend(&p),
            None => levels.push((level, p)),
        }
    }
    for (level, mut p) in levels {
        finish(&mut p);
        if level as f32 >= ALPHA_LEVELS {
            fill_into(&p, out, -origin.0 as f32, -origin.1 as f32);
        } else {
            let mut faded = Mask::new(out.w, out.h);
            fill_into(&p, &mut faded, -origin.0 as f32, -origin.1 as f32);
            let k = level as f32 / ALPHA_LEVELS;
            for (d, v) in out.a.iter_mut().zip(&faded.a) {
                *d = (*d + v * k).min(1.0);
            }
        }
    }
    let mut under = Path::new();
    for (i, u) in l.underlines.iter().enumerate() {
        if run.is_none_or(|r| l.underline_runs.get(i).copied().unwrap_or(0) == r) {
            under.extend(&Path::rect(u[0] * s, u[1] * s, u[2] * s, u[3] * s));
        }
    }
    if !under.is_empty() {
        finish(&mut under);
        fill_into(&under, out, -origin.0 as f32, -origin.1 as f32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{ParagraphStyle, TextStyle, layout};

    fn anim(unit: Unit, order: Order, progress: f32, overlap: f32) -> CharAnim {
        CharAnim { unit, order, progress, overlap, offset: (0.0, 0.0), scale: 1.0, rotation: 0.0, opacity: 0.0 }
    }

    #[test]
    fn letters_words_and_lines() {
        let text = "AB CD\nEF";
        let l = layout(text, &TextStyle { size: 40.0, ..Default::default() }, &ParagraphStyle::default());
        let letters = units(&l, text, Unit::Letter);
        assert_eq!(letters.1, 6, "{letters:?}");
        let words = units(&l, text, Unit::Word);
        assert_eq!(words.1, 3, "{words:?}");
        let lines = units(&l, text, Unit::Line);
        assert_eq!(lines.1, 2, "{lines:?}");
        assert_eq!(units(&l, "", Unit::Word).0.len(), l.glyphs.len());
    }

    #[test]
    fn progress_runs_the_units_in_order() {
        let a = anim(Unit::Letter, Order::Forward, 0.5, 0.0);
        let (first, mid, last) = (unit_progress(&a, 0, 5), unit_progress(&a, 2, 5), unit_progress(&a, 4, 5));
        assert!(first == 1.0 && last == 0.0 && mid > 0.0 && mid < 1.0, "{first} {mid} {last}");
        for i in 0..5 {
            assert_eq!(unit_progress(&anim(Unit::Letter, Order::Forward, 0.0, 0.3), i, 5), 0.0);
            assert_eq!(unit_progress(&anim(Unit::Letter, Order::Forward, 1.0, 0.3), i, 5), 1.0);
        }
        let back = anim(Unit::Letter, Order::Backward, 0.5, 0.0);
        assert_eq!((unit_progress(&back, 0, 5), unit_progress(&back, 4, 5)), (0.0, 1.0));
        let centre = anim(Unit::Letter, Order::FromCenter, 0.3, 0.0);
        assert!(unit_progress(&centre, 2, 5) > unit_progress(&centre, 0, 5));
        // all together: every unit at the same point
        let together = anim(Unit::Letter, Order::Random, 0.4, 1.0);
        let v: Vec<f32> = (0..5).map(|i| unit_progress(&together, i, 5)).collect();
        assert!(v.windows(2).all(|w| w[0] == w[1]), "{v:?}");
        // hostile values
        let bad = CharAnim { progress: f32::NAN, overlap: f32::INFINITY, scale: f32::NAN, ..anim(Unit::Letter, Order::Forward, 0.0, 0.0) };
        assert_eq!(unit_progress(&bad, 3, 0), 1.0);
    }

    #[test]
    fn faded_and_moved_letters_draw() {
        let text = "FADE";
        let l = layout(text, &TextStyle { size: 60.0, ..Default::default() }, &ParagraphStyle::default());
        let m: Xform = [1.0, 0.0, 0.0, 1.0, 20.0, 100.0];
        let ink = |fx: &[GlyphFx]| {
            let mut out = Mask::new(400, 200);
            draw_run(&l, fx, None, &m, &mut out, (0, 0), None);
            out
        };
        let full = ink(&[]);
        let total: f32 = full.a.iter().sum();
        let mut plain = Mask::new(400, 200);
        crate::render::draw(&l, &m, &mut plain, (0, 0));
        let plain_total: f32 = plain.a.iter().sum();
        assert!((total - plain_total).abs() / plain_total < 0.02, "{total} vs {plain_total}");
        let half = vec![GlyphFx { alpha: 0.5, ..GlyphFx::NONE }; l.glyphs.len()];
        let h: f32 = ink(&half).a.iter().sum();
        assert!((h / total - 0.5).abs() < 0.03, "{}", h / total);
        let gone = vec![GlyphFx { alpha: 0.0, ..GlyphFx::NONE }; l.glyphs.len()];
        assert_eq!(ink(&gone).a.iter().sum::<f32>(), 0.0);
        // moved down by 50 px: the ink's top row moves with it
        let top = |mk: &Mask| (0..mk.h).find(|&y| (0..mk.w).any(|x| mk.get(x, y) > 0.5)).unwrap();
        let down = vec![GlyphFx { dy: 50.0, ..GlyphFx::NONE }; l.glyphs.len()];
        assert_eq!(top(&ink(&down)), top(&full) + 50);
        let fx = glyph_fx(&l, text, &CharAnim { offset: (0.0, 50.0), ..anim(Unit::Letter, Order::Forward, 0.0, 0.0) });
        assert!(fx.iter().all(|f| f.dy == 50.0 && f.alpha == 0.0));
        assert!(reach(&l, &fx) >= 50.0);
    }
}
