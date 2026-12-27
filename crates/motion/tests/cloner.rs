//! Tests of the repeater (Cloner), the effector and the trim path (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, D-3).

use cfa4_geom::Vec2;
use cfa4_motion::limits::*;
use cfa4_motion::{Delta, Effector, Falloff, Field, Layout, MotionPath, Repeater, StaggerOrder, TrimPath, Waypoint, phase_at};
use cfa4_time::{TICKS_PER_SECOND, Tick};

const SEC: i64 = TICKS_PER_SECOND;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_line_repeater_places_copies_at_multiples_of_the_step() {
    let r = Repeater::line(4, Vec2::new(10.0, 5.0));
    let c = r.instances().expect("copies");
    assert_eq!(c.len(), 4);
    assert_eq!(c[3].position, Vec2::new(30.0, 15.0));
    assert_eq!(c[0].scale, Vec2::new(1.0, 1.0));
    assert!(near(c[2].opacity, 1.0));
}

#[test]
fn steps_compound_per_copy() {
    let mut r = Repeater::line(3, Vec2::ZERO);
    r.scale_step = Vec2::new(0.5, 2.0);
    r.opacity_step = 0.5;
    r.rotation_step_deg = 15.0;
    let c = r.instances().expect("copies");
    assert_eq!(c[2].scale, Vec2::new(0.25, 4.0));
    assert!(near(c[2].opacity, 0.25));
    assert!(near(c[2].rotation_deg, 30.0));
}

#[test]
fn a_grid_fills_rows_left_to_right() {
    let mut r = Repeater::line(5, Vec2::ZERO);
    r.layout = Layout::Grid { columns: 2, spacing: Vec2::new(100.0, 50.0) };
    let c = r.instances().expect("copies");
    assert_eq!(c[0].position, Vec2::ZERO);
    assert_eq!(c[1].position, Vec2::new(100.0, 0.0));
    assert_eq!(c[4].position, Vec2::new(0.0, 100.0));
}

#[test]
fn a_full_circle_is_spread_evenly_without_doubling_the_first_copy() {
    let mut r = Repeater::line(4, Vec2::ZERO);
    r.layout = Layout::Circle { radius: 10.0, start_deg: 0.0, sweep_deg: 360.0 };
    let c = r.instances().expect("copies");
    assert!((c[1].position - Vec2::new(0.0, 10.0)).length() < 1e-9);
    assert!((c[2].position - Vec2::new(-10.0, 0.0)).length() < 1e-9);
    assert!((c[3].position - c[0].position).length() > 1.0);
}

#[test]
fn a_partial_arc_reaches_both_ends() {
    let mut r = Repeater::line(3, Vec2::ZERO);
    r.layout = Layout::Circle { radius: 10.0, start_deg: 0.0, sweep_deg: 90.0 };
    let c = r.instances().expect("copies");
    assert!((c[2].position - Vec2::new(0.0, 10.0)).length() < 1e-9);
}

#[test]
fn repeater_rejects_hostile_settings() {
    assert_eq!(Repeater::line(0, Vec2::ZERO).instances().expect_err("zero").code, "MOTION_REPEATER_COUNT");
    assert_eq!(Repeater::line(MAX_COPIES + 1, Vec2::ZERO).instances().expect_err("many").code, "MOTION_REPEATER_COUNT");
    assert_eq!(Repeater::line(2, Vec2::new(f64::NAN, 0.0)).instances().expect_err("nan").code, "MOTION_REPEATER_LAYOUT");
    let mut r = Repeater::line(2, Vec2::ZERO);
    r.layout = Layout::Grid { columns: 0, spacing: Vec2::ZERO };
    assert_eq!(r.instances().expect_err("columns").code, "MOTION_REPEATER_LAYOUT");
    let mut r = Repeater::line(2, Vec2::ZERO);
    r.opacity_step = f64::INFINITY;
    assert_eq!(r.instances().expect_err("opacity").code, "MOTION_REPEATER_STEP");
}

#[test]
fn a_runaway_scale_step_stays_finite() {
    let mut r = Repeater::line(MAX_COPIES, Vec2::ZERO);
    r.scale_step = Vec2::new(1_000.0, 1_000.0);
    r.opacity_step = 1_000.0;
    for c in r.instances().expect("copies") {
        assert!(c.scale.x.is_finite() && c.scale.y.is_finite() && (0.0..=1.0).contains(&c.opacity));
    }
}

#[test]
fn copy_progress_is_staggered_in_exact_ticks() {
    let mut r = Repeater::line(4, Vec2::ZERO);
    r.delay = Tick(SEC / 10);
    r.order = StaggerOrder::Reverse;
    let (start, dur) = (Tick(SEC), Tick(SEC));
    // Reverse: the last copy has rank 0 and starts first.
    assert_eq!(r.progress(3, Tick(SEC + SEC / 2), start, dur).expect("p"), 0.5);
    assert!(near(r.progress(0, Tick(SEC + SEC / 2), start, dur).expect("p"), 0.2));
    assert!(r.progress(4, start, start, dur).is_err());
}

fn copies() -> Vec<cfa4_motion::Instance> {
    Repeater::line(5, Vec2::new(100.0, 0.0)).instances().expect("copies")
}

fn lift() -> Delta {
    Delta { position: Vec2::new(0.0, -40.0), rotation_deg: 90.0, scale: Vec2::new(1.0, 1.0), opacity: -1.0 }
}

#[test]
fn a_linear_field_weights_by_position() {
    let e = Effector {
        field: Field::Linear { from: Vec2::ZERO, to: Vec2::new(400.0, 0.0) },
        falloff: Falloff::Linear,
        invert: false,
        strength: 1.0,
        delta: lift(),
    };
    let c = copies();
    assert!(near(e.weight(&c[0], 5, 0.0).expect("w"), 0.0));
    assert!(near(e.weight(&c[2], 5, 0.0).expect("w"), 0.5));
    assert!(near(e.weight(&c[4], 5, 0.0).expect("w"), 1.0));
    let moved = e.apply(&c[4], 5, 0.0).expect("apply");
    assert_eq!(moved.position, Vec2::new(400.0, -40.0));
    assert!(near(moved.rotation_deg, 90.0));
    assert!(near(moved.opacity, 0.0));
}

#[test]
fn a_radial_field_is_full_inside_and_zero_outside() {
    let e = Effector {
        field: Field::Radial { center: Vec2::ZERO, inner: 50.0, outer: 250.0 },
        falloff: Falloff::Linear,
        invert: false,
        strength: 1.0,
        delta: lift(),
    };
    let c = copies();
    assert!(near(e.weight(&c[0], 5, 0.0).expect("w"), 1.0));
    assert!(near(e.weight(&c[2], 5, 0.0).expect("w"), 0.25));
    assert!(near(e.weight(&c[4], 5, 0.0).expect("w"), 0.0));
    let inv = Effector { invert: true, ..e };
    assert!(near(inv.weight(&c[0], 5, 0.0).expect("w"), 0.0));
}

#[test]
fn the_random_field_repeats_and_depends_on_the_seed() {
    let mk = |seed| Effector { field: Field::Random { seed }, falloff: Falloff::Linear, invert: false, strength: 1.0, delta: lift() };
    let c = copies();
    let a: Vec<f64> = c.iter().map(|i| mk(7).weight(i, 5, 0.0).expect("w")).collect();
    let b: Vec<f64> = c.iter().map(|i| mk(7).weight(i, 5, 0.0).expect("w")).collect();
    let d: Vec<f64> = c.iter().map(|i| mk(8).weight(i, 5, 0.0).expect("w")).collect();
    assert_eq!(a, b);
    assert_ne!(a, d);
    assert!(a.iter().all(|w| (0.0..1.0).contains(w)));
}

#[test]
fn strength_zero_changes_nothing_and_step_falloff_is_hard() {
    let c = copies();
    let e = Effector { field: Field::Index, falloff: Falloff::Step, invert: false, strength: 0.0, delta: lift() };
    assert_eq!(e.apply_all(&c, 0.0).expect("all"), c);
    let e = Effector { strength: 1.0, ..e };
    let w: Vec<f64> = c.iter().map(|i| e.weight(i, 5, 0.0).expect("w")).collect();
    assert_eq!(w, vec![0.0, 0.0, 1.0, 1.0, 1.0]);
}

#[test]
fn effector_rejects_hostile_input() {
    let c = copies();
    let bad = Effector {
        field: Field::Radial { center: Vec2::ZERO, inner: 10.0, outer: 5.0 },
        falloff: Falloff::Linear,
        invert: false,
        strength: 1.0,
        delta: Delta::NONE,
    };
    assert_eq!(bad.weight(&c[0], 5, 0.0).expect_err("inverted").code, "MOTION_EFFECTOR_FIELD");
    let bad = Effector { strength: f64::NAN, ..bad_free() };
    assert_eq!(bad.weight(&c[0], 5, 0.0).expect_err("nan").code, "MOTION_EFFECTOR_DELTA");
    assert_eq!(bad_free().weight(&c[0], 0, 0.0).expect_err("count").code, "MOTION_EFFECTOR_INDEX");
    assert!(bad_free().weight(&c[0], 5, f64::NAN).is_ok());
}

fn bad_free() -> Effector {
    Effector { field: Field::Index, falloff: Falloff::Smooth, invert: false, strength: 1.0, delta: Delta::NONE }
}

#[test]
fn the_phase_sweep_follows_exact_ticks() {
    let (start, dur) = (Tick(SEC), Tick(2 * SEC));
    assert_eq!(phase_at(Tick(0), start, dur, -1.0, 1.0), -1.0);
    assert_eq!(phase_at(Tick(2 * SEC), start, dur, -1.0, 1.0), 0.0);
    assert_eq!(phase_at(Tick(9 * SEC), start, dur, -1.0, 1.0), 1.0);
}

fn line_path() -> MotionPath {
    MotionPath::new(&[Waypoint::new(0.0, 0.0), Waypoint::new(1000.0, 0.0)]).expect("path")
}

#[test]
fn trim_shows_the_window_of_an_open_path() {
    let t = TrimPath { start: 0.25, end: 0.75, offset: 0.0, closed: false };
    let lines = t.sample(&line_path(), 3).expect("sample");
    assert_eq!(lines.len(), 1);
    assert!((lines[0][0].x - 250.0).abs() < 1e-6 && (lines[0][2].x - 750.0).abs() < 1e-6);
}

#[test]
fn the_offset_moves_the_window_and_cuts_it_on_an_open_path() {
    let t = TrimPath { start: 0.0, end: 0.5, offset: 0.75, closed: false };
    let s = t.spans().expect("spans");
    assert_eq!(s.len(), 1);
    assert!(near(s[0].from, 0.75) && near(s[0].to, 1.0));
    let gone = TrimPath { offset: 2.0, ..t };
    assert!(gone.spans().expect("spans").is_empty());
}

#[test]
fn on_a_closed_path_the_window_wraps_into_two_spans() {
    let t = TrimPath { start: 0.0, end: 0.5, offset: 0.75, closed: true };
    let s = t.spans().expect("spans");
    assert_eq!(s.len(), 2);
    assert!(near(s[0].from, 0.75) && near(s[0].to, 1.0) && near(s[1].from, 0.0) && near(s[1].to, 0.25));
    let neg = TrimPath { offset: -0.25, ..t };
    assert!(near(neg.spans().expect("spans")[0].from, 0.75));
    assert_eq!(TrimPath::full(true).spans().expect("spans").len(), 1);
}

#[test]
fn an_empty_window_is_empty_and_blending_animates_it() {
    assert!(TrimPath { start: 0.5, end: 0.5, offset: 0.0, closed: false }.spans().expect("spans").is_empty());
    let a = TrimPath { start: 0.0, end: 0.0, offset: 0.0, closed: false };
    let b = TrimPath::full(false);
    let mid = a.blend(&b, 0.5);
    assert!(near(mid.end, 0.5));
    assert!(near(a.blend(&b, f64::NAN).end, 0.0));
    assert!(near(a.blend(&b, 7.0).end, 1.0));
}

#[test]
fn trim_rejects_hostile_input() {
    let p = line_path();
    let bad = TrimPath { start: 0.8, end: 0.2, offset: 0.0, closed: false };
    assert_eq!(bad.spans().expect_err("order").code, "MOTION_TRIM_RANGE");
    let bad = TrimPath { start: f64::NAN, end: 1.0, offset: 0.0, closed: false };
    assert_eq!(bad.spans().expect_err("nan").code, "MOTION_TRIM_RANGE");
    let bad = TrimPath { start: 0.0, end: 1.0, offset: f64::INFINITY, closed: true };
    assert_eq!(bad.spans().expect_err("offset").code, "MOTION_TRIM_OFFSET");
    assert_eq!(TrimPath::full(false).sample(&p, 1).expect_err("points").code, "MOTION_TRIM_POINTS");
    assert_eq!(TrimPath::full(false).sample(&p, MAX_TRIM_POINTS + 1).expect_err("points").code, "MOTION_TRIM_POINTS");
}
