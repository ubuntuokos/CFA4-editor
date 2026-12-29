//! CFA4-LINEART-001, phase L3, figure 1: the walking adult. Renders the figure with the L2 pen
//! (`cfa4_text::pen`) in 8 phases of the walk cycle, by day and by night, for the owner's review
//! (`CFA4_LINEART_DEMO_DIR=/dir cargo test -p cfa4-golden --test lineart_walker` writes the sheets),
//! and checks the figure-level rules of plan XII.3: no foot slides on the ground, the cycle closes,
//! the same input gives the same drawing, hostile input gives no panic.
//!
//! Golden: `crates/golden/goldens/lineart_walker.png` (a 640×360 window of the day sheet).

use cfa4_lineart::daynight::{night_tint, palette, to_rgb};
use cfa4_lineart::figures::{Build, ChildOutfit, Outfit, Prim, runner_child, walker};
use cfa4_lineart::gait::{Gait, GaitKind};
use cfa4_lineart::ink::{PEN, limb};
use cfa4_testkit::golden::{Rgba8, Tolerance, assert_golden, write_png};
use cfa4_text::pen::{hatch, resample, stroke_polyline, wobble};
use cfa4_text::raster::{Mask, Path, fill};
use std::path::PathBuf;

type F = [f32; 3];

struct Canvas {
    w: usize,
    h: usize,
    scale: f32,
    ox: f32,
    oy: f32,
    seed: u32,
    ink: F,
    rgb: Vec<F>,
}

impl Canvas {
    fn new(w: usize, h: usize, paper: F, ink: F) -> Self {
        Self { w, h, scale: 1.0, ox: 0.0, oy: 0.0, seed: 7, ink, rgb: vec![paper; w * h] }
    }
    fn px(&self, p: (f32, f32)) -> (f32, f32) {
        (p.0 * self.scale + self.ox, p.1 * self.scale + self.oy)
    }
    fn layer(&mut self, m: &Mask, c: F) {
        for (d, &a) in self.rgb.iter_mut().zip(&m.a) {
            for k in 0..3 {
                d[k] += (c[k] - d[k]) * a;
            }
        }
    }
    fn pen(&mut self, pts: &[(f32, f32)], width: f32) {
        let w = wobble(&resample(pts, 0.8), self.seed, 0.45, 0.6);
        let px: Vec<_> = w.iter().map(|&p| self.px(p)).collect();
        let m = fill(&stroke_polyline(&px, width * self.scale), self.w, self.h, 0.0, 0.0);
        self.layer(&m, self.ink);
    }
    fn body(&mut self, pts: &[(f32, f32)], paper: F, striped: bool) {
        let w = wobble(&resample(&[pts, &pts[..1]].concat(), 0.8), self.seed, 0.45, 0.6);
        let px: Vec<_> = w.iter().map(|&p| self.px(p)).collect();
        let m = fill(&Path::polygon(&px), self.w, self.h, 0.0, 0.0);
        self.layer(&m, paper);
        if striped {
            let h = hatch(self.w, self.h, self.scale, self.ox, self.oy);
            let mut s = m.clone();
            for (a, b) in s.a.iter_mut().zip(&h.a) {
                *a *= b;
            }
            self.layer(&s, self.ink);
        }
        let mut closed = pts.to_vec();
        closed.push(pts[0]);
        self.pen(&closed, PEN as f32);
    }
}

/// `"M1 2L3 4L5 6Z"` → points.
fn parse(d: &str) -> Vec<(f32, f32)> {
    d.trim_start_matches('M')
        .trim_end_matches('Z')
        .split('L')
        .filter_map(|s| {
            let mut it = s.split_whitespace().filter_map(|v| v.parse::<f32>().ok());
            Some((it.next()?, it.next()?))
        })
        .collect()
}

fn f32p(p: [f64; 2]) -> (f32, f32) {
    (p[0] as f32, p[1] as f32)
}

fn draw(c: &mut Canvas, prims: &[Prim], paper: F, dark: f64, night: &cfa4_lineart::daynight::Palette) {
    let tint = |col: [u8; 3]| -> F {
        let hex = format!("#{:02x}{:02x}{:02x}", col[0], col[1], col[2]);
        let t = to_rgb(&night_tint(&hex, night, dark)).unwrap_or([col[0] as f64, col[1] as f64, col[2] as f64]);
        [t[0] as f32, t[1] as f32, t[2] as f32]
    };
    for p in prims {
        match p {
            Prim::Limb { joints, width, fill: col } => {
                let l = limb(*width, joints, [0.4, 0.9], PEN);
                let area = Path::polygon(&parse(&l.fill).iter().map(|&q| c.px(q)).collect::<Vec<_>>());
                let m = fill(&area, c.w, c.h, 0.0, 0.0);
                c.layer(&m, col.map_or(paper, tint));
                c.pen(&parse(&l.a), PEN as f32);
                c.pen(&parse(&l.b), PEN as f32);
            }
            Prim::Body { pts, fill: col, striped } => {
                let pts: Vec<_> = pts.iter().map(|&q| f32p(q)).collect();
                c.body(&pts, col.map_or(paper, tint), *striped);
            }
            Prim::Line { pts } => c.pen(&pts.iter().map(|&q| f32p(q)).collect::<Vec<_>>(), PEN as f32),
        }
    }
}

fn outfit(top: [u8; 3], bottom: [u8; 3], striped: bool, hat: bool) -> Outfit {
    Outfit { top, bottom, shoes: [40, 36, 34], hair: [60, 44, 34], striped, hat }
}

/// A sheet of 8 phases (one cycle) at one time of day, one build per call.
fn sheet(tau: f64, scale: f32, foot: f32, who: &dyn Fn(f64) -> Vec<Prim>) -> Rgba8 {
    let p = palette(tau);
    let (w, h, cells) = (1920usize, 540usize, 8usize);
    let to_f = |c: [f64; 3]| [c[0] as f32, c[1] as f32, c[2] as f32];
    let mut c = Canvas::new(w, h, to_f(p.paper), to_f(p.ink));
    c.scale = scale;
    for i in 0..cells {
        let cx = (i as f32 + 0.5) * (w / cells) as f32;
        c.ox = cx - 40.0 * c.scale;
        c.oy = h as f32 - foot * c.scale;
        c.seed = 7 + i as u32;
        c.pen(&[(10.0, 121.0), (40.0, 121.4), (70.0, 120.8)], PEN as f32);
        draw(&mut c, &who(i as f64 / cells as f64), to_f(p.paper), p.ink_t, &p);
    }
    let mut px = Vec::with_capacity(w * h * 4);
    for v in &c.rgb {
        px.extend([v[0].round() as u8, v[1].round() as u8, v[2].round() as u8, 255]);
    }
    Rgba8::new(w as u32, h as u32, px)
}

fn stack(a: &Rgba8, b: &Rgba8) -> Rgba8 {
    Rgba8::new(a.w, a.h + b.h, [a.px.clone(), b.px.clone()].concat())
}

#[test]
fn walker_demo_sheets() {
    let o = [
        outfit([253, 253, 252], [90, 100, 130], true, true),
        outfit([196, 80, 70], [60, 70, 90], false, false),
        outfit([70, 120, 100], [150, 130, 100], true, false),
    ];
    let builds = [Build::Slim, Build::Medium, Build::Broad];
    if let Ok(dir) = std::env::var("CFA4_LINEART_DEMO_DIR") {
        for (i, (b, o)) in builds.iter().zip(&o).enumerate() {
            let who = |ph: f64| walker(*b, o, ph, 1.0);
            let img = stack(&sheet(0.5, 5.0, 128.0, &who), &sheet(0.02, 5.0, 128.0, &who));
            write_png(&PathBuf::from(&dir).join(format!("walker-{i}.png")), &img).unwrap();
        }
    }
    let med = |ph: f64| walker(Build::Medium, &o[0], ph, 1.0);
    let day = sheet(0.5, 5.0, 128.0, &med);
    let mut px = Vec::new();
    for row in 90..450usize {
        let a = (row * 1920 + 640) * 4;
        px.extend_from_slice(&day.px[a..a + 640 * 4]);
    }
    let img = Rgba8::new(640, 360, px);
    let g = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("goldens/lineart_walker.png");
    let d = assert_golden(
        &g,
        &img,
        Tolerance::RENDER,
        "Line-art walker (adult, medium build, striped coat, hat) at phases 3 and 4 of 8",
        "crates/golden/tests/lineart_walker.rs (walker_demo_sheets)",
    );
    eprintln!("lineart_walker: {d}");
}

/// The planted foot does not slide: while a foot is on the ground its ankle moves back by exactly
/// the distance the figure travels (`speed` figure units per second).
#[test]
fn walker_planted_foot_does_not_slide() {
    let g = Gait::new(GaitKind::Walk);
    let dt = 1e-3;
    for foot in 0..2 {
        let mut checked = 0;
        for k in 0..900 {
            let ph = f64::from(k) * dt / g.params.period;
            let (a, b) = (g.pose(ph, 1.0).feet[foot], g.pose(ph + dt / g.params.period, 1.0).feet[foot]);
            if a.stance && b.stance && (a.pitch - 0.0).abs() < 1e-9 {
                let v = -(b.ankle[0] - a.ankle[0]) / dt;
                assert!((v - g.speed).abs() < g.speed * 0.005, "foot {foot} slides: {v} vs {}", g.speed);
                checked += 1;
            }
        }
        assert!(checked > 100, "foot {foot}: only {checked} flat-foot samples");
    }
}

#[test]
fn walker_cycle_closes_and_is_deterministic() {
    let o = Outfit::default();
    let a = walker(Build::Medium, &o, 0.3, 1.0);
    assert_eq!(a, walker(Build::Medium, &o, 0.3, 1.0));
    assert_eq!(a, walker(Build::Medium, &o, 1.3, 1.0), "one cycle later is the same pose");
    assert!(!a.is_empty());
}

#[test]
fn walker_hostile_input_does_not_panic() {
    let o = Outfit::default();
    for ph in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e300, 1e300] {
        for go in [f64::NAN, -5.0, 9.0] {
            let _ = walker(Build::Broad, &o, ph, go);
        }
    }
}

fn child_outfits() -> [ChildOutfit; 3] {
    [
        ChildOutfit::default(),
        ChildOutfit { top: [70, 120, 100], bottom: [150, 130, 100], striped: true, ..ChildOutfit::default() },
        ChildOutfit { top: [240, 200, 80], bottom: [90, 60, 110], ..ChildOutfit::default() },
    ]
}

#[test]
fn child_demo_sheets() {
    let outfits = child_outfits();
    if let Ok(dir) = std::env::var("CFA4_LINEART_DEMO_DIR") {
        for (i, o) in outfits.iter().enumerate() {
            let who = |ph: f64| runner_child(o, ph);
            let img = stack(&sheet(0.5, 7.0, 122.0, &who), &sheet(0.02, 7.0, 122.0, &who));
            write_png(&PathBuf::from(&dir).join(format!("child-{i}.png")), &img).unwrap();
        }
    }
    let who = |ph: f64| runner_child(&outfits[0], ph);
    let day = sheet(0.5, 7.0, 122.0, &who);
    let mut px = Vec::new();
    for row in 140..500usize {
        let a = (row * 1920 + 480) * 4;
        px.extend_from_slice(&day.px[a..a + 640 * 4]);
    }
    let img = Rgba8::new(640, 360, px);
    let g = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("goldens/lineart_child.png");
    let d =
        assert_golden(&g, &img, Tolerance::RENDER, "Line-art running child at phases 2 to 4 of 8", "crates/golden/tests/lineart_walker.rs (child_demo_sheets)");
    eprintln!("lineart_child: {d}");
}

/// The child's run has a flight phase (no foot planted) and a planted foot never slides.
#[test]
fn child_flies_and_planted_foot_does_not_slide() {
    let g = Gait::new(GaitKind::Run);
    let flight = (0..200)
        .filter(|k| {
            let p = g.pose(f64::from(*k) / 200.0, 1.0);
            p.feet.iter().all(|f| !f.stance)
        })
        .count();
    assert!(flight > 10, "flight samples: {flight}");
    let dt = 1e-3;
    let mut checked = 0;
    for foot in 0..2 {
        for k in 0..500 {
            let ph = f64::from(k) * dt / g.params.period;
            let (a, b) = (g.pose(ph, 1.0).feet[foot], g.pose(ph + dt / g.params.period, 1.0).feet[foot]);
            if a.stance && b.stance && a.pitch.abs() < 1e-9 {
                let v = -(b.ankle[0] - a.ankle[0]) / dt;
                assert!((v - g.speed).abs() < g.speed * 0.01, "foot {foot} slides: {v} vs {}", g.speed);
                checked += 1;
            }
        }
    }
    assert!(checked > 20, "only {checked} flat-foot samples");
}

#[test]
fn child_cycle_closes_deterministic_and_hostile_input_is_safe() {
    let o = ChildOutfit::default();
    let a = runner_child(&o, 0.3);
    assert_eq!(a, runner_child(&o, 0.3));
    assert_eq!(a, runner_child(&o, 1.3));
    assert!(!a.is_empty());
    for ph in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1e300, 1e300] {
        let _ = runner_child(&o, ph);
    }
}
