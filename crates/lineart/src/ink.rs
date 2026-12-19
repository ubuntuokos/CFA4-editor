// Port of the geometry of lib/ink.ts from jdhruv14/line-art-animation (f9be4688), MIT, Copyright
// (c) 2026 JDhruv14. See crates/lineart/LICENSE-line-art-animation. CFA4 changes:
// GPL-3.0-or-later. The SVG/DOM half of the original (nodes, filters, the frame loop) is not
// ported: the renderer (L2/L3) draws the strokes this module describes.

//! Figure-space geometry and the path data of the pen-drawing primitives.
//!
//! A figure is drawn in its own space, about 95 units tall, feet on y = 120, facing +x, standing
//! at x = 40, and placed into the scene with [`place`]. Limbs are two open pen strokes either side
//! of a soft curve, paper between them: the signature of the style.

use crate::Vec2;

/// Pen weight in figure units.
pub const PEN: f64 = 1.35;
pub const PAPER: &str = "#fdfdfc";
pub const INK_DAY: &str = "#1c1c1c";
/// Ink is the current colour so a whole drawing retints with the palette.
pub const INK: &str = "currentColor";

/// `Number.prototype.toFixed(2)`: exact decimal expansion, ties away from zero, no "-0.00".
pub fn f(n: f64) -> String {
    if !n.is_finite() {
        return if n.is_nan() {
            "NaN".into()
        } else if n > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        };
    }
    if n == 0.0 {
        return "0.00".into();
    }
    // 60 fractional digits are the exact expansion of any f64 of the magnitudes drawn here;
    // round the digit string half up on the third decimal.
    let s = format!("{:.60}", n.abs());
    let Some((int, frac)) = s.split_once('.') else { return s };
    let digits: Vec<u8> = int.bytes().chain(frac.bytes().take(2)).collect();
    let round_up = frac.as_bytes().get(2).is_some_and(|&d| d >= b'5');
    let mut out = digits;
    if round_up {
        let mut i = out.len();
        loop {
            if i == 0 {
                out.insert(0, b'1');
                break;
            }
            i -= 1;
            if let Some(d) = out.get_mut(i) {
                if *d == b'9' {
                    *d = b'0';
                } else {
                    *d += 1;
                    break;
                }
            }
        }
    }
    let split = out.len().saturating_sub(2);
    let (a, b) = out.split_at(split);
    let body = format!("{}.{}", String::from_utf8_lossy(a), String::from_utf8_lossy(b));
    let neg = n < 0.0 && body.bytes().any(|c| c != b'0' && c != b'.');
    if neg { format!("-{body}") } else { body }
}

/// `"x y"` with both numbers through [`f`].
pub fn pt(p: Vec2) -> String {
    format!("{} {}", f(p[0]), f(p[1]))
}

/// Two-bone IK. `bend` = +1 puts the middle joint toward +x (knees), -1 toward -x.
pub fn joint(a: Vec2, b: Vec2, l1: f64, l2: f64, bend: i32) -> Vec2 {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let d = dx.hypot(dy).min(l1 + l2 - 0.01);
    let th = dy.atan2(dx);
    let al = ((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d)).clamp(-1.0, 1.0).acos();
    let c1 = [a[0] + l1 * (th - al).cos(), a[1] + l1 * (th - al).sin()];
    let c2 = [a[0] + l1 * (th + al).cos(), a[1] + l1 * (th + al).sin()];
    if (c1[0] - c2[0]) * f64::from(bend) > 0.0 { c1 } else { c2 }
}

/// The point `len` away at `deg` from straight down (forward is positive).
pub fn hang(from: Vec2, len: f64, deg: f64) -> Vec2 {
    let r = deg * std::f64::consts::PI / 180.0;
    [from[0] + len * r.sin(), from[1] + len * r.cos()]
}

/// Scene coordinates of a figure-local point (for glows or effects drawn outside the figure).
pub fn to_scene(x: f64, y: f64, dir: f64, lx: f64, ly: f64, s: f64) -> Vec2 {
    [x + dir * s * (lx - 40.0), y + s * (ly - 120.0)]
}

/// The transform that lands a figure's local (40, 120) on scene (`x`, `y`); `dir` ±1 mirrors it,
/// `s` scales it. SVG transform syntax, as the original sets it.
pub fn place(x: f64, y: f64, dir: f64, s: f64) -> String {
    format!("translate({} {}) scale({} {}) translate(-40 -120)", f(x), f(y), f(dir * s), f(s))
}

/// Path data of a limb: the paper fill, and the two open pen lines.
#[derive(Debug, Clone, PartialEq)]
pub struct LimbPaths {
    pub fill: String,
    pub a: String,
    pub b: String,
}

/// `joints` is `[start, end]` or `[start, bend, end]` (anything else yields empty paths).
/// `end_gap` is how far each pen line stops short at the far end; the original default is
/// `[0.4, 0.9]`. `pen` is the pen weight, normally [`PEN`].
pub fn limb(width: f64, joints: &[Vec2], end_gap: [f64; 2], pen: f64) -> LimbPaths {
    let (Some(&s), Some(&e)) = (joints.first(), joints.last()) else {
        return LimbPaths { fill: String::new(), a: String::new(), b: String::new() };
    };
    let half = (width - pen) / 2.0;
    let mut c = [(s[0] + e[0]) / 2.0, (s[1] + e[1]) / 2.0];
    if joints.len() == 3 {
        let m = joints[1];
        c = [m[0] + 0.55 * (m[0] - c[0]), m[1] + 0.55 * (m[1] - c[1])];
    }
    let p: Vec<Vec2> = (0..=16)
        .map(|i| {
            let t = f64::from(i) / 16.0;
            let u = 1.0 - t;
            [u * u * s[0] + 2.0 * u * t * c[0] + t * t * e[0], u * u * s[1] + 2.0 * u * t * c[1] + t * t * e[1]]
        })
        .collect();
    let last = p.len() - 1;
    let side = |sgn: f64| -> Vec<Vec2> {
        p.iter()
            .enumerate()
            .map(|(i, q0)| {
                let q = p[(i + 1).min(last)];
                let o = p[i.saturating_sub(1)];
                let (dx, dy) = (q[0] - o[0], q[1] - o[1]);
                let l = match dx.hypot(dy) {
                    0.0 => 1.0,
                    l => l,
                };
                [q0[0] - (dy / l) * half * sgn, q0[1] + (dx / l) * half * sgn]
            })
            .collect()
    };
    let (l, r) = (side(1.0), side(-1.0));
    let join = |v: &[Vec2]| v.iter().map(|&q| pt(q)).collect::<Vec<_>>().join("L");
    let cut = |v: &[Vec2], gap: f64| {
        // JS Math.round: half up
        let drop = ((gap * 2.0) + 0.5).floor().max(0.0) as usize;
        join(&v[..v.len().saturating_sub(drop)])
    };
    let r_rev: Vec<Vec2> = r.iter().rev().copied().collect();
    LimbPaths { fill: format!("M{}L{}Z", join(&l), join(&r_rev)), a: format!("M{}", cut(&l, end_gap[0])), b: format!("M{}", cut(&r, end_gap[1])) }
}

/// Shoe: a fat ink wedge at the ankle, pitched by `toe` degrees (toe down positive). Path data.
pub fn shoe(ankle: Vec2, toe: f64) -> String {
    let r = toe * std::f64::consts::PI / 180.0;
    let (c, sn) = (r.cos(), r.sin());
    let s = |x: f64, y: f64| -> Vec2 { [ankle[0] + x * c - y * sn, ankle[1] + x * sn + y * c] };
    format!(
        "M{} L{} Q{} {} L{} Q{} {}Z",
        pt(s(-1.6, -0.6)),
        pt(s(4.6, -0.2)),
        pt(s(6.6, 0.4)),
        pt(s(5.6, 1.6)),
        pt(s(-1.4, 1.5)),
        pt(s(-2.2, 0.5)),
        pt(s(-1.6, -0.6)),
    )
}
