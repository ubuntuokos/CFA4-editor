//! Tests of the tone mapping building blocks: the base curve, the linear segment and the cubic
//! intervals (T/UWA 005.1-2022 section 9.2 and 9.3). Hand-derived values and properties, no samples.

use cfa4_hdrvivid::tonemap::*;
use cfa4_hdrvivid::{BaseParams, Body, Spline, ToneParams};
use proptest::prelude::*;

fn ctx(max_display: f64) -> DisplayContext {
    DisplayContext { max_display_pq: max_display, min_display_pq: 0.0, max_ref_display_pq: 0.7518 }
}

fn curve() -> BaseCurve {
    BaseCurve { m_p: 3.5, m_m: 2.4, m_n: 1.0, m_a: 1.2, m_b: 0.01, k1: 1.0, k2: 1.0, k3: 1.0 }
}

#[test]
fn pq_eotf_anchor_points() {
    assert_eq!(pq_eotf(0.0), 0.0);
    assert!((pq_eotf(1.0) - 1.0).abs() < 1e-12);
    // 0.5081 is 100 cd/m2 in PQ.
    assert!((pq_eotf(0.5081) * 10000.0 - 100.0).abs() < 0.2, "{}", pq_eotf(0.5081) * 10000.0);
    assert_eq!(pq_eotf(f64::NAN), 0.0);
    assert_eq!(pq_eotf(-3.0), 0.0);
}

#[test]
fn base_curve_value_and_derivative() {
    let c = curve();
    // With m_n = 1 and K1 = K2 = K3 = 1: H(1) = m_a * (m_p / m_p)^m_m + m_b.
    assert!((c.eval(1.0) - (1.2 + 0.01)).abs() < 1e-12);
    assert!((c.eval(0.0) - 0.01).abs() < 1e-12);
    for l in [0.05, 0.2, 0.5, 0.9] {
        let e = 1e-6;
        let numeric = (c.eval(l + e) - c.eval(l - e)) / (2.0 * e);
        assert!((c.derivative(l) - numeric).abs() < 1e-6, "l={l}: {} vs {numeric}", c.derivative(l));
    }
    let g = BaseCurve { m_n: 1.3, k1: 0.0, k3: 2.0, ..c };
    let e = 1e-6;
    let numeric = (g.eval(0.4 + e) - g.eval(0.4 - e)) / (2.0 * e);
    assert!((g.derivative(0.4) - numeric).abs() < 1e-6);
}

#[test]
fn process0_maps_max_lum_to_the_display_maximum() {
    let p = Presets::default();
    let stats = MaxrgbStats { min: 0.0, avg: 0.4, var: 0.1, max: 0.9 };
    let c = ctx(0.5081);
    let max_lum = update_max_lum(&stats, &c, &p);
    assert!(max_lum >= c.max_display_pq && max_lum <= c.max_ref_display_pq.max(c.max_display_pq));
    let base = base_process0(&stats, &c, max_lum, &p);
    assert!((base.eval(max_lum) - c.max_display_pq).abs() < 1e-9);
    assert_eq!(base.eval(0.0), c.min_display_pq);
    // avg 0.4 lies in the band 0.3..0.6: m_p = 4.0 - 0.5 * 0.5... via w = 1/3 plus the max_lum delta.
    let w = (0.4f64 - 0.3) / 0.3;
    let expected_p0 = 3.5 * w + 4.0 * (1.0 - w);
    assert!(base.m_p >= expected_p0 && base.m_p <= expected_p0 + 0.6 + 1e-12);
}

#[test]
fn max_lum_follows_the_three_cases() {
    let p = Presets::default();
    let c = ctx(0.2);
    let high = MaxrgbStats { min: 0.0, avg: 1.0, var: 1.0, max: 1.0 };
    assert_eq!(update_max_lum(&high, &c, &p), c.max_ref_display_pq);
    let low = MaxrgbStats::default();
    assert_eq!(update_max_lum(&low, &c, &p), p.min_max_lum);
    let dim = DisplayContext { max_display_pq: 0.6, ..c };
    assert_eq!(update_max_lum(&low, &dim, &p), 0.6);
}

#[test]
fn adjust1_moves_m_p_and_clamps() {
    let p = Presets::default();
    let c = ctx(0.5081);
    let stream = BaseCurve { m_p: 7.4, ..curve() };
    let hi = base_adjust1(&stream, &c, 0.7518, 1.0, &p);
    assert_eq!(hi.m_p, 7.5);
    let lo = base_adjust1(&BaseCurve { m_p: 3.1, ..curve() }, &c, 0.7518, -1.0, &p);
    assert_eq!(lo.m_p, 3.0);
    // Equal displays: the delta term is zero, only the scale (1.0) applies.
    let same = base_adjust1(&stream, &c, 0.5081, 1.0, &p);
    assert!((same.m_p - 7.4).abs() < 1e-12 && (same.m_a - stream.m_a).abs() < 1e-12);
}

#[test]
fn adjust2_blends_between_the_two_curves() {
    let p = Presets::default();
    let c = ctx(0.5081);
    let stream = curve();
    let stats = MaxrgbStats { min: 0.0, avg: 0.2, var: 0.1, max: 0.8 };
    let max_lum = update_max_lum(&stats, &c, &p);
    let def = base_process0(&stats, &c, max_lum, &p);
    let none = base_adjust2(&stream, &def, &c, 0.7518, 0.0, max_lum, &p);
    assert_eq!(none.m_p, stream.m_p);
    let all = base_adjust2(&stream, &def, &c, 0.7518, 127.0, max_lum, &p);
    assert!((all.m_p - def.m_p).abs() < 1e-12 && (all.m_m - def.m_m).abs() < 1e-12);
    assert!((all.eval(max_lum) - c.max_display_pq).abs() < 1e-9);
}

#[test]
fn derive_picks_the_branch_from_the_metadata() {
    let p = Presets::default();
    let c = ctx(0.5081);
    let body = Body { average_maxrgb_pq: 1200, maximum_maxrgb_pq: 3500, variance_maxrgb_pq: 400, tone_mapping: Some(vec![]), ..Body::default() };
    let base = BaseParams { m_p: 9000, m_m: 24, m_a: 800, m_b: 0, m_n: 10, k1: 1, k2: 1, k3: 1, delta_mode: 0, delta: 64 };
    let tp = ToneParams { targeted_system_display_maximum_luminance_pq: 3079, base: Some(base), splines: None };
    // Mode 0 on a display of another size: adjustment 1.
    let (adj, _) = derive_base_curve(&body, &tp, &c, &p).expect("mode 0");
    assert!(adj.m_p >= 3.0 && adj.m_p <= 7.5);
    // Mode 3 keeps the transmitted curve.
    let tp3 = ToneParams { base: Some(BaseParams { delta_mode: 3, ..base }), ..tp.clone() };
    let (kept, _) = derive_base_curve(&body, &tp3, &c, &p).expect("mode 3");
    assert!((kept.m_p - base.m_p_value()).abs() < 1e-12);
    // A reserved mode and a reserved K3 give nothing.
    let tp7 = ToneParams { base: Some(BaseParams { delta_mode: 7, ..base }), ..tp.clone() };
    assert!(derive_base_curve(&body, &tp7, &c, &p).is_none());
    let tpk = ToneParams { base: Some(BaseParams { k3: 5, ..base }), ..tp.clone() };
    assert!(derive_base_curve(&body, &tpk, &c, &p).is_none());
    // No curve parameters: the default curve, also in the statistical mode.
    let stat = Body { tone_mapping: None, ..body.clone() };
    let (def, ml) = derive_base_curve(&stat, &tp, &c, &p).expect("default");
    assert!((def.eval(ml) - c.max_display_pq).abs() < 1e-9);
}

#[test]
fn linear_process0_bands() {
    let p = Presets::default();
    let dark = linear_process0(0.1, &p);
    assert_eq!((dark.th3, dark.mb, dark.base_offset), (0.25, 1.0, 0.0));
    let bright = linear_process0(0.9, &p);
    assert_eq!((bright.th3, bright.mb), (0.1, 0.96));
    let mid = linear_process0(0.45, &p);
    assert!((mid.th3 - (0.1 * 0.5 + 0.25 * 0.5)).abs() < 1e-12);
    assert!((mid.mb - (0.96 * 0.5 + 1.0 * 0.5)).abs() < 1e-12);
}

#[test]
fn linear_process1_reads_the_spline() {
    let sp = Spline { th_mode: 0, th_mb: Some(0b1111_1101), th: 819, ..Spline::default() };
    let seg = linear_process1(&sp).expect("coded");
    assert!((seg.th3 - 819.0 / 4095.0).abs() < 1e-12);
    assert!((seg.mb - 63.0 / 63.0).abs() < 1e-12);
    assert!((seg.base_offset - 0.1 / 3.0).abs() < 1e-12);
    assert!(linear_process1(&Spline { th_mb: None, ..sp }).is_none());
}

#[test]
fn linear_adjust0_skips_or_raises() {
    let p = Presets::default();
    let c = ctx(0.5081);
    let seg = LinearSegment { th3: 0.2, mb: 0.9, base_offset: 0.0 };
    let base = BaseCurve { m_p: 3.5, m_m: 2.4, m_n: 1.0, m_a: 0.95, m_b: 0.02, k1: 1.0, k2: 1.0, k3: 1.0 };
    // Skipped: no base curve parameters, a mode >= 3, or m_a <= Tm_AP(m_p) (0.879 at m_p 3.5, so 0.5 is below).
    assert_eq!(linear_adjust0(&seg, &base, false, 0, 0.8, &c, &p), (seg, base));
    assert_eq!(linear_adjust0(&seg, &base, true, 3, 0.8, &c, &p), (seg, base));
    let weak = BaseCurve { m_a: 0.5, ..base };
    assert_eq!(linear_adjust0(&seg, &weak, true, 0, 0.8, &c, &p), (seg, weak));
    // Applied: the segment moves up, towards the identity, and m_b shrinks.
    let (s2, b2) = linear_adjust0(&seg, &base, true, 0, 0.8, &c, &p);
    assert!(s2.mb >= seg.mb && s2.mb <= 1.0, "{s2:?}");
    assert!(s2.th3 >= seg.th3 && s2.th3 <= 1.0);
    assert!(b2.m_b <= base.m_b && b2.m_b >= 0.0);
}

/// Solves the cubic interval conditions as a 5 x 5 linear system (continuous first and second
/// derivative at the middle point), independently of the closed form.
fn solve_numeric(th: [f64; 3], va: [f64; 3], gd1: f64, gd3: f64) -> [f64; 5] {
    let h1 = th[1] - th[0];
    let h2 = th[2] - th[1];
    // Unknowns: MC0, MD0, MB1, MC1, MD1.
    let mut m = [
        [h1 * h1, h1 * h1 * h1, 0.0, 0.0, 0.0, va[1] - va[0] - gd1 * h1],
        [2.0 * h1, 3.0 * h1 * h1, -1.0, 0.0, 0.0, -gd1],
        [2.0, 6.0 * h1, 0.0, -2.0, 0.0, 0.0],
        [0.0, 0.0, h2, h2 * h2, h2 * h2 * h2, va[2] - va[1]],
        [0.0, 0.0, 1.0, 2.0 * h2, 3.0 * h2 * h2, gd3],
    ];
    for i in 0..5 {
        let piv = (i..5).max_by(|&a, &b| m[a][i].abs().total_cmp(&m[b][i].abs())).expect("rows");
        m.swap(i, piv);
        for r in 0..5 {
            if r != i {
                let f = m[r][i] / m[i][i];
                for c in i..6 {
                    m[r][c] -= f * m[i][c];
                }
            }
        }
    }
    [m[0][5] / m[0][0], m[1][5] / m[1][1], m[2][5] / m[2][2], m[3][5] / m[3][3], m[4][5] / m[4][4]]
}

#[test]
fn closed_form_matches_the_linear_system() {
    let cases =
        [([0.2, 0.35, 0.55], [0.21, 0.4, 0.62], 1.0, 0.7), ([0.1, 0.4, 0.5], [0.1, 0.35, 0.5], 0.9, 1.0), ([0.3, 0.31, 0.9], [0.3, 0.33, 0.8], 1.1, 0.2)];
    for (th, va, gd1, gd3) in cases {
        let c = solve_cubic(th, va, gd1, gd3).expect("solvable");
        let n = solve_numeric(th, va, gd1, gd3);
        let got = [c.c[0], c.d[0], c.b[1], c.c[1], c.d[1]];
        for (g, e) in got.iter().zip(n.iter()) {
            assert!((g - e).abs() < 1e-7 * (1.0 + e.abs()), "{got:?} vs {n:?}");
        }
        // The curve passes through the three points and has the end slopes.
        assert!((c.eval(th[0]) - va[0]).abs() < 1e-9);
        assert!((c.eval(th[1]) - va[1]).abs() < 1e-9);
        assert!((c.eval(th[2]) - va[2]).abs() < 1e-9);
        let e = 1e-8;
        assert!(((c.eval(th[0] + e) - c.eval(th[0])) / e - gd1).abs() < 1e-5);
        assert!(((c.eval(th[2]) - c.eval(th[2] - e)) / e - gd3).abs() < 1e-5);
        // The two cubics join smoothly at the middle point.
        let m = th[1];
        let left = (c.eval(m) - c.eval(m - e)) / e;
        let right = (c.eval(m + e) - c.eval(m)) / e;
        assert!((left - right).abs() < 1e-3 * (1.0 + left.abs()), "{left} vs {right}");
    }
}

#[test]
fn degenerate_cubic_is_none() {
    assert!(solve_cubic([0.2, 0.2, 0.5], [0.2, 0.3, 0.5], 1.0, 1.0).is_none());
    assert!(solve_cubic([0.2, 0.3, 0.3], [0.2, 0.3, 0.5], 1.0, 1.0).is_none());
    assert!(solve_cubic([f64::NAN, 0.3, 0.5], [0.2, 0.3, 0.5], 1.0, 1.0).is_none());
}

#[test]
fn process0_interval_joins_the_linear_segment_and_the_base_curve() {
    let p = Presets::default();
    let lin = LinearSegment { th3: 0.2, mb: 0.95, base_offset: 0.0 };
    let base = curve();
    let c = cubic_process0(&lin, &base, &p).expect("interval 1");
    assert_eq!(c.th[0], 0.2);
    assert!((c.th[1] - 0.35).abs() < 1e-12);
    assert!((c.th[2] - (0.35 + 0.5 * 0.35 - 0.5 * 0.2)).abs() < 1e-12);
    assert!((c.eval(c.th[0]) - lin.eval(0.2)).abs() < 1e-12);
    assert!((c.eval(c.th[2]) - base.eval(c.th[2])).abs() < 1e-9);
}

#[test]
fn process1_clamps_va3_into_m_b() {
    let lin = LinearSegment { th3: 0.1, mb: 1.0, base_offset: 0.0 };
    // A base curve that overshoots the identity at TH3[1] (0.1 + 0.03 + 0.03 = 0.16).
    let base = BaseCurve { m_a: 3.0, m_b: 0.5, ..curve() };
    let sp = Spline { th_mode: 0, th_mb: Some(0), th: 409, th_delta1: 123, th_delta2: 123, strength: 128 };
    let (c, b2) = cubic_process1(&lin, &base, &sp, 0).expect("interval");
    assert!(b2.m_b < base.m_b);
    assert!((c.eval(c.th[2]) - c.th[2]).abs() < 1e-9, "VA3 is clamped to TH3");
    // The clamp is off in the delta modes 2, 3 and 6.
    let (_, b3) = cubic_process1(&lin, &base, &sp, 3).expect("interval");
    assert_eq!(b3.m_b, base.m_b);
}

#[test]
fn process2_cases() {
    let base = curve();
    let sp = |mode: u8, th: u16, strength: u8| Spline { th_mode: mode, th_mb: Some(10), th, th_delta1: 200, th_delta2: 200, strength };
    let inp = Interval2Input { th3_below: 0.3, max_display_pq: 0.75, targeted: 0.7, delta_mode: 0 };
    // Entirely below interval 1: nothing.
    assert!(cubic_process2(&base, &sp(1, 100, 128), &inp).is_none());
    // Mode 1 reaches MaxDisplayPQ: TH3 is extended to it, the end slope is the identity's 1.0.
    let c = cubic_process2(&base, &sp(1, 2400, 128), &inp).expect("mode 1");
    assert!((c.th[2] - 0.75).abs() < 1e-12 && (c.eval(c.th[2]) - 0.75).abs() < 1e-9);
    let e = 1e-6;
    assert!(((c.eval(c.th[2]) - c.eval(c.th[2] - e)) / e - 1.0).abs() < 1e-3);
    assert!(c.th[0] >= 0.3);
    // Mode 3 keeps VA3 on the base curve.
    let c3 = cubic_process2(&base, &sp(3, 2400, 128), &inp).expect("mode 3");
    assert!((c3.eval(c3.th[2]) - base.eval(c3.th[2])).abs() < 1e-9);
    // The interval starts at TH3[1] when it began below it.
    let c4 = cubic_process2(&base, &sp(3, 1000, 128), &inp).expect("mode 3");
    assert_eq!(c4.th[0], 0.3);
}

proptest! {
    #[test]
    fn hostile_parameters_never_panic_or_give_nan(
        m_p in -50.0f64..50.0, m_m in -5.0f64..5.0, m_n in -5.0f64..5.0,
        m_a in -5.0f64..5.0, m_b in -5.0f64..5.0, k1 in -3.0f64..3.0, k2 in -3.0f64..3.0, k3 in -3.0f64..3.0,
        l in -2.0f64..3.0,
    ) {
        let c = BaseCurve { m_p, m_m, m_n, m_a, m_b, k1, k2, k3 };
        prop_assert!(c.eval(l).is_finite());
        prop_assert!(c.derivative(l).is_finite());
        prop_assert!(c.with_gain_for(0.6, 0.0, 0.9).m_a.is_finite());
    }

    #[test]
    fn hostile_splines_never_panic(
        mode in 0u8..4, mb in proptest::option::of(any::<u8>()), th in 0u16..4096,
        d1 in 0u16..1024, d2 in 0u16..1024, strength in any::<u8>(), delta_mode in 0u8..8,
        th3_below in 0.0f64..1.2, max_display in 0.0f64..1.0, targeted in 0.0f64..1.0,
        avg in 0.0f64..1.0,
    ) {
        let p = Presets::default();
        let sp = Spline { th_mode: mode, th_mb: mb, th, th_delta1: d1, th_delta2: d2, strength };
        let base = curve();
        let lin = linear_process0(avg, &p);
        let _ = linear_process1(&sp);
        let _ = cubic_process0(&lin, &base, &p);
        let _ = cubic_process1(&lin, &base, &sp, delta_mode);
        let inp = Interval2Input { th3_below, max_display_pq: max_display, targeted, delta_mode };
        if let Some(c) = cubic_process2(&base, &sp, &inp) {
            prop_assert!(c.eval(0.5 * (c.th[0] + c.th[2])).is_finite());
        }
    }
}

fn sample_body(splines: Option<Vec<Spline>>) -> (Body, ToneParams) {
    let body = Body { average_maxrgb_pq: 1200, maximum_maxrgb_pq: 3500, variance_maxrgb_pq: 400, tone_mapping: Some(vec![]), ..Body::default() };
    let base = BaseParams { m_p: 9000, m_m: 24, m_a: 800, m_b: 0, m_n: 10, k1: 1, k2: 1, k3: 1, delta_mode: 3, delta: 64 };
    let tp = ToneParams { targeted_system_display_maximum_luminance_pq: 3079, base: Some(base), splines };
    (body, tp)
}

fn spline_at(mode: u8, th: u16) -> Spline {
    Spline { th_mode: mode, th_mb: Some(20), th, th_delta1: 100, th_delta2: 200, strength: 100 }
}

fn spline(mode: u8) -> Spline {
    spline_at(mode, 2800)
}

#[test]
fn default_curve_is_total_and_continuous() {
    let p = Presets::default();
    let c = ctx(0.5081);
    let (body, tp) = sample_body(None);
    let tc = build_tone_curve(&body, &tp, &c, &p).expect("curve");
    assert_eq!(tc.intervals.len(), 1);
    let mut prev = tc.eval(0.0);
    for i in 1..=2000 {
        let v = tc.eval(f64::from(i) / 2000.0);
        assert!(v.is_finite());
        assert!((v - prev).abs() < 0.02, "jump at {i}: {prev} -> {v}");
        prev = v;
    }
}

#[test]
fn spline_sets_pick_their_intervals() {
    let p = Presets::default();
    let c = ctx(0.5081);
    let (body, tp) = sample_body(Some(vec![spline(0)]));
    let tc = build_tone_curve(&body, &tp, &c, &p).expect("mode 0");
    assert_eq!(tc.intervals.len(), 1);
    let (body, tp) = sample_body(Some(vec![spline(1)]));
    let tc = build_tone_curve(&body, &tp, &c, &p).expect("mode 1");
    assert_eq!(tc.intervals.len(), 2);
    let (body, tp) = sample_body(Some(vec![spline_at(0, 1500), spline_at(2, 3200)]));
    let tc = build_tone_curve(&body, &tp, &c, &p).expect("0 + 2");
    assert_eq!(tc.intervals.len(), 2);
    // A second spline of mode 0 and more than two splines are not defined.
    let (body, tp) = sample_body(Some(vec![spline(0), spline(0)]));
    assert!(build_tone_curve(&body, &tp, &c, &p).is_none());
    let (body, tp) = sample_body(Some(vec![spline(0), spline(1), spline(2)]));
    assert!(build_tone_curve(&body, &tp, &c, &p).is_none());
}

proptest! {
    #[test]
    fn hostile_metadata_never_gives_nan(
        mode in 0u8..4, mode2 in 0u8..4, n in 0usize..3, th in 0u16..4096, d1 in 0u16..1024, d2 in 0u16..1024,
        avg in 0u16..4096, mx in 0u16..4096, delta_mode in 0u8..8, md in 0.1f64..1.0, l in -1.0f64..2.0,
    ) {
        let p = Presets::default();
        let c = ctx(md);
        let mk = |m: u8| Spline { th_mode: m, th_mb: Some(7), th, th_delta1: d1, th_delta2: d2, strength: 50 };
        let sp = [mk(mode), mk(mode2)];
        let (mut body, mut tp) = sample_body(Some(sp[..n].to_vec()));
        body.average_maxrgb_pq = avg;
        body.maximum_maxrgb_pq = mx;
        if let Some(b) = tp.base.as_mut() { b.delta_mode = delta_mode; }
        if let Some(tc) = build_tone_curve(&body, &tp, &c, &p) {
            prop_assert!(tc.eval(l).is_finite());
        }
    }
}
