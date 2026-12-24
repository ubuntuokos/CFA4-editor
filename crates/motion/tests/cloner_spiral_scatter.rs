//! N-3 (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, 31.1): spiral and random scatter layouts, keyed effectors,
//! and the stagger wiring of the Cloner.

use cfa4_geom::Vec2;
use cfa4_motion::limits::{MAX_COPIES, MAX_SPIRAL_TURNS};
use cfa4_motion::{Delta, Effector, EffectorKey, Falloff, Field, Layout, Repeater, StaggerOrder, sample_keys};
use cfa4_time::{TICKS_PER_SECOND, Tick};

const SEC: i64 = TICKS_PER_SECOND;

fn rep(count: usize, layout: Layout) -> Repeater {
    let mut r = Repeater::line(count, Vec2::ZERO);
    r.layout = layout;
    r
}

#[test]
fn a_spiral_grows_from_the_start_to_the_end_radius() {
    let r = rep(5, Layout::Spiral { start_radius: 10.0, end_radius: 50.0, turns: 1.0, start_deg: 0.0 });
    let c = r.instances().expect("copies");
    assert!((c[0].position - Vec2::new(10.0, 0.0)).length() < 1e-9);
    // a quarter of the way: radius 20, a quarter turn (+y)
    assert!((c[1].position - Vec2::new(0.0, 20.0)).length() < 1e-9);
    // the last copy has done one full turn and sits at the end radius
    assert!((c[4].position - Vec2::new(50.0, 0.0)).length() < 1e-9);
    let radius = |i: usize| c[i].position.length();
    assert!(radius(0) < radius(1) && radius(1) < radius(2) && radius(2) < radius(3));
}

#[test]
fn negative_turns_wind_the_other_way_and_one_copy_sits_at_the_start() {
    let c = rep(3, Layout::Spiral { start_radius: 10.0, end_radius: 10.0, turns: -0.25, start_deg: 0.0 }).instances().expect("copies");
    assert!(c[2].position.y < 0.0);
    let one = rep(1, Layout::Spiral { start_radius: 7.0, end_radius: 99.0, turns: 3.0, start_deg: 0.0 }).instances().expect("copy");
    assert!((one[0].position - Vec2::new(7.0, 0.0)).length() < 1e-9);
}

#[test]
fn a_scatter_is_repeatable_inside_its_box_and_depends_on_the_seed() {
    let a = rep(200, Layout::Scatter { half: Vec2::new(100.0, 40.0), seed: 7 }).instances().expect("copies");
    let b = rep(200, Layout::Scatter { half: Vec2::new(100.0, 40.0), seed: 7 }).instances().expect("copies");
    let other = rep(200, Layout::Scatter { half: Vec2::new(100.0, 40.0), seed: 8 }).instances().expect("copies");
    assert_eq!(a, b, "the same seed gives the same copies");
    assert_ne!(a, other, "another seed gives other copies");
    assert!(a.iter().all(|i| i.position.x.abs() <= 100.0 && i.position.y.abs() <= 40.0));
    // really spread out, not stacked: both signs on both axes, and many distinct x values
    assert!(a.iter().any(|i| i.position.x > 50.0) && a.iter().any(|i| i.position.x < -50.0));
    assert!(a.iter().any(|i| i.position.y > 20.0) && a.iter().any(|i| i.position.y < -20.0));
    let mut xs: Vec<i64> = a.iter().map(|i| (i.position.x * 1e6) as i64).collect();
    xs.sort_unstable();
    xs.dedup();
    assert!(xs.len() > 190);
}

#[test]
fn a_scatter_copy_does_not_depend_on_the_count() {
    // growing the count must not move the copies that were already there
    let few = rep(5, Layout::Scatter { half: Vec2::new(10.0, 10.0), seed: 3 }).instances().expect("copies");
    let many = rep(50, Layout::Scatter { half: Vec2::new(10.0, 10.0), seed: 3 }).instances().expect("copies");
    assert_eq!(few[..], many[..5]);
}

#[test]
fn hostile_spiral_and_scatter_values_are_refused() {
    let bad = [
        Layout::Spiral { start_radius: f64::NAN, end_radius: 1.0, turns: 1.0, start_deg: 0.0 },
        Layout::Spiral { start_radius: 1.0, end_radius: f64::INFINITY, turns: 1.0, start_deg: 0.0 },
        Layout::Spiral { start_radius: 1.0, end_radius: 1.0, turns: f64::NAN, start_deg: 0.0 },
        Layout::Spiral { start_radius: 1.0, end_radius: 1.0, turns: MAX_SPIRAL_TURNS + 1.0, start_deg: 0.0 },
        Layout::Spiral { start_radius: 1e12, end_radius: 1.0, turns: 1.0, start_deg: 0.0 },
        Layout::Scatter { half: Vec2::new(-1.0, 1.0), seed: 1 },
        Layout::Scatter { half: Vec2::new(f64::NAN, 1.0), seed: 1 },
        Layout::Scatter { half: Vec2::new(1e12, 1.0), seed: 1 },
    ];
    for l in bad {
        assert!(rep(3, l).instances().is_err(), "{l:?}");
    }
    assert!(rep(MAX_COPIES + 1, Layout::Scatter { half: Vec2::ZERO, seed: 1 }).instances().is_err());
}

fn effector(falloff: Falloff) -> Effector {
    Effector { field: Field::Index, falloff, invert: false, strength: 1.0, delta: Delta { rotation_deg: 100.0, ..Delta::NONE } }
}

#[test]
fn the_falloff_blend_goes_from_linear_to_the_set_curve() {
    let copies = Repeater::line(3, Vec2::ZERO).instances().expect("copies");
    let e = effector(Falloff::Sharp);
    // the middle copy has field value 0.5: linear 0.5, sharp 0.25
    let rot = |mix: f64| e.apply_mixed(&copies[1], 3, 0.0, mix).expect("copy").rotation_deg;
    assert!((rot(0.0) - 50.0).abs() < 1e-9);
    assert!((rot(1.0) - 25.0).abs() < 1e-9);
    assert!((rot(0.5) - 37.5).abs() < 1e-9);
    assert_eq!(e.apply(&copies[1], 3, 0.0).expect("copy"), e.apply_mixed(&copies[1], 3, 0.0, 1.0).expect("copy"));
}

fn keys() -> Vec<EffectorKey> {
    vec![
        EffectorKey { at: Tick(0), strength: 0.0, phase: 0.0, falloff_mix: 0.0 },
        EffectorKey { at: Tick(2 * SEC), strength: 1.0, phase: 0.5, falloff_mix: 1.0 },
    ]
}

#[test]
fn keys_interpolate_in_exact_ticks_and_hold_at_the_ends() {
    let k = keys();
    assert_eq!(sample_keys(&k, Tick(-5)).expect("keys"), (0.0, 0.0, 0.0));
    assert_eq!(sample_keys(&k, Tick(SEC)).expect("keys"), (0.5, 0.25, 0.5));
    assert_eq!(sample_keys(&k, Tick(2 * SEC)).expect("keys"), (1.0, 0.5, 1.0));
    assert_eq!(sample_keys(&k, Tick(9 * SEC)).expect("keys"), (1.0, 0.5, 1.0));
    let one = [EffectorKey { at: Tick(SEC), strength: 2.0, phase: 0.0, falloff_mix: 1.0 }];
    assert_eq!(sample_keys(&one, Tick(0)).expect("keys").0, 2.0);
}

#[test]
fn a_keyed_effector_fades_in_over_time() {
    let copies = Repeater::line(3, Vec2::ZERO).instances().expect("copies");
    let e = effector(Falloff::Linear);
    let at = |t: i64| e.apply_all_keyed(&copies, &keys(), Tick(t)).expect("copies")[2].rotation_deg;
    assert_eq!(at(0), 0.0);
    // at 1 s the strength is 0.5 and the phase 0.25, so the last copy's weight is clamped to 1
    assert!((at(SEC) - 50.0).abs() < 1e-9);
    assert!((at(2 * SEC) - 100.0).abs() < 1e-9);
}

#[test]
fn hostile_keys_are_refused() {
    let k = |at: i64, strength: f64, phase: f64, mix: f64| EffectorKey { at: Tick(at), strength, phase, falloff_mix: mix };
    assert!(sample_keys(&[], Tick(0)).is_err());
    assert!(sample_keys(&[k(0, f64::NAN, 0.0, 1.0)], Tick(0)).is_err());
    assert!(sample_keys(&[k(0, 1.0, f64::INFINITY, 1.0)], Tick(0)).is_err());
    assert!(sample_keys(&[k(0, 1.0, 0.0, 1.5)], Tick(0)).is_err());
    assert!(sample_keys(&[k(5, 1.0, 0.0, 1.0), k(5, 1.0, 0.0, 1.0)], Tick(0)).is_err(), "equal times");
    assert!(sample_keys(&[k(5, 1.0, 0.0, 1.0), k(1, 1.0, 0.0, 1.0)], Tick(0)).is_err(), "out of order");
    let many: Vec<EffectorKey> = (0..65).map(|i| k(i, 1.0, 0.0, 1.0)).collect();
    assert!(sample_keys(&many, Tick(0)).is_err());
    // extreme ticks must not overflow
    assert!(sample_keys(&[k(i64::MIN, 0.0, 0.0, 0.0), k(i64::MAX, 1.0, 0.0, 1.0)], Tick(0)).is_ok());
}

#[test]
fn the_stagger_order_times_the_copies() {
    let mut r = Repeater::line(5, Vec2::ZERO);
    r.delay = Tick(SEC);
    let start = Tick(10 * SEC);
    let dur = Tick(2 * SEC);
    // forward: copy 3 starts 3 s after the start, so at +4 s it is halfway
    assert!((r.progress(3, Tick(14 * SEC), start, dur).expect("progress") - 0.5).abs() < 1e-12);
    r.order = StaggerOrder::Reverse;
    // reversed: copy 3 has rank 1 and is halfway at +2 s
    assert!((r.progress(3, Tick(12 * SEC), start, dur).expect("progress") - 0.5).abs() < 1e-12);
    r.order = StaggerOrder::FromCenter;
    assert_eq!(r.progress(2, Tick(10 * SEC), start, dur).expect("progress"), 0.0);
    assert!((r.progress(2, Tick(11 * SEC), start, dur).expect("progress") - 0.5).abs() < 1e-12);
    assert!(r.progress(5, Tick(0), start, dur).is_err());
}
