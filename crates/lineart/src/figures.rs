//! CFA4-LINEART-001, phase L3: the figures. Own design (plan D1: no example figure of the
//! original is ported); they are built only from the L1 maths (`gait`, `ink`) and drawn as
//! [`Prim`] lists, back to front, in figure units (feet on y = 120, facing +x, hip above x = 40).
//! The renderer fills a primitive with paper (or its own colour), strokes its outline with the pen
//! and, when `striped`, hatches it. No I/O, no `unsafe`, no panics; any input gives finite
//! numbers or an empty list.

use crate::Vec2;
use crate::gait::{Gait, GaitKind};
use crate::ink::{hang, joint};

/// An `[r, g, b]` colour, 0..255.
pub type Colour = [u8; 3];

/// One drawing primitive of a figure.
#[derive(Debug, Clone, PartialEq)]
pub enum Prim {
    /// A limb: `joints` is `[start, bend, end]`, `width` the band width; the renderer draws the
    /// open double pen line of the original (`ink::limb`).
    Limb { joints: Vec<Vec2>, width: f64, fill: Option<Colour> },
    /// A closed outline, filled (paper if `fill` is `None`), pen-stroked, optionally hatched.
    Body { pts: Vec<Vec2>, fill: Option<Colour>, striped: bool },
    /// An open pen line.
    Line { pts: Vec<Vec2> },
}

/// The body proportions of the adult walker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Build {
    Slim,
    Medium,
    Broad,
}

impl Build {
    /// `(shoulder half width, waist half width, limb band width, torso length)`.
    fn dims(self) -> (f64, f64, f64, f64) {
        match self {
            Build::Slim => (5.6, 4.4, 4.4, 29.0),
            Build::Medium => (6.6, 5.6, 5.2, 28.0),
            Build::Broad => (8.0, 7.4, 6.2, 27.0),
        }
    }
}

/// What the adult walker wears and looks like.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Outfit {
    pub top: Colour,
    pub bottom: Colour,
    pub shoes: Colour,
    pub hair: Colour,
    /// Coat or shirt drawn with the stripe hatch.
    pub striped: bool,
    pub hat: bool,
}

impl Default for Outfit {
    fn default() -> Self {
        Self { top: [253, 253, 252], bottom: [253, 253, 252], shoes: [28, 28, 28], hair: [28, 28, 28], striped: true, hat: true }
    }
}

fn finite(p: Vec2) -> bool {
    p[0].is_finite() && p[1].is_finite()
}

fn ellipse(c: Vec2, rx: f64, ry: f64) -> Vec<Vec2> {
    (0..24)
        .map(|i| {
            let a = f64::from(i) / 24.0 * std::f64::consts::TAU;
            [c[0] + rx * a.cos(), c[1] + ry * a.sin()]
        })
        .collect()
}

fn shoe(ankle: Vec2, pitch: f64, fill: Colour) -> Prim {
    let r = pitch.to_radians();
    let (c, s) = (r.cos(), r.sin());
    let at = |x: f64, y: f64| [ankle[0] + x * c - y * s, ankle[1] + x * s + y * c];
    Prim::Body { pts: vec![at(-2.2, -1.0), at(4.0, -0.6), at(7.0, 0.6), at(6.2, 1.9), at(-2.0, 1.9)], fill: Some(fill), striped: false }
}

/// The walking adult at `phase` (cycles); `go` in 0..1 blends to a standstill. Back to front.
pub fn walker(build: Build, outfit: &Outfit, phase: f64, go: f64) -> Vec<Prim> {
    let gait = Gait::new(GaitKind::Walk);
    let pose = gait.pose(phase, go.clamp(0.0, 1.0));
    let (sh, wa, lw, torso) = build.dims();
    let hip = pose.hip;
    if !finite(hip) || pose.feet.iter().any(|f| !finite(f.ankle) || !finite(f.knee)) {
        return Vec::new();
    }
    let shoulder = [hip[0], hip[1] - torso];
    let half = (gait.params.stride / 2.0).max(1e-6);
    let mut out = Vec::new();
    // side 0 is the far side, side 1 the near side; each arm swings against the leg on its side
    let side = |i: usize, out: &mut Vec<Prim>| {
        let f = &pose.feet[i];
        let other = &pose.feet[1 - i];
        out.push(Prim::Limb { joints: vec![hip, f.knee, f.ankle], width: lw, fill: Some(outfit.bottom) });
        out.push(shoe(f.ankle, f.pitch, outfit.shoes));
        let swing = (28.0 * ((other.ankle[0] - 40.0) / half)).clamp(-34.0, 34.0) * go.clamp(0.0, 1.0);
        let sh_pt = [shoulder[0], shoulder[1] + 2.0];
        let hand = hang(sh_pt, 27.0, swing);
        let elbow = joint(sh_pt, hand, 14.0, 13.0, 1);
        out.push(Prim::Limb { joints: vec![sh_pt, elbow, hand], width: lw * 0.85, fill: Some(outfit.top) });
    };
    side(0, &mut out);
    out.push(Prim::Body {
        pts: vec![
            [shoulder[0] - sh * 0.6, shoulder[1]],
            [shoulder[0] + sh * 0.6, shoulder[1]],
            [shoulder[0] + sh, shoulder[1] + 18.0],
            [hip[0] + wa, hip[1] + 1.0],
            [hip[0] - wa, hip[1] + 1.0],
            [shoulder[0] - sh, shoulder[1] + 18.0],
        ],
        fill: Some(outfit.top),
        striped: outfit.striped,
    });
    side(1, &mut out);
    let head = [shoulder[0] + 0.8, shoulder[1] - 9.0];
    out.push(Prim::Body { pts: ellipse(head, 5.2, 6.0), fill: None, striped: false });
    out.push(Prim::Body {
        pts: vec![
            [head[0] - 5.4, head[1] - 2.0],
            [head[0] - 4.0, head[1] - 7.0],
            [head[0] + 1.0, head[1] - 7.6],
            [head[0] + 4.6, head[1] - 5.0],
            [head[0] - 1.0, head[1] - 4.4],
        ],
        fill: Some(outfit.hair),
        striped: false,
    });
    if outfit.hat {
        out.push(Prim::Line { pts: vec![[head[0] - 7.5, head[1] - 5.0], [head[0] + 7.5, head[1] - 5.0]] });
        out.push(Prim::Body {
            pts: vec![[head[0] - 4.5, head[1] - 5.0], [head[0] - 3.5, head[1] - 11.0], [head[0] + 3.5, head[1] - 11.0], [head[0] + 4.5, head[1] - 5.0]],
            fill: Some(outfit.top),
            striped: false,
        });
    }
    out
}

/// What the running child wears.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ChildOutfit {
    pub top: Colour,
    pub bottom: Colour,
    pub shoes: Colour,
    pub hair: Colour,
    pub striped: bool,
}

impl Default for ChildOutfit {
    fn default() -> Self {
        Self { top: [196, 80, 70], bottom: [60, 70, 90], shoes: [40, 36, 34], hair: [60, 44, 34], striped: false }
    }
}

/// The running child at `phase` (cycles), from the run gait of the original (short ground contact,
/// flight phase, heel kick) on a smaller body: shorter legs and torso, a bigger head, arms bent at
/// the elbow and pumping against the legs. Back to front.
pub fn runner_child(outfit: &ChildOutfit, phase: f64) -> Vec<Prim> {
    let gait = Gait::new(GaitKind::Run);
    let pose = gait.pose(phase, 1.0);
    let hip = pose.hip;
    if !finite(hip) || pose.feet.iter().any(|f| !finite(f.ankle) || !finite(f.knee)) {
        return Vec::new();
    }
    let (torso, lw) = (17.0, 3.8);
    let shoulder = [hip[0] + 1.5, hip[1] - torso]; // a little forward lean
    let half = (gait.params.stride / 2.0).max(1e-6);
    let mut out = Vec::new();
    let side = |i: usize, out: &mut Vec<Prim>| {
        let f = &pose.feet[i];
        let other = &pose.feet[1 - i];
        out.push(Prim::Limb { joints: vec![hip, f.knee, f.ankle], width: lw, fill: Some(outfit.bottom) });
        out.push(shoe(f.ankle, f.pitch, outfit.shoes));
        let swing = (45.0 * ((other.ankle[0] - 40.0) / half)).clamp(-55.0, 55.0);
        let sh_pt = [shoulder[0], shoulder[1] + 1.5];
        let hand = hang(sh_pt, 11.0, swing);
        let elbow = joint(sh_pt, hand, 7.5, 7.0, 1);
        out.push(Prim::Limb { joints: vec![sh_pt, elbow, hand], width: lw * 0.85, fill: Some(outfit.top) });
    };
    side(0, &mut out);
    out.push(Prim::Body {
        pts: vec![
            [shoulder[0] - 2.6, shoulder[1]],
            [shoulder[0] + 2.6, shoulder[1]],
            [shoulder[0] + 4.4, shoulder[1] + 10.0],
            [hip[0] + 4.0, hip[1] + 1.0],
            [hip[0] - 4.0, hip[1] + 1.0],
            [shoulder[0] - 4.2, shoulder[1] + 10.0],
        ],
        fill: Some(outfit.top),
        striped: outfit.striped,
    });
    side(1, &mut out);
    let head = [shoulder[0] + 1.6, shoulder[1] - 6.8];
    out.push(Prim::Body { pts: ellipse(head, 5.4, 5.8), fill: None, striped: false });
    out.push(Prim::Body {
        pts: vec![
            [head[0] - 5.6, head[1] - 1.0],
            [head[0] - 4.2, head[1] - 6.0],
            [head[0] + 1.0, head[1] - 6.4],
            [head[0] + 4.8, head[1] - 4.0],
            [head[0] - 1.0, head[1] - 3.6],
        ],
        fill: Some(outfit.hair),
        striped: false,
    });
    out
}
