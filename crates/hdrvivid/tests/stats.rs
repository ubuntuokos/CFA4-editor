//! Statistics tests (T/UWA 005.1-2022 A.4, A.6, A.7), values derived by hand.

use cfa4_hdrvivid::Body;
use cfa4_hdrvivid::apply::pq_oetf;
use cfa4_hdrvivid::stats::*;
use cfa4_hdrvivid::tonemap::pq_eotf;
use proptest::prelude::*;

#[test]
fn empty_frame_is_all_zero() {
    assert_eq!(StatsAccumulator::new().finish(), FrameStats::default());
}

#[test]
fn flat_frame_has_zero_variance_and_equal_extremes() {
    let mut a = StatsAccumulator::new();
    for _ in 0..1000 {
        a.push_code(2000);
    }
    let s = a.finish();
    assert_eq!((s.minimum, s.maximum, s.variance), (2000, 2000, 0));
    assert!(s.average.abs_diff(2000) <= 1, "{}", s.average);
}

#[test]
fn the_maximum_of_the_three_channels_counts() {
    let mut a = StatsAccumulator::new();
    a.push_rgb([0.1, 0.5, 0.2]);
    a.push_rgb([0.0, 0.0, 0.0]);
    let s = a.finish();
    assert_eq!(s.maximum, (0.5_f64 * 4095.0).round() as u16);
    assert_eq!(s.minimum, 0);
}

#[test]
fn average_is_taken_in_linear_light() {
    // Half the pixels black, half at code 4095 (10000 nits): the linear mean is 0.5.
    let mut a = StatsAccumulator::new();
    for _ in 0..50 {
        a.push_code(0);
        a.push_code(4095);
    }
    let want = (pq_oetf(0.5) * 4095.0).round() as u16;
    assert_eq!(a.finish().average, want);
    // The PQ mean would be about 2048, the linear mean is far brighter.
    assert!(want > 3000);
}

#[test]
fn variance_is_the_ten_to_ninety_percent_spread() {
    // 100 pixels, codes 0..=99: the 10 % point is code 9, the 90 % point is code 89.
    let mut a = StatsAccumulator::new();
    for c in 0..100u16 {
        a.push_code(c);
    }
    assert_eq!(a.finish().variance, 89 - 9);
}

#[test]
fn temporal_filter_averages_and_clears_at_a_scene_change() {
    let mut f = TemporalFilter::new(3);
    let mk = |v: u16| FrameStats { minimum: v, average: v, variance: v, maximum: v };
    assert_eq!(f.push(mk(100), false), mk(100));
    assert_eq!(f.push(mk(200), false), mk(150));
    assert_eq!(f.push(mk(300), false), mk(200));
    // The oldest frame falls out of the window of three.
    assert_eq!(f.push(mk(400), false), mk(300));
    // A scene change clears the queue.
    assert_eq!(f.push(mk(1000), true), mk(1000));
}

#[test]
fn statistics_land_in_the_body() {
    let mut body = Body::default();
    FrameStats { minimum: 1, average: 2, variance: 3, maximum: 4 }.apply(&mut body);
    assert_eq!((body.minimum_maxrgb_pq, body.average_maxrgb_pq, body.variance_maxrgb_pq, body.maximum_maxrgb_pq), (1, 2, 3, 4));
    assert!(pq_eotf(0.5) > 0.0);
}

proptest! {
    #[test]
    fn hostile_pixels_keep_the_order_and_never_panic(
        pixels in proptest::collection::vec((-2.0f64..3.0, -2.0f64..3.0, -2.0f64..3.0), 0..200),
        cap in 0usize..5000, scene in any::<bool>(),
    ) {
        let mut a = StatsAccumulator::new();
        for (r, g, b) in &pixels {
            a.push_rgb([*r, *g, *b]);
        }
        let s = a.finish();
        prop_assert!(s.minimum <= s.maximum && s.maximum <= 4095 && s.average <= 4095);
        prop_assert!(s.variance <= s.maximum);
        let mut f = TemporalFilter::new(cap);
        let t = f.push(s, scene);
        prop_assert!(t.minimum <= 4095 && t.maximum <= 4095);
    }
}
