//! Tracking benchmark (CFA4-CLASSIC-TRACKERS-001, T1): both classic trackers over the same set of
//! synthetic sequences with known motion, scored the same way, with a baseline per sequence.
//!
//! Each scenario renders a textured object over a textured background at a known position and
//! scale for every frame. A tracker follows the object from frame 0 and is scored on the distance
//! between where it says the object centre is and where it is (the truth), per frame, until it
//! reports the object lost. The baselines asserted below are the measured results of the first
//! run with a margin; a tracker that gets worse trips them, and one that gets better can tighten
//! them. `cargo test -p cfa4-render --release track_bench -- --nocapture` prints the table.
//!
//! Everything here is generated in code (nothing is read from disk, nothing is committed), and
//! the generator is deterministic, so the numbers are the same on every machine.

use cfa4_geom::Vec2;
use cfa4_project::TrackMethod;

use crate::cftrack::{CorrTracker, Follow, Follower};
use crate::template::TemplateTracker;
use crate::track::{Gray, Prepared, track_step};

const W: usize = 320;
const H: usize = 260;
const R: f64 = 35.0;

fn hash(u: f64, v: f64, cell: f64) -> f64 {
    let (iu, iv) = ((u / cell).floor() as i64, (v / cell).floor() as i64);
    let mut x = (iu.wrapping_mul(73_856_093) ^ iv.wrapping_mul(19_349_663)) as u64;
    x ^= x >> 13;
    x = x.wrapping_mul(0x5bd1_e995);
    (x >> 40) as f64 / (1u64 << 24) as f64
}

/// The object's look in its own coordinates (`None` outside it).
type Look = fn(Vec2) -> Option<f64>;

fn textured(o: Vec2) -> Option<f64> {
    (o.length() < 40.0).then(|| 0.55 + 0.3 * hash(o.x + 200.0, o.y + 300.0, 5.0) + 0.1 * (o.x * 0.3).sin())
}

fn plain(o: Vec2) -> Option<f64> {
    (o.length() < 40.0).then_some(0.85)
}

/// Where the object is in one frame.
#[derive(Clone, Copy)]
struct Pose {
    c: Vec2,
    scale: f64,
    /// Turn in radians.
    turn: f64,
}

/// What happens to the picture besides the object's own motion.
#[derive(Clone, Copy, Default)]
struct Damage {
    /// Box blur radius (pixels) along x: motion blur.
    blur: usize,
    /// Amplitude of deterministic noise.
    noise: f64,
    /// Frames `[from, to)` during which a bar covers the right third of the object.
    occlude: Option<(usize, usize)>,
    /// Frames `[from, to)` during which the object is not in the picture at all (hidden behind
    /// something big): only the background is drawn.
    hide: Option<(usize, usize)>,
}

fn nothing(_: Vec2) -> Option<f64> {
    None
}

fn render(look: Look, pose: Pose, k: usize, dmg: Damage) -> Gray {
    let look: Look = if dmg.hide.is_some_and(|(from, to)| (from..to).contains(&k)) { nothing } else { look };
    let (sn, cs) = pose.turn.sin_cos();
    let mut px = vec![0.0f32; W * H];
    for y in 0..H {
        for x in 0..W {
            let mut acc = 0.0;
            for (ox, oy) in [(0.25, 0.25), (0.75, 0.25), (0.25, 0.75), (0.75, 0.75)] {
                let p = Vec2::new(x as f64 + ox - 0.5, y as f64 + oy - 0.5);
                let d = (p - pose.c) * (1.0 / pose.scale);
                let o = Vec2::new(d.x * cs + d.y * sn, -d.x * sn + d.y * cs);
                acc += look(o).unwrap_or_else(|| 0.3 + 0.15 * hash(p.x + 700.0, p.y, 9.0) + 0.05 * ((p.x * 0.13).sin() * (p.y * 0.11).cos()));
            }
            px[y * W + x] = (acc / 4.0) as f32;
        }
    }
    if let Some((from, to)) = dmg.occlude
        && (from..to).contains(&k)
    {
        let x0 = (pose.c.x + R * pose.scale / 3.0).max(0.0) as usize;
        let x1 = ((pose.c.x + R * pose.scale * 1.3) as usize).min(W);
        for y in 0..H {
            for x in x0..x1 {
                px[y * W + x] = 0.1;
            }
        }
    }
    if dmg.blur > 0 {
        let src = px.clone();
        for y in 0..H {
            for x in 0..W {
                let (lo, hi) = (x.saturating_sub(dmg.blur), (x + dmg.blur).min(W - 1));
                px[y * W + x] = src[y * W + lo..=y * W + hi].iter().sum::<f32>() / (hi - lo + 1) as f32;
            }
        }
    }
    if dmg.noise > 0.0 {
        for (i, v) in px.iter_mut().enumerate() {
            *v += (dmg.noise * (hash(i as f64, k as f64 * 31.0, 1.0) - 0.5)) as f32;
        }
    }
    Gray::new(W, H, px)
}

fn circle(c: Vec2, r: f64) -> Vec<Vec2> {
    (0..32).map(|i| c + Vec2::new((i as f64 / 32.0 * std::f64::consts::TAU).cos() * r, (i as f64 / 32.0 * std::f64::consts::TAU).sin() * r)).collect()
}

struct Scenario {
    name: &'static str,
    frames: usize,
    look: Look,
    pose: fn(usize) -> Pose,
    dmg: Damage,
}

fn at(c: Vec2) -> Pose {
    Pose { c, scale: 1.0, turn: 0.0 }
}

fn scenarios() -> Vec<Scenario> {
    vec![
        Scenario {
            name: "slow drift",
            frames: 25,
            look: textured,
            pose: |k| at(Vec2::new(110.0 + 3.0 * k as f64, 120.0 + 1.5 * k as f64 + 4.0 * (k as f64 * 0.4).sin())),
            dmg: Damage::default(),
        },
        Scenario {
            name: "fast move",
            frames: 20,
            look: textured,
            pose: |k| at(Vec2::new(60.0 + 11.0 * k as f64, 130.0 + 3.0 * k as f64)),
            dmg: Damage::default(),
        },
        Scenario { name: "accelerating", frames: 20, look: textured, pose: |k| at(Vec2::new(70.0 + 0.6 * (k * k) as f64, 130.0)), dmg: Damage::default() },
        Scenario {
            name: "growing",
            frames: 20,
            look: textured,
            pose: |k| Pose { c: Vec2::new(160.0, 130.0), scale: 1.0 + 0.015 * k as f64, turn: 0.0 },
            dmg: Damage::default(),
        },
        Scenario {
            name: "turning",
            frames: 20,
            look: textured,
            pose: |k| Pose { c: Vec2::new(110.0 + 3.0 * k as f64, 130.0), scale: 1.0, turn: (1.5 * k as f64).to_radians() },
            dmg: Damage::default(),
        },
        Scenario { name: "plain object", frames: 25, look: plain, pose: |k| at(Vec2::new(110.0 + 3.0 * k as f64, 130.0)), dmg: Damage::default() },
        Scenario {
            name: "motion blur",
            frames: 20,
            look: textured,
            pose: |k| at(Vec2::new(70.0 + 8.0 * k as f64, 130.0)),
            dmg: Damage { blur: 3, ..Damage::default() },
        },
        Scenario {
            name: "noise",
            frames: 20,
            look: textured,
            pose: |k| at(Vec2::new(110.0 + 3.0 * k as f64, 130.0)),
            dmg: Damage { noise: 0.12, ..Damage::default() },
        },
        Scenario {
            name: "partial occlusion",
            frames: 24,
            look: textured,
            pose: |k| at(Vec2::new(110.0 + 3.0 * k as f64, 130.0)),
            dmg: Damage { occlude: Some((8, 14)), ..Damage::default() },
        },
    ]
}

/// How well one tracker did on one scenario.
#[derive(Clone, Debug)]
struct Score {
    /// Frames followed before the tracker said it lost the object (all of them if it never did).
    followed: usize,
    mean_err: f64,
    max_err: f64,
}

fn score(errs: &[f64], frames: usize) -> Score {
    let mean = if errs.is_empty() { f64::INFINITY } else { errs.iter().sum::<f64>() / errs.len() as f64 };
    Score { followed: errs.len().min(frames), mean_err: mean, max_err: errs.iter().cloned().fold(0.0, f64::max) }
}

fn run_points(s: &Scenario) -> Score {
    let p0 = (s.pose)(0).c;
    let mut region = circle(p0, R);
    let mut probe = p0;
    let mut prev = Prepared::new(render(s.look, (s.pose)(0), 0, s.dmg));
    let mut errs = Vec::new();
    for k in 1..s.frames {
        let cur = Prepared::new(render(s.look, (s.pose)(k), k, s.dmg));
        let Some(step) = track_step(&prev, &cur, &region, TrackMethod::PositionScaleRotation) else { break };
        region = region.iter().map(|&v| step.transform.apply(v)).collect();
        probe = step.transform.apply(probe);
        errs.push((probe - (s.pose)(k).c).length());
        prev = cur;
    }
    score(&errs, s.frames - 1)
}

fn run_template(s: &Scenario) -> Score {
    let f0 = render(s.look, (s.pose)(0), 0, s.dmg);
    let Some(mut t) = TemplateTracker::new(&f0, &circle((s.pose)(0).c, R)) else { return score(&[], s.frames - 1) };
    let mut errs = Vec::new();
    for k in 1..s.frames {
        if t.update(&render(s.look, (s.pose)(k), k, s.dmg)).is_none() {
            break;
        }
        errs.push((t.center() - (s.pose)(0).c - ((s.pose)(k).c - (s.pose)(0).c)).length());
    }
    score(&errs, s.frames - 1)
}

fn run_correlation(s: &Scenario) -> Score {
    let f0 = render(s.look, (s.pose)(0), 0, s.dmg);
    let Some(mut t) = CorrTracker::new(&f0, &circle((s.pose)(0).c, R), true) else { return score(&[], s.frames - 1) };
    let mut errs = Vec::new();
    for k in 1..s.frames {
        if t.update(&render(s.look, (s.pose)(k), k, s.dmg)).is_none() {
            break;
        }
        errs.push((t.center() - (s.pose)(k).c).length());
    }
    score(&errs, s.frames - 1)
}

/// The measured table, printed for the record (`--nocapture`).
#[test]
fn track_bench_report() {
    println!("{:<20} {:>26} {:>26}", "scenario", "points (n, mean, max)", "correlation (n, mean, max)");
    for s in scenarios() {
        let (p, c) = (run_points(&s), run_correlation(&s));
        println!("{:<20} {:>8} {:>8.2} {:>8.2} {:>8} {:>8.2} {:>8.2}", s.name, p.followed, p.mean_err, p.max_err, c.followed, c.mean_err, c.max_err);
    }
}

/// The baseline of one tracker on one scenario: at least `followed` frames, mean and worst error
/// at most the given pixels. Measured on the first run (see the table in `track_bench_report`),
/// with a margin of about 50 % plus half a pixel so a rounding change does not trip them.
struct Baseline {
    scenario: &'static str,
    followed: usize,
    mean: f64,
    max: f64,
}

/// `frames - 1` is "never lost".
const POINTS: &[Baseline] = &[
    Baseline { scenario: "slow drift", followed: 24, mean: 0.7, max: 1.0 },
    Baseline { scenario: "fast move", followed: 19, mean: 0.6, max: 0.6 },
    Baseline { scenario: "accelerating", followed: 18, mean: 1.7, max: 2.8 },
    Baseline { scenario: "growing", followed: 19, mean: 0.9, max: 1.5 },
    Baseline { scenario: "turning", followed: 19, mean: 1.8, max: 3.3 },
    Baseline { scenario: "motion blur", followed: 19, mean: 0.7, max: 0.9 },
    // known weaknesses (CFA4-CLASSIC-TRACKERS-001 T2): noise costs accuracy, an occluded object
    // stops the tracker, a plain object has no corners to follow. Tighten when T2 lands.
    Baseline { scenario: "noise", followed: 19, mean: 6.3, max: 9.7 },
    Baseline { scenario: "partial occlusion", followed: 7, mean: 0.5, max: 0.5 },
];

/// The template tracker is exact on translation (also plain and noisy objects) and, by design,
/// does not follow scale or rotation or an occlusion: those rows record the known limits.
const TEMPLATE: &[Baseline] = &[
    Baseline { scenario: "slow drift", followed: 24, mean: 0.8, max: 0.9 },
    Baseline { scenario: "fast move", followed: 19, mean: 0.8, max: 0.8 },
    Baseline { scenario: "accelerating", followed: 19, mean: 0.9, max: 2.6 },
    Baseline { scenario: "plain object", followed: 24, mean: 0.8, max: 0.8 },
    Baseline { scenario: "motion blur", followed: 19, mean: 0.8, max: 0.9 },
    Baseline { scenario: "noise", followed: 19, mean: 0.9, max: 1.0 },
    // known limits: the template does not scale or turn, and an occluded object ends the track
    // (it stops instead of wandering off: the match score falls below MIN_ZNCC)
    Baseline { scenario: "growing", followed: 9, mean: 4.5, max: 8.5 },
    Baseline { scenario: "turning", followed: 8, mean: 0.8, max: 0.9 },
    Baseline { scenario: "partial occlusion", followed: 7, mean: 0.8, max: 0.9 },
];

const CORRELATION: &[Baseline] = &[
    Baseline { scenario: "slow drift", followed: 24, mean: 1.2, max: 1.6 },
    Baseline { scenario: "fast move", followed: 19, mean: 3.7, max: 5.1 },
    Baseline { scenario: "accelerating", followed: 19, mean: 2.1, max: 3.9 },
    Baseline { scenario: "growing", followed: 19, mean: 1.0, max: 1.3 },
    Baseline { scenario: "turning", followed: 19, mean: 1.2, max: 2.1 },
    Baseline { scenario: "plain object", followed: 24, mean: 2.0, max: 2.5 },
    Baseline { scenario: "motion blur", followed: 19, mean: 1.7, max: 2.1 },
    Baseline { scenario: "noise", followed: 19, mean: 1.6, max: 3.4 },
    Baseline { scenario: "partial occlusion", followed: 23, mean: 1.0, max: 2.0 },
];

fn check(tracker: &str, baselines: &[Baseline], run: fn(&Scenario) -> Score) {
    let all = scenarios();
    for b in baselines {
        let s = all.iter().find(|s| s.scenario_name() == b.scenario).expect("known scenario");
        let r = run(s);
        println!("{tracker} / {}: followed {} of {}, mean {:.2}, max {:.2} px", b.scenario, r.followed, s.frames - 1, r.mean_err, r.max_err);
        assert!(r.followed >= b.followed, "{tracker} / {}: followed {} frames, baseline {}", b.scenario, r.followed, b.followed);
        assert!(r.mean_err <= b.mean, "{tracker} / {}: mean error {:.2} px, baseline {}", b.scenario, r.mean_err, b.mean);
        assert!(r.max_err <= b.max, "{tracker} / {}: worst error {:.2} px, baseline {}", b.scenario, r.max_err, b.max);
    }
}

impl Scenario {
    fn scenario_name(&self) -> &'static str {
        self.name
    }
}

#[test]
fn point_tracker_keeps_its_baseline() {
    check("points", POINTS, run_points);
    // a plain object has no corners: the point tracker gives up at once (the correlation tracker
    // is the answer there)
    let plain = scenarios().into_iter().find(|s| s.name == "plain object").expect("scenario");
    assert_eq!(run_points(&plain).followed, 0);
}

#[test]
fn template_tracker_keeps_its_baseline() {
    check("template", TEMPLATE, run_template);
}

#[test]
fn correlation_tracker_keeps_its_baseline() {
    check("correlation", CORRELATION, run_correlation);
}

/// The generator itself: the truth the trackers are scored against is what is drawn.
#[test]
fn bench_frames_put_the_object_where_the_pose_says() {
    let s = &scenarios()[0];
    let (a, b) = (render(s.look, (s.pose)(0), 0, s.dmg), render(s.look, (s.pose)(0), 0, s.dmg));
    assert_eq!(a.px, b.px, "deterministic");
    let moved = render(s.look, (s.pose)(10), 10, s.dmg);
    assert_ne!(a.px, moved.px);
    // the object is brighter than the background around its centre
    let c = (s.pose)(10).c;
    let inside = moved.px[c.y as usize * W + c.x as usize];
    assert!(inside > 0.4, "{inside}");
}

/// The correlation tracker through a [`Follower`] (the way the commands use it).
fn run_follower(s: &Scenario, patience: usize) -> (Score, Follower) {
    let f0 = render(s.look, (s.pose)(0), 0, s.dmg);
    let mut f = Follower::new(CorrTracker::new(&f0, &circle((s.pose)(0).c, R), true).expect("tracker"), patience);
    // where the object is, carried by the transforms the follower hands out
    let mut probe = (s.pose)(0).c;
    let mut errs = Vec::new();
    for k in 1..s.frames {
        match f.step(&render(s.look, (s.pose)(k), k, s.dmg)) {
            Follow::Tracked { transform, .. } => {
                probe = transform.apply(probe);
                errs.push((probe - (s.pose)(k).c).length());
            }
            Follow::Coasting { .. } => {}
            Follow::Lost => break,
        }
    }
    (score(&errs, s.frames - 1), f)
}

fn hidden_scenario() -> Scenario {
    // a steady walk, hidden completely for frames 8..16
    Scenario {
        name: "hidden object",
        frames: 30,
        look: textured,
        pose: |k| at(Vec2::new(60.0 + 4.0 * k as f64, 130.0)),
        dmg: Damage { hide: Some((8, 16)), ..Damage::default() },
    }
}

/// Without patience a hidden object ends the track (as before); with it the follower waits where
/// the object should be, finds it again, and the transforms it hands out still land on it.
#[test]
fn follower_finds_an_object_that_was_hidden_again() {
    let s = hidden_scenario();
    let (plain, f0) = run_follower(&s, 0);
    assert!(plain.followed <= 8, "followed {} frames, the object is hidden from frame 8", plain.followed);
    assert_eq!(f0.recovered, 0);
    let (kept, f) = run_follower(&s, 12);
    // 29 steps, 8 of them hidden: 21 tracked, one recovery
    assert_eq!(kept.followed, 21, "{kept:?}");
    assert_eq!(f.recovered, 1);
    assert!(kept.max_err < 4.0, "worst error after recovery {:.2} px", kept.max_err);
    println!(
        "hidden object: patience 0 followed {}; patience 12 followed {}, mean {:.2}, max {:.2} px",
        plain.followed, kept.followed, kept.mean_err, kept.max_err
    );
}

/// An object that never comes back ends the track after the patience, not before and not never.
#[test]
fn follower_gives_up_after_its_patience() {
    let s = Scenario { dmg: Damage { hide: Some((8, 30)), ..Damage::default() }, ..hidden_scenario() };
    for patience in [0usize, 3, 7] {
        let (r, f) = run_follower(&s, patience);
        assert_eq!(f.recovered, 0);
        assert!(r.followed <= 8, "patience {patience}: followed {}", r.followed);
    }
    // the safety bound on the patience parameter
    let f0 = render(textured, at(Vec2::new(100.0, 100.0)), 0, Damage::default());
    let big = Follower::new(CorrTracker::new(&f0, &circle(Vec2::new(100.0, 100.0), R), false).expect("tracker"), usize::MAX);
    assert_eq!(big.patience(), crate::cftrack::MAX_PATIENCE);
}

/// Appearance tells a drift from a hold: the real object scores high, something else low.
#[test]
fn appearance_is_high_on_the_object_and_low_off_it() {
    let at0 = at(Vec2::new(160.0, 130.0));
    let f0 = render(textured, at0, 0, Damage::default());
    let mut t = CorrTracker::new(&f0, &circle(at0.c, R), false).expect("tracker");
    assert!(t.appearance(&f0) > 0.99, "{}", t.appearance(&f0));
    // the same position with the object gone: the background there is nothing like it
    let empty = render(nothing, at0, 0, Damage::default());
    assert!(t.appearance(&empty) < crate::cftrack::DRIFT_NCC, "{}", t.appearance(&empty));
    // a flat picture has no appearance at all
    let flat = Gray::new(W, H, vec![0.5; W * H]);
    assert_eq!(t.appearance(&flat), 0.0);
    t.coast(Vec2::new(1e9, -1e9));
    let c = t.center();
    assert!(c.x <= W as f64 && c.y >= 0.0, "coasting stays inside the frame: {c:?}");
    t.coast(Vec2::new(f64::NAN, 1.0));
    assert_eq!(t.center(), c, "a non-finite move is ignored");
}
