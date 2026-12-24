//! HDR Vivid tone mapping curves (T/UWA 005.1-2022 section 9.2 and 9.3): the base curve, the linear
//! segment and the cubic spline intervals as pure functions of `f64` values in the PQ domain.
//!
//! Every function is total: a degenerate parameter set (a zero or negative denominator, a zero-width
//! interval, a non-finite number) gives `0.0` or `None`, never a panic or a NaN. The curves are
//! written from the standard's text and formulas only (clean room); the open points of the
//! text are listed in this crate's README.
//!
//! `build_tone_curve` assembles them into one `ToneCurve` (which parameter set feeds which interval);
//! the pixel application is in the module that applies the curve to frames.

use crate::{BaseParams, Body, Spline, ToneParams};

/// Replaces a non-finite value with `0.0`.
fn fin(x: f64) -> f64 {
    if x.is_finite() { x } else { 0.0 }
}

/// SMPTE ST 2084 EOTF: a PQ-coded value in `0..=1` to the linear value as a fraction of 10000 cd/m2.
pub fn pq_eotf(e: f64) -> f64 {
    const M1: f64 = 2610.0 / 16384.0;
    const M2: f64 = 2523.0 / 4096.0 * 128.0;
    const C1: f64 = 3424.0 / 4096.0;
    const C2: f64 = 2413.0 / 4096.0 * 32.0;
    const C3: f64 = 2392.0 / 4096.0 * 32.0;
    if !e.is_finite() {
        return 0.0;
    }
    let p = e.clamp(0.0, 1.0).powf(1.0 / M2);
    let num = (p - C1).max(0.0);
    let den = C2 - C3 * p;
    if den <= 0.0 { 1.0 } else { fin((num / den).powf(1.0 / M1)) }
}

/// The base curve `H(L) = m_a * ((m_p L^m_n) / ((K1 m_p - K2) L^m_n + K3))^m_m + m_b` (formula 16).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BaseCurve {
    pub m_p: f64,
    pub m_m: f64,
    pub m_n: f64,
    pub m_a: f64,
    pub m_b: f64,
    pub k1: f64,
    pub k2: f64,
    pub k3: f64,
}

impl BaseCurve {
    /// The shape `f(L)` without the gain and the offset (formula 20).
    pub fn shape(&self, l: f64) -> f64 {
        let ln = fin(l).max(0.0).powf(self.m_n);
        let den = (self.k1 * self.m_p - self.k2) * ln + self.k3;
        if den <= 0.0 || !den.is_finite() {
            return 0.0;
        }
        fin((self.m_p * ln / den).powf(self.m_m))
    }

    /// `H(L)`.
    pub fn eval(&self, l: f64) -> f64 {
        fin(self.m_a * self.shape(l) + self.m_b)
    }

    /// The first derivative `H'(L)` (formulas 47 and 61, written in the equivalent form
    /// `m_a m_m m_p K3 m_n L^(m_n-1) u^(m_m-1) / den^2`); `0.0` at `L <= 0`.
    pub fn derivative(&self, l: f64) -> f64 {
        let l = fin(l);
        if l <= 0.0 {
            return 0.0;
        }
        let ln = l.powf(self.m_n);
        let den = (self.k1 * self.m_p - self.k2) * ln + self.k3;
        if den <= 0.0 || self.m_p <= 0.0 || !den.is_finite() {
            return 0.0;
        }
        let u = self.m_p * ln / den;
        fin(self.m_a * self.m_m * self.m_p * self.k3 * self.m_n * l.powf(self.m_n - 1.0) * u.powf(self.m_m - 1.0) / (den * den))
    }

    /// The curve with `m_a` chosen so that `max_source` maps to `max_display` (formulas 21 and 25).
    pub fn with_gain_for(mut self, max_display: f64, min_display: f64, max_source: f64) -> Self {
        let f = self.shape(max_source);
        self.m_a = if f > 0.0 { fin((max_display - min_display) / f) } else { 0.0 };
        self
    }

    /// The curve of the transmitted parameter set (`*_0`), or `None` for a reserved `K3`.
    pub fn from_stream(p: &BaseParams, maximum_maxrgb: f64) -> Option<Self> {
        let k3 = match p.k3 {
            1 => 1.0,
            2 => maximum_maxrgb,
            _ => return None,
        };
        if p.k1 > 1 || p.k2 > 1 {
            return None;
        }
        Some(Self {
            m_p: p.m_p_value(),
            m_m: p.m_m_value(),
            m_n: p.m_n_value(),
            m_a: p.m_a_value(),
            m_b: p.m_b_value(),
            k1: f64::from(p.k1),
            k2: f64::from(p.k2),
            k3,
        })
    }
}

/// The statistics of one frame, each in the PQ domain `0..=1` (`v / 4095`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MaxrgbStats {
    pub min: f64,
    pub avg: f64,
    pub var: f64,
    pub max: f64,
}

impl MaxrgbStats {
    pub fn from_body(b: &Body) -> Self {
        Self { min: Body::pq(b.minimum_maxrgb_pq), avg: Body::pq(b.average_maxrgb_pq), var: Body::pq(b.variance_maxrgb_pq), max: Body::pq(b.maximum_maxrgb_pq) }
    }
}

/// The display side of a tone mapping, in the PQ domain.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayContext {
    /// `MaxDisplayPQ`: the maximum luminance of the display.
    pub max_display_pq: f64,
    /// `MinDisplayPQ`: the minimum luminance of the display (0 by default).
    pub min_display_pq: f64,
    /// `MaxRefDisplay`: `max_display_mastering_luminance` converted to PQ.
    pub max_ref_display_pq: f64,
}

/// The preset values of the standard (their defaults), kept together so a later stage can vary them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Presets {
    /// `P_valueH0`, `P_valueL0`, `TPH0`, `TPL0` (formula 18).
    pub p_value_h0: f64,
    pub p_value_l0: f64,
    pub tph0: f64,
    pub tpl0: f64,
    /// `P_deltaH1`, `P_deltaL1`, `TPH1`, `TPL1` (formula 19).
    pub p_delta_h1: f64,
    pub p_delta_l1: f64,
    pub tph1: f64,
    pub tpl1: f64,
    /// Exponents `N` of `g0`, `g1`, `g2`, `g3` (`y = x^N`).
    pub g0: f64,
    pub g1: f64,
    pub g2: f64,
    pub g3: f64,
    /// Weights `A` and `B` of formula 22 and the minimum `MIN` of formula 23.
    pub weight_a: f64,
    pub weight_b: f64,
    pub min_max_lum: f64,
    /// Exponent `N` of the delta adjustment (9.2.4, 9.2.5).
    pub delta_exp: f64,
    /// Linear segment (9.3.2.1): `HLMAXH2`, `HLMAXL2`, `TdmaxL2`, `TdmaxH2`, `AVMAXH3`, `AVMAXL3`, `SdmaxL3`, `SdmaxH3`.
    pub hlmaxh2: f64,
    pub hlmaxl2: f64,
    pub tdmaxl2: f64,
    pub tdmaxh2: f64,
    pub avmaxh3: f64,
    pub avmaxl3: f64,
    pub sdmaxl3: f64,
    pub sdmaxh3: f64,
    /// Exponents `N1` and `N2` of formulas 32 and 33.
    pub n1: f64,
    pub n2: f64,
    /// Cubic interval 1 (9.3.3.1): the offset `B` and the weights `C` and `D` of formulas 37 and 38.
    pub cubic_b: f64,
    pub cubic_c: f64,
    pub cubic_d: f64,
}

impl Default for Presets {
    fn default() -> Self {
        Self {
            p_value_h0: 3.5,
            p_value_l0: 4.0,
            tph0: 0.6,
            tpl0: 0.3,
            p_delta_h1: 0.6,
            p_delta_l1: 0.0,
            tph1: 0.9,
            tpl1: 0.75,
            g0: 1.0,
            g1: 1.0,
            g2: 1.0,
            g3: 1.0,
            weight_a: 0.4,
            weight_b: 0.2,
            min_max_lum: 0.5081,
            delta_exp: 0.5,
            hlmaxh2: 0.6,
            hlmaxl2: 0.3,
            tdmaxl2: 0.1,
            tdmaxh2: 0.25,
            avmaxh3: 0.6,
            avmaxl3: 0.3,
            sdmaxl3: 0.96,
            sdmaxh3: 1.0,
            n1: 1.0,
            n2: 1.0,
            cubic_b: 0.15,
            cubic_c: 0.5,
            cubic_d: 0.5,
        }
    }
}

/// The three-way blend used by formulas 18, 19, 27 and 28: `val_hi` above `hi`, `val_lo` below `lo`,
/// and `val_hi g(w) + val_lo (1 - g(w))` with `w = (v - lo) / (hi - lo)` and `g(x) = x^exp` between.
fn band(v: f64, lo: f64, hi: f64, val_hi: f64, val_lo: f64, exp: f64) -> f64 {
    if v > hi {
        val_hi
    } else if v < lo {
        val_lo
    } else {
        let w = if hi > lo { ((v - lo) / (hi - lo)).clamp(0.0, 1.0) } else { 0.0 };
        let g = fin(w.powf(exp));
        val_hi * g + val_lo * (1.0 - g)
    }
}

/// The highest luminance correction value `max_lum` of the frame (9.2.3, formulas 22 and 23).
pub fn update_max_lum(stats: &MaxrgbStats, ctx: &DisplayContext, p: &Presets) -> f64 {
    let max1 = p.weight_b * stats.max + p.weight_a * (2.0 * stats.avg) + (1.0 - p.weight_a - p.weight_b) * stats.var;
    let v = if max1 > ctx.max_ref_display_pq {
        ctx.max_ref_display_pq
    } else if max1 < p.min_max_lum {
        p.min_max_lum
    } else {
        max1
    };
    fin(v).max(ctx.max_display_pq)
}

/// Base curve parameter acquisition process 0 (9.2.2): the default curve from the statistics.
pub fn base_process0(stats: &MaxrgbStats, ctx: &DisplayContext, max_lum: f64, p: &Presets) -> BaseCurve {
    let m_p = band(stats.avg, p.tpl0, p.tph0, p.p_value_h0, p.p_value_l0, p.g0) + band(max_lum, p.tpl1, p.tph1, p.p_delta_h1, p.p_delta_l1, p.g1);
    BaseCurve { m_p, m_m: 2.4, m_n: 1.0, m_a: 0.0, m_b: ctx.min_display_pq, k1: 1.0, k2: 1.0, k3: 1.0 }.with_gain_for(
        ctx.max_display_pq,
        ctx.min_display_pq,
        max_lum,
    )
}

/// `(10000 |PQ_EOTF(MaxDisplayPQ) - PQ_EOTF(targeted)| / 100)^N` of 9.2.4 and 9.2.5.
fn delta_term(ctx: &DisplayContext, targeted: f64, exp: f64) -> f64 {
    fin((10000.0 * (pq_eotf(ctx.max_display_pq) - pq_eotf(targeted)).abs() / 100.0).powf(exp))
}

/// Base curve parameter adjustment process 1 (9.2.4) for `base_param_Delta_mode` 0, 2, 4 and 6.
pub fn base_adjust1(stream: &BaseCurve, ctx: &DisplayContext, targeted: f64, delta: f64, p: &Presets) -> BaseCurve {
    let scale = if targeted > 0.0 { (ctx.max_display_pq - ctx.min_display_pq) / targeted } else { 0.0 };
    BaseCurve {
        m_p: fin(stream.m_p + delta * delta_term(ctx, targeted, p.delta_exp)).clamp(3.0, 7.5),
        m_b: fin(stream.m_b * scale),
        m_a: fin(stream.m_a * scale),
        ..*stream
    }
}

/// Base curve parameter adjustment process 2 (9.2.5) for `base_param_Delta_mode` 1 and 5: a blend of
/// the transmitted curve and the default curve `process0` (the result of [`base_process0`]).
pub fn base_adjust2(stream: &BaseCurve, process0: &BaseCurve, ctx: &DisplayContext, targeted: f64, delta: f64, max_lum: f64, p: &Presets) -> BaseCurve {
    let w = fin(delta * delta_term(ctx, targeted, p.delta_exp)).clamp(0.0, 1.0);
    let mix = |a: f64, b: f64| (1.0 - w) * a + w * b;
    BaseCurve {
        m_p: mix(stream.m_p, process0.m_p),
        m_m: mix(stream.m_m, process0.m_m),
        m_n: mix(stream.m_n, process0.m_n),
        k1: mix(stream.k1, process0.k1),
        k2: mix(stream.k2, process0.k2),
        k3: mix(stream.k3, process0.k3),
        m_a: 0.0,
        m_b: ctx.min_display_pq,
    }
    .with_gain_for(ctx.max_display_pq, ctx.min_display_pq, max_lum)
}

/// The base curve of a parameter set and the frame's `max_lum` (9.2.1): the default curve when the
/// metadata carries no curve parameters, the transmitted curve when it is meant for this display
/// (or `base_param_Delta_mode` is 3), an adjusted one otherwise. `None` for reserved values.
pub fn derive_base_curve(body: &Body, tp: &ToneParams, ctx: &DisplayContext, p: &Presets) -> Option<(BaseCurve, f64)> {
    let stats = MaxrgbStats::from_body(body);
    let max_lum = update_max_lum(&stats, ctx, p);
    let default = base_process0(&stats, ctx, max_lum, p);
    let (true, Some(bp)) = (body.tone_mapping.is_some(), tp.base.as_ref()) else {
        return Some((default, max_lum));
    };
    let stream = BaseCurve::from_stream(bp, stats.max)?;
    let targeted = Body::pq(tp.targeted_system_display_maximum_luminance_pq);
    if (targeted - ctx.max_display_pq).abs() < 1e-9 || bp.delta_mode == 3 {
        return Some((stream, max_lum));
    }
    let curve = match bp.delta_mode {
        0 | 2 | 4 | 6 => base_adjust1(&stream, ctx, targeted, bp.delta_value(), p),
        1 | 5 => base_adjust2(&stream, &default, ctx, targeted, bp.delta_value(), max_lum, p),
        _ => return None,
    };
    Some((curve, max_lum))
}

/// The linear segment `F(L) = MB[0][0] L + base_offset` below `TH3[0]` (formula 26).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearSegment {
    pub th3: f64,
    pub mb: f64,
    pub base_offset: f64,
}

impl LinearSegment {
    pub fn eval(&self, l: f64) -> f64 {
        fin(self.mb * fin(l) + self.base_offset)
    }
}

/// Linear spline curve parameter acquisition process 0 (9.3.2.1): the default segment from `avg`.
pub fn linear_process0(avg: f64, p: &Presets) -> LinearSegment {
    LinearSegment {
        th3: band(avg, p.hlmaxl2, p.hlmaxh2, p.tdmaxl2, p.tdmaxh2, p.g2),
        mb: band(avg, p.avmaxl3, p.avmaxh3, p.sdmaxl3, p.sdmaxh3, p.g3),
        base_offset: 0.0,
    }
}

/// Linear spline curve parameter acquisition process 1 (9.3.2.2, formulas 29 to 31): the segment of
/// the first transmitted spline; `None` when `3Spline_TH_enable_MB` is not coded.
pub fn linear_process1(sp: &Spline) -> Option<LinearSegment> {
    let (mb, base_offset) = sp.th_mb_and_offset()?;
    Some(LinearSegment { th3: f64::from(sp.th) / 4095.0, mb, base_offset })
}

/// The look-up table `Tm_AP` of 9.3.2.3: `(m_p, m_a)` for `m_m = 2.4`, `m_n = 1`, `m_b = 0`, `K1 = K2 = K3 = 1`.
const TM_AP: [(f64, f64); 4] = [(2.5, 0.990), (3.5, 0.879), (4.5, 0.777), (7.5, 0.540)];

/// `m_a_T` for `m_p`: linear interpolation in [`TM_AP`], clamped to the ends of the table.
fn tm_ap(m_p: f64) -> f64 {
    let m_p = fin(m_p);
    let first = TM_AP[0];
    let last = TM_AP[3];
    if m_p <= first.0 {
        return first.1;
    }
    for (a, b) in TM_AP.iter().zip(TM_AP.iter().skip(1)) {
        if m_p <= b.0 {
            return a.1 + (b.1 - a.1) * (m_p - a.0) / (b.0 - a.0);
        }
    }
    last.1
}

/// Linear spline curve parameter adjustment process 0 (9.3.2.3). It leaves the segment and the base
/// curve unchanged when `base_flag` is false or `base_param_Delta_mode >= 3`, or when `m_a` is not
/// above `Tm_AP(m_p)`; otherwise it raises `MB[0][0]` and `TH3[0]` and scales `m_b` by `1 - WA`
/// (formulas 32 and 33). Returns the new segment and base curve.
pub fn linear_adjust0(
    seg: &LinearSegment,
    base: &BaseCurve,
    base_flag: bool,
    delta_mode: u8,
    max_lum: f64,
    ctx: &DisplayContext,
    p: &Presets,
) -> (LinearSegment, BaseCurve) {
    if !base_flag || delta_mode >= 3 {
        return (*seg, *base);
    }
    let m_a_t = tm_ap(base.m_p);
    if base.m_a <= m_a_t || max_lum <= 0.0 {
        return (*seg, *base);
    }
    let ratio = BaseCurve { m_a: m_a_t, ..*base }.eval(max_lum) / max_lum;
    let wa = if (1.0 - ratio).abs() > f64::EPSILON { fin((ctx.max_display_pq / max_lum - ratio) / (1.0 - ratio)) } else { 0.0 }.clamp(0.0, 1.0);
    let mb_mid = seg.mb;
    let th_mid = seg.th3;
    let out = LinearSegment {
        mb: (mb_mid + (1.0 - mb_mid) * wa.powf(p.n1)).max(mb_mid).min(1.0),
        th3: (th_mid + (max_lum - th_mid) * wa.powf(p.n2)).max(th_mid).min(1.0),
        base_offset: seg.base_offset,
    };
    (out, BaseCurve { m_b: (1.0 - wa) * base.m_b, ..*base })
}

/// One cubic spline interval: two cubics, the first on `[th[0], th[1]]` and the second on `[th[1], th[2]]`
/// (formulas 34 and 35), `F(L) = d (L - t)^3 + c (L - t)^2 + b (L - t) + a` with `t = th[0]` and `t = th[1]`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CubicInterval {
    pub th: [f64; 3],
    pub a: [f64; 2],
    pub b: [f64; 2],
    pub c: [f64; 2],
    pub d: [f64; 2],
}

impl CubicInterval {
    /// The value at `l`, for `l` in `[th[0], th[2]]` (the cubics extend past their interval).
    pub fn eval(&self, l: f64) -> f64 {
        let l = fin(l);
        let (k, t) = if l < self.th[1] { (0, self.th[0]) } else { (1, self.th[1]) };
        let x = l - t;
        let at = |v: &[f64; 2]| v.get(k).copied().unwrap_or(0.0);
        fin(((at(&self.d) * x + at(&self.c)) * x + at(&self.b)) * x + at(&self.a))
    }
}

/// Solves the cubic interval through `(th[0], va[0])`, `(th[1], va[1])`, `(th[2], va[2])` with the slope
/// `gd1` at `th[0]` and `gd3` at `th[2]`, the two cubics joining with a continuous first and second
/// derivative at `th[1]` (the closed form of formulas 49, 63 and 75). `None` for a zero-width half.
pub fn solve_cubic(th: [f64; 3], va: [f64; 3], gd1: f64, gd3: f64) -> Option<CubicInterval> {
    let h1 = th[1] - th[0];
    let h2 = th[2] - th[1];
    if !(h1 > 0.0 && h2 > 0.0) {
        return None;
    }
    let [va1, va2, va3] = va;
    let mb1 = -(3.0 * va1 * h2 * h2 + 3.0 * va2 * h1 * h1 - 3.0 * va3 * h1 * h1 - 3.0 * h2 * h2 * va2 + h1 * h1 * h2 * gd3 + gd1 * h1 * h2 * h2)
        / (2.0 * h2 * (h1 * h1 + h2 * h1));
    let mc0 = (3.0 * va2 - 2.0 * gd1 * h1 - 3.0 * va1 - mb1 * h1) / (h1 * h1);
    let md0 = (h1 * gd1 + h1 * mb1 + 2.0 * va1 - 2.0 * va2) / (h1 * h1 * h1);
    let mc1 = mc0 + 3.0 * md0 * h1;
    let md1 = -(va3 - va2 - h2 * gd3 + mc0 * h2 * h2 + 3.0 * md0 * h1 * h2 * h2) / (2.0 * h2 * h2 * h2);
    let all = [mb1, mc0, md0, mc1, md1];
    if !all.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some(CubicInterval { th, a: [va1, va2], b: [gd1, mb1], c: [mc0, mc1], d: [md0, md1] })
}

/// The points `(VA1, VA2, VA3)` of an interval: `VA1` and `VA3` are given, `VA2` is on the straight
/// line between them plus the strength offset `(VA3 - VA1) * strength / 2` (formulas 43 and 57).
fn mid_point(th: [f64; 3], va1: f64, va3: f64, strength: f64) -> f64 {
    let span = th[2] - th[0];
    if span <= 0.0 {
        return va1;
    }
    va1 + (th[1] - th[0]) * (va3 - va1) / span + (va3 - va1) * strength / 2.0
}

/// Cubic spline interval parameter acquisition process 0 (9.3.3.1): interval 1 from the default
/// linear segment and the base curve.
pub fn cubic_process0(lin: &LinearSegment, base: &BaseCurve, p: &Presets) -> Option<CubicInterval> {
    let th1 = lin.th3;
    let th2 = th1 + p.cubic_b;
    let th3 = th2 + p.cubic_c * th2 - p.cubic_d * th1;
    let th = [th1, th2, th3];
    let va1 = lin.eval(th1);
    let va3 = base.eval(th3);
    let va2 = mid_point(th, va1, va3, 0.0);
    solve_cubic(th, [va1, va2, va3], lin.mb, base.derivative(th3))
}

/// Cubic spline interval parameter acquisition process 1 (9.3.3.2): interval 1 from the transmitted
/// spline `sp` (mode 0). It can lower `m_b`, so the base curve is returned too.
pub fn cubic_process1(lin: &LinearSegment, base: &BaseCurve, sp: &Spline, delta_mode: u8) -> Option<(CubicInterval, BaseCurve)> {
    let th1 = lin.th3;
    let d1 = f64::from(sp.th_delta1) * 0.25 / 1023.0;
    let d2 = f64::from(sp.th_delta2) * 0.25 / 1023.0;
    let th = [th1, th1 + d1, th1 + d1 + d2];
    let mut base = *base;
    let va1 = lin.eval(th[0]);
    let mut va3 = base.eval(th[2]);
    let guarded = !matches!(delta_mode, 2 | 3 | 6);
    if va3 > th[2] && guarded {
        base.m_b -= va3 - th[2];
        va3 = th[2];
    }
    let mut va2 = mid_point(th, va1, va3, sp.strength_value());
    if va2 > th[1] && guarded {
        va2 = th[1];
    }
    let cubic = solve_cubic(th, [va1, va2, va3], lin.mb, base.derivative(th[2]))?;
    Some((cubic, base))
}

/// The display data the cubic spline interval parameter acquisition process 2 needs.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Interval2Input {
    /// `TH3[1]`: the upper end of interval 1.
    pub th3_below: f64,
    /// `MaxDisplayPQ`.
    pub max_display_pq: f64,
    /// `targeted_system_display_maximum_luminance` (PQ domain).
    pub targeted: f64,
    /// `base_param_Delta_mode`.
    pub delta_mode: u8,
}

/// Cubic spline interval parameter acquisition process 2 (9.3.3.3): interval 2, above the base
/// curve, from the transmitted spline `sp` (mode 1, 2 or 3). `None` when the interval lies below
/// interval 1 (the standard then sets `3Spline_num` to 1 and stops) or the cubic is degenerate.
pub fn cubic_process2(base: &BaseCurve, sp: &Spline, inp: &Interval2Input) -> Option<CubicInterval> {
    let d1 = f64::from(sp.th_delta1) * 0.25 / 1023.0;
    let d2 = f64::from(sp.th_delta2) * 0.25 / 1023.0;
    let th1_raw = f64::from(sp.th) / 4095.0;
    let mut th3 = th1_raw + d1 + d2;
    if th3 < inp.th3_below {
        return None;
    }
    let mut th1 = th1_raw;
    let mut th2 = th1 + d1;
    if th1 < inp.th3_below {
        th1 = inp.th3_below;
        th2 = (th1 + th3) / 2.0;
    }
    let mode = sp.th_mode;
    let upper = matches!(mode, 1 | 2);
    let delta = inp.delta_mode;
    let va1 = base.eval(th1);
    let mut va3 = base.eval(th3);
    if upper && delta != 3 {
        va3 = inp.max_display_pq;
        if va3 > th3 && !matches!(delta, 2 | 6) {
            th3 = va3;
            th2 = th1 + (th3 - th1) / 2.0;
        }
    } else if upper {
        va3 = inp.targeted;
    }
    let th = [th1, th2, th3];
    let mut va2 = mid_point(th, va1, va3, sp.strength_value());
    if upper && va2 > th2 && !matches!(delta, 2 | 3 | 6) {
        va2 = th2;
    }
    let gd1 = base.derivative(th1);
    let gd2 = base.derivative(th3);
    let gd3 = if upper && (va3 - th3).abs() < 1e-12 && !matches!(delta, 2 | 3 | 6) {
        1.0
    } else {
        match mode {
            1 => {
                let t = sp.strength_value();
                let rise = va3 - va1;
                let up = (rise / (th3 - th2)).max(gd1);
                let mid = rise / (th3 - th1);
                let down = (rise * 0.1 / (th3 - th1)).max(gd1);
                if t < 0.0 { down * -t + mid * (1.0 + t) } else { up * t + mid * (1.0 - t) }
            }
            2 => gd2 - sp.th_mb_and_offset().map_or(0.0, |(mb, _)| mb),
            _ => gd2,
        }
    };
    solve_cubic(th, [va1, va2, va3], gd1, fin(gd3))
}

/// The complete tone mapping curve of one parameter set (sections 9.2, 9.3 and the model of 9.4):
/// linear segment, cubic spline interval 1, an optional interval 2 above the base curve, and the base
/// curve everywhere else. It maps the PQ-coded maxRGB of a sample to its tone-mapped value.
#[derive(Debug, Clone, PartialEq)]
pub struct ToneCurve {
    pub base: BaseCurve,
    pub linear: LinearSegment,
    /// `(interval, 3Spline_TH_mode)`: interval 1 (`n = 1`) and, when present, interval 2.
    pub intervals: Vec<(CubicInterval, u8)>,
    /// The frame's `max_lum` (PQ domain).
    pub max_lum: f64,
}

impl ToneCurve {
    /// Formula 77 below `TH3[0]`, formula 78 inside an interval, formula 76 above an interval of mode 1
    /// or 2, formula 79 everywhere else. Total: never a panic or a NaN.
    pub fn eval(&self, l: f64) -> f64 {
        let l = fin(l);
        if l <= self.linear.th3 {
            return fin(self.linear.eval(l));
        }
        for (iv, mode) in &self.intervals {
            if l > iv.th[0] && l < iv.th[2] {
                return iv.eval(l);
            }
            if matches!(mode, 1 | 2) && l >= iv.th[2] {
                let (mb, base) = (self.slope_at_end(iv), iv.eval(iv.th[2]));
                return fin(mb * (l - iv.th[2]) + base);
            }
        }
        fin(self.base.eval(l))
    }

    /// `MB_H` of formula 76: the slope of the second cubic at `TH3[n]`.
    fn slope_at_end(&self, iv: &CubicInterval) -> f64 {
        let h = iv.th[2] - iv.th[1];
        fin(3.0 * iv.d[1] * h * h + 2.0 * iv.c[1] * h + iv.b[1])
    }
}

/// Builds the tone mapping curve of the parameter set `tp` of `body` for the display `ctx` (sections
/// 9.2 and 9.3.1), or `None` for a reserved value, a degenerate interval or SDR parameters
/// (`targeted_system_display_maximum_luminance_pq` 2080, section 10).
///
/// How the transmitted splines map to the two intervals (section 9.3.1; the standard's text is not
/// explicit about every case, the choices are in this crate's README):
/// * interval 1 comes from the first transmitted spline when its mode is 0 (processes 1), from the
///   default processes (0) when there is none or its mode is not 0;
/// * interval 2 comes from the spline of mode 1, 2 or 3 (process 2): the second transmitted one, or
///   the single one when only one is transmitted (the standard copies its mode to interval 2);
/// * a second spline of mode 0 is not defined by the text, so such a set gives `None`.
pub fn build_tone_curve(body: &Body, tp: &ToneParams, ctx: &DisplayContext, p: &Presets) -> Option<ToneCurve> {
    if tp.is_sdr() {
        return None;
    }
    let (base0, max_lum) = derive_base_curve(body, tp, ctx, p)?;
    let stats = MaxrgbStats::from_body(body);
    let curve_mode = body.tone_mapping.is_some();
    let base_flag = curve_mode && tp.base.is_some();
    let delta_mode = tp.base.as_ref().map_or(0, |b| b.delta_mode);
    let splines: &[Spline] = match (curve_mode, tp.splines.as_deref()) {
        (true, Some(s)) if (1..=2).contains(&s.len()) => s,
        (true, Some(_)) => return None,
        _ => &[],
    };
    let first = splines.first();
    let stream_first = first.filter(|s| s.th_mode == 0);
    let seg0 = match stream_first {
        Some(sp) => linear_process1(sp)?,
        None => linear_process0(stats.avg, p),
    };
    let (linear, base1) = linear_adjust0(&seg0, &base0, base_flag, delta_mode, max_lum, ctx, p);
    let (cubic1, base2) = match stream_first {
        Some(sp) => cubic_process1(&linear, &base1, sp, delta_mode)?,
        None => (cubic_process0(&linear, &base1, p)?, base1),
    };
    let mut intervals = vec![(cubic1, stream_first.map_or(0, |s| s.th_mode))];
    let second = match splines {
        [only] if only.th_mode != 0 => Some(only),
        [_, s1] if s1.th_mode != 0 => Some(s1),
        [_, _] => return None,
        _ => None,
    };
    if let Some(sp) = second {
        let inp = Interval2Input {
            th3_below: cubic1.th[2],
            max_display_pq: ctx.max_display_pq,
            targeted: Body::pq(tp.targeted_system_display_maximum_luminance_pq),
            delta_mode,
        };
        if let Some(c2) = cubic_process2(&base2, sp, &inp) {
            intervals.push((c2, sp.th_mode));
        }
    }
    Some(ToneCurve { base: base2, linear, intervals, max_lum })
}
