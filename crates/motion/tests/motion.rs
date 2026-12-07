//! Tests of the motion primitives: path geometry and speed, bake into native keyframes, errors,
//! stagger timing. The golden files are in `tests/golden/` (re-bless with `CFA4_BLESS=1`).

use cfa4_geom::Vec2;
use cfa4_motion::limits::*;
use cfa4_motion::{BakedKey, MotionPath, PathEase, StaggerOrder, Waypoint, unit_progress, unit_rank};
use cfa4_project::{Interpolation, Keyframe, Param, ParamValue};
use cfa4_time::{TICKS_PER_SECOND, Tick};

const SEC: i64 = TICKS_PER_SECOND;

fn wp(x: f64, y: f64) -> Waypoint {
    Waypoint::new(x, y)
}

fn s_curve() -> MotionPath {
    MotionPath::new(&[wp(100.0, 900.0), wp(500.0, 200.0), wp(900.0, 800.0), wp(1500.0, 300.0)]).expect("valid path")
}

fn dist(a: Vec2, b: Vec2) -> f64 {
    (a - b).length()
}

#[test]
fn a_two_point_path_is_the_straight_line() {
    let p = MotionPath::new(&[wp(0.0, 0.0), wp(300.0, 400.0)]).expect("path");
    assert!((p.length() - 500.0).abs() < 1e-6);
    let mid = p.position_at(0.5);
    assert!(dist(mid, Vec2::new(150.0, 200.0)) < 1e-6);
    assert_eq!(p.position_at(0.0), Vec2::new(0.0, 0.0));
    assert!(dist(p.position_at(1.0), Vec2::new(300.0, 400.0)) < 1e-9);
}

#[test]
fn the_path_is_walked_at_constant_speed() {
    // Uneven waypoint spacing must not change the speed: equal steps of u cover equal distance.
    let p = s_curve();
    let n = 200;
    let pts: Vec<Vec2> = (0..=n).map(|k| p.position_at(k as f64 / n as f64)).collect();
    let steps: Vec<f64> = pts.windows(2).map(|w| dist(w[0], w[1])).collect();
    let mean = steps.iter().sum::<f64>() / steps.len() as f64;
    for (i, s) in steps.iter().enumerate() {
        assert!((s - mean).abs() / mean < 0.02, "step {i} is {s}, mean {mean}");
    }
}

#[test]
fn the_smooth_path_runs_through_its_waypoints() {
    let p = s_curve();
    let dense: Vec<Vec2> = (0..=4000).map(|k| p.position_at(k as f64 / 4000.0)).collect();
    for w in [Vec2::new(500.0, 200.0), Vec2::new(900.0, 800.0)] {
        let nearest = dense.iter().map(|q| dist(*q, w)).fold(f64::MAX, f64::min);
        assert!(nearest < 1.0, "waypoint {w:?} is {nearest} px from the path");
    }
    assert_eq!(dense[0], Vec2::new(100.0, 900.0));
    assert!(dist(dense[4000], Vec2::new(1500.0, 300.0)) < 1e-6);
}

#[test]
fn explicit_handles_bend_the_path() {
    let straight = MotionPath::new(&[wp(0.0, 0.0), wp(300.0, 0.0)]).expect("path");
    let bent = MotionPath::new(&[
        Waypoint { at: Vec2::new(0.0, 0.0), handle_in: None, handle_out: Some(Vec2::new(0.0, 200.0)) },
        Waypoint { at: Vec2::new(300.0, 0.0), handle_in: Some(Vec2::new(0.0, 200.0)), handle_out: None },
    ])
    .expect("path");
    assert!(bent.length() > straight.length());
    assert!(bent.position_at(0.5).y > 100.0);
}

#[test]
fn a_zero_length_path_stays_put_and_odd_fractions_are_safe() {
    let p = MotionPath::new(&[wp(5.0, 5.0), wp(5.0, 5.0)]).expect("path");
    assert_eq!(p.length(), 0.0);
    assert_eq!(p.position_at(0.7), Vec2::new(5.0, 5.0));
    let q = s_curve();
    assert_eq!(q.position_at(f64::NAN), q.position_at(0.0));
    assert_eq!(q.position_at(-3.0), q.position_at(0.0));
    assert_eq!(q.position_at(9.0), q.position_at(1.0));
    assert_eq!(q.position_at(f64::INFINITY), q.position_at(0.0));
}

#[test]
fn bad_paths_and_bakes_are_refused_with_stable_codes() {
    let code = |r: Result<MotionPath, cfa4_motion::MotionError>| r.expect_err("must fail").code;
    assert_eq!(code(MotionPath::new(&[wp(0.0, 0.0)])), "MOTION_PATH_POINTS");
    assert_eq!(code(MotionPath::new(&[])), "MOTION_PATH_POINTS");
    let many: Vec<Waypoint> = (0..=MAX_WAYPOINTS).map(|i| wp(i as f64, 0.0)).collect();
    assert_eq!(code(MotionPath::new(&many)), "MOTION_PATH_POINTS");
    assert_eq!(code(MotionPath::new(&[wp(0.0, 0.0), wp(f64::NAN, 1.0)])), "MOTION_PATH_COORD");
    assert_eq!(code(MotionPath::new(&[wp(0.0, 0.0), wp(MAX_COORD * 2.0, 1.0)])), "MOTION_PATH_COORD");
    let bad_handle = Waypoint { at: Vec2::ZERO, handle_in: None, handle_out: Some(Vec2::new(f64::INFINITY, 0.0)) };
    assert_eq!(code(MotionPath::new(&[bad_handle, wp(1.0, 1.0)])), "MOTION_PATH_COORD");

    let p = s_curve();
    let t = |d: i64| Tick(d);
    for keys in [0, 1, MAX_BAKE_KEYS + 1] {
        assert_eq!(p.bake(t(0), t(SEC), PathEase::Linear, keys).expect_err("keys").code, "MOTION_BAKE_KEYS");
    }
    for d in [0, -5] {
        assert_eq!(p.bake(t(0), t(d), PathEase::Linear, 5).expect_err("duration").code, "MOTION_BAKE_DURATION");
    }
    for tol in [0.0, -1.0, f64::NAN] {
        assert_eq!(p.bake_within(t(0), t(SEC), PathEase::Linear, tol).expect_err("tolerance").code, "MOTION_BAKE_TOLERANCE");
    }
}

#[test]
fn bake_times_are_exact_tick_fractions() {
    let p = s_curve();
    let start = Tick(7 * SEC);
    let dur = Tick(SEC + 1);
    let keys = p.bake(start, dur, PathEase::Linear, 5).expect("bake");
    assert_eq!(keys.len(), 5);
    assert_eq!(keys[0].time, start);
    assert_eq!(keys[4].time, start + dur);
    for w in keys.windows(2) {
        assert!(w[0].time < w[1].time);
    }
    assert_eq!(keys[2].time, start + dur.mul_ratio(2, 4));
}

#[test]
fn eased_bakes_start_and_end_on_the_path_ends() {
    let p = s_curve();
    for ease in [PathEase::Linear, PathEase::EaseIn, PathEase::EaseOut, PathEase::EaseInOut] {
        let k = p.bake(Tick(0), Tick(SEC), ease, 9).expect("bake");
        assert_eq!(k[0].value, p.position_at(0.0));
        assert!(dist(k[8].value, p.position_at(1.0)) < 1e-9);
    }
    // Ease-in covers less of the path in the first half than linear does.
    let lin = p.bake(Tick(0), Tick(SEC), PathEase::Linear, 3).expect("bake");
    let ein = p.bake(Tick(0), Tick(SEC), PathEase::EaseIn, 3).expect("bake");
    assert!(dist(ein[1].value, p.position_at(0.0)) < dist(lin[1].value, p.position_at(0.0)));
}

#[test]
fn bake_within_meets_its_tolerance_with_few_keys() {
    let p = s_curve();
    let tol = 0.5;
    let keys = p.bake_within(Tick(0), Tick(2 * SEC), PathEase::Linear, tol).expect("bake");
    assert!(keys.len() >= 3 && keys.len() <= 513, "{} keys", keys.len());
    // The baked polyline stays close to the curve everywhere, not only at span middles.
    let line = |u: f64| -> Vec2 {
        let f = u * (keys.len() - 1) as f64;
        let i = (f.floor() as usize).min(keys.len() - 2);
        keys[i].value.lerp(keys[i + 1].value, f - i as f64)
    };
    for k in 0..=2000 {
        let u = k as f64 / 2000.0;
        assert!(dist(line(u), p.position_at(u)) <= tol * 2.0, "u={u}");
    }
    // A looser tolerance never needs more keys.
    let loose = p.bake_within(Tick(0), Tick(2 * SEC), PathEase::Linear, 5.0).expect("bake");
    assert!(loose.len() <= keys.len());
}

#[test]
fn baked_keys_become_ordinary_editable_position_keyframes() {
    let p = s_curve();
    let baked = p.bake(Tick(SEC), Tick(3 * SEC), PathEase::EaseInOut, 17).expect("bake");
    let mut param = Param::new(ParamValue::Vec2(baked[0].value));
    for BakedKey { time, value } in &baked {
        param.put_keyframe(*time, ParamValue::Vec2(*value));
    }
    assert!(param.is_animated());
    assert_eq!(param.keyframes.len(), 17);
    // Evaluating the native parameter reproduces every baked key, and moves between them.
    for BakedKey { time, value } in &baked {
        assert!(dist(param.vec2_at(*time), *value) < 1e-9);
    }
    let between = param.vec2_at(Tick(SEC + 3 * SEC / 32));
    assert!(between.x.is_finite() && between.y.is_finite());
    let _: &Keyframe = &param.keyframes[0];
}

#[test]
fn stagger_ranks_follow_the_order() {
    let ranks = |n: usize, o: StaggerOrder| -> Vec<usize> { (0..n).map(|i| unit_rank(i, n, o).expect("rank")).collect() };
    assert_eq!(ranks(4, StaggerOrder::Forward), [0, 1, 2, 3]);
    assert_eq!(ranks(4, StaggerOrder::Reverse), [3, 2, 1, 0]);
    assert_eq!(ranks(5, StaggerOrder::FromCenter), [2, 1, 0, 1, 2]);
    assert_eq!(ranks(4, StaggerOrder::FromCenter), [1, 0, 0, 1]);
    assert_eq!(ranks(5, StaggerOrder::ToCenter), [0, 1, 2, 1, 0]);
    assert_eq!(ranks(4, StaggerOrder::ToCenter), [0, 1, 1, 0]);
    assert_eq!(ranks(1, StaggerOrder::FromCenter), [0]);
    assert_eq!(unit_rank(0, 0, StaggerOrder::Forward).expect_err("count").code, "MOTION_STAGGER_COUNT");
    assert_eq!(unit_rank(0, MAX_UNITS + 1, StaggerOrder::Forward).expect_err("count").code, "MOTION_STAGGER_COUNT");
    assert_eq!(unit_rank(3, 3, StaggerOrder::Forward).expect_err("index").code, "MOTION_STAGGER_INDEX");
}

#[test]
fn stagger_progress_is_exact_at_the_edges() {
    let (start, dur, delay) = (Tick(SEC), Tick(SEC / 2), Tick(SEC / 10));
    // Unit with rank 3 starts at 1 s + 0.3 s.
    let begin = Tick(SEC + 3 * (SEC / 10));
    assert_eq!(unit_progress(3, begin - Tick(1), start, dur, delay), 0.0);
    assert_eq!(unit_progress(3, begin, start, dur, delay), 0.0);
    assert!((unit_progress(3, begin + Tick(SEC / 4), start, dur, delay) - 0.5).abs() < 1e-12);
    assert_eq!(unit_progress(3, begin + dur, start, dur, delay), 1.0);
    assert_eq!(unit_progress(3, begin + dur + Tick(SEC), start, dur, delay), 1.0);
    // A zero duration is a step; huge values do not overflow.
    assert_eq!(unit_progress(0, start, start, Tick(0), delay), 0.0);
    assert_eq!(unit_progress(0, start + Tick(1), start, Tick(0), delay), 1.0);
    assert_eq!(unit_progress(usize::MAX, Tick::MAX, Tick::MAX, Tick::MAX, Tick::MAX), 0.0);
}

// ---- golden files -------------------------------------------------------------------------------

fn check_golden(name: &str, text: &str) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden").join(name);
    if std::env::var_os("CFA4_BLESS").is_some() {
        std::fs::write(&path, text).expect("write golden");
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("missing golden {name}: {e}; run with CFA4_BLESS=1"));
    let (got_lines, want_lines): (Vec<_>, Vec<_>) = (text.lines().collect(), want.lines().collect());
    assert_eq!(got_lines.len(), want_lines.len(), "{name}: line count");
    for (i, (g, w)) in got_lines.iter().zip(&want_lines).enumerate() {
        let (gf, wf): (Vec<&str>, Vec<&str>) = (g.split_whitespace().collect(), w.split_whitespace().collect());
        assert_eq!(gf.len(), wf.len(), "{name}:{}: columns", i + 1);
        for (a, b) in gf.iter().zip(&wf) {
            match (a.parse::<f64>(), b.parse::<f64>()) {
                (Ok(x), Ok(y)) => assert!((x - y).abs() <= 1e-6, "{name}:{}: {x} vs {y}", i + 1),
                _ => assert_eq!(a, b, "{name}:{}", i + 1),
            }
        }
    }
}

#[test]
fn golden_motion_path_bake() {
    let p = s_curve();
    let mut out = String::from("# S-curve through 4 waypoints, 2 s, ease-in-out, 9 keys: time_ticks x y\n");
    out += &format!("# length {:.6}\n", p.length());
    for k in p.bake(Tick(0), Tick(2 * SEC), PathEase::EaseInOut, 9).expect("bake") {
        out += &format!("{} {:.6} {:.6}\n", k.time.0, k.value.x, k.value.y);
    }
    check_golden("motion_path_s_curve.txt", &out);
}

#[test]
fn golden_easing_curves_of_the_existing_keyframe_system() {
    // Characterises the editor's own easing (what recipe easings are mapped onto): value of a 0 -> 1
    // segment of 1000 ticks at every tenth, for every interpolation.
    let mut out = String::from("# interpolation u=0.0 0.1 ... 1.0 (value of a 0->1 segment)\n");
    for interp in Interpolation::ALL {
        let mut param = Param::new(ParamValue::Float(0.0));
        let mut a = Keyframe::new(Tick(0), ParamValue::Float(0.0));
        a.interp = interp;
        param.keyframes.push(a);
        param.keyframes.push(Keyframe::new(Tick(1000), ParamValue::Float(1.0)));
        let row: Vec<String> = (0..=10).map(|i| format!("{:.6}", param.f64_at(Tick(i * 100)))).collect();
        out += &format!("{:?} {}\n", interp, row.join(" "));
    }
    check_golden("easing_curves.txt", &out);
}

#[test]
fn easing_curves_have_their_defining_properties() {
    let at = |interp: Interpolation, i: i64| -> f64 {
        let mut param = Param::new(ParamValue::Float(0.0));
        let mut a = Keyframe::new(Tick(0), ParamValue::Float(0.0));
        a.interp = interp;
        param.keyframes.push(a);
        param.keyframes.push(Keyframe::new(Tick(1000), ParamValue::Float(1.0)));
        param.f64_at(Tick(i * 100))
    };
    for interp in Interpolation::ALL {
        if interp == Interpolation::Hold {
            assert_eq!(at(interp, 5), 0.0);
            continue;
        }
        assert!(at(interp, 0).abs() < 1e-9 && (at(interp, 10) - 1.0).abs() < 1e-9, "{interp:?} ends");
    }
    // Smooth in-out curves are symmetric and slow at both ends.
    for interp in [Interpolation::Sine, Interpolation::Expo, Interpolation::Circ] {
        assert!((at(interp, 5) - 0.5).abs() < 1e-9, "{interp:?}");
        assert!(at(interp, 1) < 0.1 && at(interp, 9) > 0.9, "{interp:?}");
    }
    // Overshoot, elastic and bounce leave the [0, 1] range on purpose; bounce stays inside.
    assert!((1..10).any(|i| at(Interpolation::Overshoot, i) > 1.0));
    assert!((1..10).any(|i| at(Interpolation::Elastic, i) > 1.0));
    assert!((1..10).all(|i| at(Interpolation::Bounce, i) <= 1.0));
}

#[test]
fn the_documented_recipe_easing_mapping_gives_the_documented_shapes() {
    // README table: (interpolation of key a, interpolation of key b) per recipe easing.
    let curve = |a: Interpolation, b: Interpolation, i: i64| -> f64 {
        let mut param = Param::new(ParamValue::Float(0.0));
        let mut ka = Keyframe::new(Tick(0), ParamValue::Float(0.0));
        ka.interp = a;
        let mut kb = Keyframe::new(Tick(1000), ParamValue::Float(1.0));
        kb.interp = b;
        param.keyframes.push(ka);
        param.keyframes.push(kb);
        param.f64_at(Tick(i * 100))
    };
    let lin = Interpolation::Linear;
    // linear
    assert!((curve(lin, lin, 3) - 0.3).abs() < 1e-9);
    // ease_in = slow start
    assert!(curve(Interpolation::EaseOut, lin, 1) < 0.05);
    assert!(curve(Interpolation::EaseOut, lin, 5) < 0.5);
    // ease_out = slow end
    assert!(curve(lin, Interpolation::EaseIn, 9) > 0.95);
    assert!(curve(lin, Interpolation::EaseIn, 5) > 0.5);
    // ease_in_out = slow at both ends, symmetric
    let io = |i| curve(Interpolation::Bezier, lin, i);
    assert!(io(1) < 0.05 && io(9) > 0.95 && (io(5) - 0.5).abs() < 1e-9 && (io(2) + io(8) - 1.0).abs() < 1e-9);
    // hold keeps the value until the next key
    assert_eq!(curve(Interpolation::Hold, lin, 9), 0.0);
}
