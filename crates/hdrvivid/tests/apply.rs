//! Tests of the pixel application (9.4 to 9.6).

use cfa4_hdrvivid::apply::*;
use cfa4_hdrvivid::tonemap::*;
use cfa4_hdrvivid::{BaseParams, Body, ToneParams};
use proptest::prelude::*;

fn curve_and_ctx() -> (ToneCurve, DisplayContext, Body) {
    let ctx = DisplayContext { max_display_pq: 0.5081, min_display_pq: 0.0, max_ref_display_pq: 0.7518 };
    let body = Body {
        average_maxrgb_pq: 1200,
        maximum_maxrgb_pq: 3500,
        variance_maxrgb_pq: 400,
        tone_mapping: Some(vec![]),
        color_saturation_gains: Some(vec![64, 0x42]),
        ..Body::default()
    };
    let base = BaseParams { m_p: 9000, m_m: 24, m_a: 800, m_b: 0, m_n: 10, k1: 1, k2: 1, k3: 1, delta_mode: 3, delta: 64 };
    let tp = ToneParams { targeted_system_display_maximum_luminance_pq: 3079, base: Some(base), splines: None };
    let curve = build_tone_curve(&body, &tp, &ctx, &Presets::default()).expect("curve");
    (curve, ctx, body)
}

#[test]
fn pq_round_trip() {
    for i in 0..=4095 {
        let e = f64::from(i) / 4095.0;
        assert!((pq_oetf(pq_eotf(e)) - e).abs() < 2e-6, "{e}");
    }
    assert!(pq_oetf(0.0) < 2e-6); // ST 2084 maps 0 to about 7e-7
    assert!((pq_oetf(1.0) - 1.0).abs() < 1e-12);
}

#[test]
fn gray_pixels_keep_their_neutrality_and_follow_the_curve() {
    let (curve, ctx, body) = curve_and_ctx();
    let cc = ColorCorrection::from_body(&body, ctx.max_display_pq, ctx.max_ref_display_pq);
    for v in [0.0, 0.1, 0.4, 0.6, 0.9, 1.0] {
        let out = tone_map_pixel(&curve, cc.as_ref(), [v, v, v]);
        assert!((out[0] - out[1]).abs() < 1e-9 && (out[1] - out[2]).abs() < 1e-9, "{v}: {out:?}");
        // Formulas 80 and 81 on a gray pixel give exactly the curve value.
        let want = pq_eotf(curve.eval(v).clamp(0.0, 1.0));
        assert!((tone_map(&curve, [v, v, v])[0] - want).abs() < 1e-9);
    }
}

#[test]
fn colour_correction_off_is_the_plain_gain() {
    let (curve, _, _) = curve_and_ctx();
    let f = [0.8, 0.5, 0.2];
    assert_eq!(tone_map_pixel(&curve, None, f), tone_map(&curve, f));
}

#[test]
fn gain_one_branch_values() {
    let body = Body { color_saturation_gains: Some(vec![128, 0xFD]), ..Body::default() };
    let cc = ColorCorrection::from_body(&body, 0.5, 0.75).expect("gains");
    assert_eq!(cc.c0, 1.0);
    assert!((cc.c1 - 0xFC as f64 / 128.0).abs() < 1e-12);
    assert_eq!(cc.m, 2.0);
    assert_eq!(cc.num, 2);
    let none = Body { color_saturation_gains: None, ..Body::default() };
    assert!(ColorCorrection::from_body(&none, 0.5, 0.75).is_none());
}

proptest! {
    #[test]
    fn hostile_pixels_never_give_nan(
        r in -2.0f64..3.0, g in -2.0f64..3.0, b in -2.0f64..3.0,
        gains in proptest::collection::vec(any::<u8>(), 0..8), tml in -1.0f64..2.0, rml in -1.0f64..2.0,
    ) {
        let (curve, _, mut body) = curve_and_ctx();
        body.color_saturation_gains = Some(gains);
        let cc = ColorCorrection::from_body(&body, tml, rml);
        let out = tone_map_pixel(&curve, cc.as_ref(), [r, g, b]);
        prop_assert!(out.iter().all(|v| v.is_finite() && *v >= 0.0));
    }
}
