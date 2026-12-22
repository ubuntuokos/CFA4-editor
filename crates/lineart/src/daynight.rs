// Port of lib/daynight.ts from jdhruv14/line-art-animation (f9be4688), MIT, Copyright (c) 2026
// JDhruv14. See crates/lineart/LICENSE-line-art-animation. CFA4 changes: GPL-3.0-or-later.

//! Time-of-day palette for line-art scenes. `tau` in 0..1: 0 midnight, 0.25 dawn, 0.5 noon,
//! 0.75 dusk. Day is dark ink on warm paper; night inverts it: pale ink on indigo paper, with warm
//! light from windows and lanterns.

use crate::motion::smooth;

pub type Rgb = [f64; 3];
/// A cyclic colour ramp: `(position, "#rrggbb")`, positions ascending.
pub type Ramp = &'static [(f64, &'static str)];

/// Parse `#rrggbb`. `None` if it is not that shape.
pub fn to_rgb(hex: &str) -> Option<Rgb> {
    let b = hex.strip_prefix('#')?;
    if b.len() != 6 || !b.is_ascii() {
        return None;
    }
    let ch = |i: usize| u8::from_str_radix(b.get(i..i + 2)?, 16).ok().map(f64::from);
    Some([ch(0)?, ch(2)?, ch(4)?])
}

/// CSS `rgb(r,g,b)`, channels rounded half up like `Math.round`.
pub fn rgb(c: Rgb) -> String {
    let r = |v: f64| (v + 0.5).floor() as i64;
    format!("rgb({},{},{})", r(c[0]), r(c[1]), r(c[2]))
}

pub fn mix(a: Rgb, b: Rgb, t: f64) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn lum(c: Rgb) -> f64 {
    (0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]) / 255.0
}

/// Sample a cyclic colour ramp at `u` (any real; it wraps). An empty ramp is black.
pub fn ramp(keys: Ramp, u: f64) -> Rgb {
    let n = keys.len();
    let Some(&(_, last)) = keys.last() else { return [0.0; 3] };
    let u = ((u % 1.0) + 1.0) % 1.0;
    let mut i = n - 1;
    for (j, k) in keys.iter().enumerate() {
        if k.0 <= u {
            i = j;
        }
    }
    let (p0, c0) = keys.get(i).copied().unwrap_or((0.0, last));
    let (p1, c1) = keys.get((i + 1) % n).copied().unwrap_or((0.0, last));
    let span = (if i + 1 < n { p1 } else { p1 + 1.0 }) - p0;
    let mut x = u - p0;
    if x < 0.0 {
        x += 1.0;
    }
    mix(to_rgb(c0).unwrap_or([0.0; 3]), to_rgb(c1).unwrap_or([0.0; 3]), smooth(0.0, 1.0, x / span))
}

pub const SKY_TOP: Ramp = &[
    (0.0, "#0d1222"),
    (0.19, "#131a30"),
    (0.235, "#3d4066"),
    (0.27, "#cfd8e2"),
    (0.33, "#f3f2ee"),
    (0.5, "#f6f5f1"),
    (0.68, "#f3eee4"),
    (0.735, "#e3c6a6"),
    (0.762, "#5a5279"),
    (0.8, "#1b2140"),
    (0.86, "#0d1222"),
];
pub const SKY_BOTTOM: Ramp = &[
    (0.0, "#1a2240"),
    (0.19, "#283050"),
    (0.235, "#d49884"),
    (0.27, "#f3d0b3"),
    (0.33, "#faf6ee"),
    (0.5, "#fcfbf7"),
    (0.68, "#f9efdc"),
    (0.735, "#f0a379"),
    (0.762, "#d47f68"),
    (0.8, "#383a60"),
    (0.86, "#1a2240"),
];
pub const PAPERS: Ramp = &[
    (0.0, "#1a2036"),
    (0.19, "#1f263e"),
    (0.235, "#4a4561"),
    (0.27, "#ede4d8"),
    (0.33, "#fbf8f1"),
    (0.5, "#fdfcf8"),
    (0.68, "#faf4e8"),
    (0.735, "#f0dbc4"),
    (0.756, "#5d5571"),
    (0.8, "#262c48"),
    (0.86, "#1a2036"),
];
const INK_DARK: Rgb = [28.0, 28.0, 28.0]; // #1c1c1c
const INK_LIGHT: Rgb = [239.0, 230.0, 207.0]; // #efe6cf

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Palette {
    pub top: Rgb,
    pub bottom: Rgb,
    pub paper: Rgb,
    pub ink: Rgb,
    /// 0 day ink … 1 night ink: darkens flat colours at night.
    pub ink_t: f64,
    /// 0 bright day … 1 dark. Give each light its own threshold so they come on one by one.
    pub lamp: f64,
    /// Stars, moon glow, fireflies.
    pub night: f64,
    /// Warm horizon light around dawn and dusk.
    pub sunset: f64,
}

pub fn palette(tau: f64) -> Palette {
    let (top, bottom, paper) = (ramp(SKY_TOP, tau), ramp(SKY_BOTTOM, tau), ramp(PAPERS, tau));
    let l = lum(paper);
    let ink_t = smooth(0.56, 0.36, l);
    Palette {
        top,
        bottom,
        paper,
        ink_t,
        ink: mix(INK_DARK, INK_LIGHT, ink_t),
        lamp: smooth(0.78, 0.4, l),
        night: smooth(0.42, 0.1, lum(top)),
        sunset: (smooth(0.67, 0.735, tau) * smooth(0.79, 0.745, tau)).max(smooth(0.215, 0.245, tau) * smooth(0.3, 0.26, tau)),
    }
}

/// Darken a flat colour (clothes, props) toward night so it sits in the inverted palette. A
/// colour that is not `#rrggbb` is returned unchanged.
pub fn night_tint(colour: &str, p: &Palette, amount: f64) -> String {
    let Some(c) = to_rgb(colour) else { return colour.to_string() };
    rgb(mix(c, mix(c, [12.0, 16.0, 30.0], 0.6), p.ink_t * amount))
}
