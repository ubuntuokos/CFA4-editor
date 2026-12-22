// Port of lib/motion.ts from jdhruv14/line-art-animation (f9be4688), MIT, Copyright (c) 2026
// JDhruv14. See crates/lineart/LICENSE-line-art-animation. CFA4 changes: GPL-3.0-or-later.

//! The small physics that make things feel alive without looking procedural.
//!
//! Everything is deterministic: the only randomness is [`Seeded`], and springs and pendulums
//! integrate with the caller's fixed step ([`FIXED_DT`], 1/240 s, plan D4).

/// The fixed integration step (plan D4): bit-identical results for every playback path.
pub const FIXED_DT: f64 = 1.0 / 240.0;

pub fn clamp(x: f64, a: f64, b: f64) -> f64 {
    x.max(a).min(b)
}

pub fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

/// Smoothstep from `e0` to `e1`.
pub fn smooth(e0: f64, e1: f64, x: f64) -> f64 {
    let t = clamp((x - e0) / (e1 - e0), 0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn ease(t: f64) -> f64 {
    smooth(0.0, 1.0, t)
}

/// Minimum-jerk interpolation, `s` in 0..1.
pub fn min_jerk(s: f64) -> f64 {
    s * s * s * (10.0 - 15.0 * s + 6.0 * s * s)
}

/// Layered sines: organic drift for idle motion that does not read as a loop.
pub fn wobble(t: f64, k: f64) -> f64 {
    (t * 1.3 * k).sin() * 0.6 + (t * 2.7 * k + 1.7).sin() * 0.3 + (t * 5.1 * k + 4.1).sin() * 0.1
}

/// Seeded random for static drawing, so a scene looks the same on every load.
#[derive(Debug, Clone)]
pub struct Seeded {
    s: u64,
}

impl Seeded {
    const MODULUS: u64 = 2_147_483_647;

    /// Any seed is accepted; it is folded into the generator's valid range 1..modulus-1 (the
    /// original would get stuck at 0 for a zero seed).
    pub fn new(seed: u64) -> Self {
        let m = seed % Self::MODULUS;
        Self { s: if m == 0 { 1 } else { m } }
    }

    /// The next value in `a..b`.
    pub fn range(&mut self, a: f64, b: f64) -> f64 {
        self.s = (self.s * 16807) % Self::MODULUS;
        a + ((self.s - 1) as f64 / 2_147_483_646.0) * (b - a)
    }

    /// The next value in `0..1`.
    #[allow(clippy::should_implement_trait)] // not an Iterator: infinite, and `range` is the primitive
    pub fn next(&mut self) -> f64 {
        self.range(0.0, 1.0)
    }
}

/// Damped spring toward a moving target: sleeves, bags, ears, arms swinging opposite the legs.
#[derive(Debug, Clone)]
pub struct Spring {
    pub stiffness: f64,
    pub damping: f64,
    pub x: f64,
    pub v: f64,
}

impl Spring {
    pub fn new(stiffness: f64, damping: f64, x: f64) -> Self {
        Self { stiffness, damping, x, v: 0.0 }
    }

    pub fn step(&mut self, target: f64, dt: f64) -> f64 {
        self.v += (self.stiffness * (target - self.x) - self.damping * self.v) * dt;
        self.x += self.v * dt;
        self.x
    }

    pub fn kick(&mut self, v: f64) {
        self.v += v;
    }
}

/// Pendulum (angle in radians) for hanging things: lanterns, curtains, a briefcase.
#[derive(Debug, Clone)]
pub struct Pendulum {
    pub stiffness: f64,
    pub damping: f64,
    pub a: f64,
    pub v: f64,
}

impl Pendulum {
    pub fn new(stiffness: f64, damping: f64, a: f64) -> Self {
        Self { stiffness, damping, a, v: 0.0 }
    }

    /// `force` is this step's push: wind, the carrier's acceleration, a click.
    pub fn step(&mut self, force: f64, dt: f64) -> f64 {
        self.v += (-self.a * self.stiffness + force - self.v * self.damping) * dt;
        self.a += self.v * dt;
        self.a
    }

    pub fn kick(&mut self, v: f64) {
        self.v += v;
    }
}

/// Wind: a slow breeze plus gusts. The original feeds gusts from pointer movement; here the
/// caller calls [`Wind::gust`] (the Qt6 panel, L5, translates pointer events).
#[derive(Debug, Clone)]
pub struct Wind {
    pub value: f64,
    base: f64,
    aim: f64,
}

impl Wind {
    pub fn new(base: f64) -> Self {
        Self { value: base, base, aim: base }
    }

    /// Advance to time `t` (seconds). `value` stays within about -2.4..2.4.
    pub fn step(&mut self, t: f64) -> f64 {
        self.aim = lerp(self.aim, self.base + 0.25 * (t * 0.21).sin() + 0.15 * (t * 0.67).sin(), 0.012);
        self.value = lerp(self.value, self.aim, 0.05);
        self.value
    }

    /// A sideways swipe of `dx` pixels over `dt_ms` milliseconds.
    pub fn gust(&mut self, dx: f64, dt_ms: f64) {
        self.aim = clamp(self.aim + (dx / dt_ms.max(8.0)) * 0.8, -2.4, 2.4);
    }
}

/// Where a [`sequence`] is: blending from pose `from` to pose `to`, `u` of the way.
#[derive(Debug, Clone, PartialEq)]
pub struct SequenceStep<'a> {
    pub from: &'a str,
    pub to: &'a str,
    pub u: f64,
}

/// A timed sequence of named poses for an interaction (sleep, sit, stretch …). `None` when `t`
/// is outside the sequence.
pub fn sequence<'a>(steps: &'a [(&'a str, f64)], t: f64) -> Option<SequenceStep<'a>> {
    let total: f64 = steps.iter().map(|s| s.1).sum();
    if !(0.0..total).contains(&t) {
        return None;
    }
    let mut acc = 0.0;
    let mut prev = steps.first()?.0;
    for &(name, d) in steps {
        if t < acc + d {
            return Some(SequenceStep { from: prev, to: name, u: (t - acc) / d });
        }
        acc += d;
        prev = name;
    }
    None
}

/// Periodic Catmull-Rom through `[time, value]` keys: the place for keyed or measured poses.
#[derive(Debug, Clone)]
pub struct Curve {
    keys: Vec<[f64; 2]>,
    period: f64,
}

impl Curve {
    /// `keys` must be sorted by time; a curve with fewer than two keys is a constant.
    pub fn new(keys: &[[f64; 2]], period: f64) -> Self {
        Self { keys: keys.to_vec(), period }
    }

    pub fn at(&self, x: f64) -> f64 {
        let n = self.keys.len();
        if n == 0 {
            return 0.0;
        }
        if n == 1 || self.period <= 0.0 || self.period.is_nan() || !x.is_finite() {
            return self.keys.first().map_or(0.0, |k| k[1]);
        }
        let period = self.period;
        let x = ((x % period) + period) % period;
        let mut i = n - 1;
        for (j, k) in self.keys.iter().enumerate() {
            if k[0] <= x {
                i = j;
            }
        }
        let ni = n as i64;
        let k = |j: i64| -> [f64; 2] {
            let w = j.div_euclid(ni) as f64;
            let e = self.keys.get(j.rem_euclid(ni) as usize).copied().unwrap_or([0.0, 0.0]);
            [e[0] + w * period, e[1]]
        };
        let i = i as i64;
        let (p0, p1, p2, p3) = (k(i - 1), k(i), k(i + 1), k(i + 2));
        let span = p2[0] - p1[0];
        let u = (x - p1[0]) / span;
        let m1 = ((p2[1] - p0[1]) / (p2[0] - p0[0])) * span;
        let m2 = ((p3[1] - p1[1]) / (p3[0] - p1[0])) * span;
        let (u2, u3) = (u * u, u * u * u);
        (2.0 * u3 - 3.0 * u2 + 1.0) * p1[1] + (u3 - 2.0 * u2 + u) * m1 + (-2.0 * u3 + 3.0 * u2) * p2[1] + (u3 - u2) * m2
    }
}
