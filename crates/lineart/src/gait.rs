// Port of lib/gait.ts from jdhruv14/line-art-animation (f9be4688), MIT, Copyright (c) 2026
// JDhruv14. See crates/lineart/LICENSE-line-art-animation. CFA4 changes: GPL-3.0-or-later.

//! Walk, shuffle and run solvers for a figure drawn in figure space (feet on y = 120, facing +x,
//! hip above x = 40).
//!
//! A believable gait comes from four rules, all built in here:
//! 1. the planted foot slides back at exactly the travel speed, so it stays still on the ground;
//! 2. the swinging foot follows a minimum-jerk path (low for walking, heel kick for running);
//! 3. the heel peels off before the swing: the foot pivots on its toe;
//! 4. the hip height comes from what the planted legs can reach: no sine bobbing.

use crate::Vec2;
use crate::motion::{clamp, min_jerk, smooth};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GaitKind {
    Walk,
    Shuffle,
    Run,
}

/// Every parameter of a gait (figure units, seconds, degrees).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Params {
    /// Seconds for one full left+right cycle.
    pub period: f64,
    /// Fraction of the cycle each foot is planted.
    pub duty: f64,
    /// Distance a planted foot travels under the body.
    pub stride: f64,
    /// Peak foot lift during the swing.
    pub lift: f64,
    /// Degrees the foot pitches toe-down as the heel peels off.
    pub heel_off: f64,
    /// Runners: how far the heel kicks back before the foot comes through. 0 for walks.
    pub heel_kick: f64,
    pub thigh: f64,
    pub shin: f64,
    /// Ankle height when the foot is flat.
    pub ankle_y: f64,
    pub ground: f64,
    /// Ankle-to-toe distance; the foot pivots on the toe at heel-off.
    pub toe: f64,
}

impl Params {
    /// The three presets of the original.
    pub fn preset(kind: GaitKind) -> Self {
        match kind {
            // natural adult walk, ~2 steps/s
            GaitKind::Walk => Self {
                period: 1.0,
                duty: 0.62,
                stride: 24.0,
                lift: 3.4,
                heel_off: 15.0,
                heel_kick: 0.0,
                thigh: 23.0,
                shin: 23.0,
                ankle_y: 118.4,
                ground: 120.0,
                toe: 4.2,
            },
            // kimono, tight skirt, geta: shorter stride, very low lift
            GaitKind::Shuffle => Self {
                period: 0.9,
                duty: 0.64,
                stride: 18.0,
                lift: 2.4,
                heel_off: 12.0,
                heel_kick: 0.0,
                thigh: 23.0,
                shin: 23.0,
                ankle_y: 116.0,
                ground: 120.0,
                toe: 4.2,
            },
            // short ground contact, flight phase, heel kick
            GaitKind::Run => Self {
                period: 0.5,
                duty: 0.36,
                stride: 16.0,
                lift: 12.0,
                heel_off: 10.0,
                heel_kick: 3.5,
                thigh: 13.0,
                shin: 13.0,
                ankle_y: 118.0,
                ground: 120.0,
                toe: 3.0,
            },
        }
    }
}

/// One foot: the ankle, the knee, the toe-down pitch (degrees), and whether it is planted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Foot {
    pub ankle: Vec2,
    pub knee: Vec2,
    pub pitch: f64,
    pub stance: bool,
}

/// The figure's pose at one phase.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pose {
    pub hip: Vec2,
    pub feet: [Foot; 2],
    /// Index of the foot that is further forward.
    pub front: usize,
    /// Hip height relative to standing.
    pub bob: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct Gait {
    pub kind: GaitKind,
    pub params: Params,
    /// Figure units per second. Multiply by the figure's scale for scene speed.
    pub speed: f64,
}

struct RawFoot {
    ankle: Vec2,
    pitch: f64,
    stance: bool,
}

/// Two-bone knee solve, knee bending forward. `l1`, `l2` are the bone lengths.
fn knee(hip: Vec2, ankle: Vec2, l1: f64, l2: f64) -> Vec2 {
    let (dx, dy) = (ankle[0] - hip[0], ankle[1] - hip[1]);
    let d = dx.hypot(dy).min(l1 + l2 - 0.01);
    let th = dy.atan2(dx);
    let al = clamp((l1 * l1 + d * d - l2 * l2) / (2.0 * l1 * d), -1.0, 1.0).acos();
    let c1 = [hip[0] + l1 * (th - al).cos(), hip[1] + l1 * (th - al).sin()];
    let c2 = [hip[0] + l1 * (th + al).cos(), hip[1] + l1 * (th + al).sin()];
    if c1[0] > c2[0] { c1 } else { c2 }
}

impl Gait {
    pub fn new(kind: GaitKind) -> Self {
        Self::with_params(kind, Params::preset(kind))
    }

    /// A preset with some parameters changed. Degenerate values (zero period or duty) give a
    /// gait with non-finite poses, never a panic.
    pub fn with_params(kind: GaitKind, params: Params) -> Self {
        let speed = params.stride / (params.duty * params.period);
        Self { kind, params, speed }
    }

    fn foot(&self, u: f64) -> RawFoot {
        let p = &self.params;
        let u = ((u % 1.0) + 1.0) % 1.0;
        if u < p.duty {
            let x = 40.0 + p.stride / 2.0 - (p.stride * u) / p.duty;
            let peel = smooth(p.duty - 0.14, p.duty, u);
            let th = (p.heel_off * peel * std::f64::consts::PI) / 180.0;
            // pivot on the toe, on the ground
            let (px, py, ox, oy) = (x + p.toe, p.ground, -p.toe, p.ankle_y - p.ground);
            return RawFoot { ankle: [px + ox * th.cos() - oy * th.sin(), py + ox * th.sin() + oy * th.cos()], pitch: p.heel_off * peel, stance: true };
        }
        let s = (u - p.duty) / (1.0 - p.duty);
        let x = 40.0 - p.stride / 2.0 + p.stride * min_jerk(s) - p.heel_kick * (std::f64::consts::PI * (s * 1.6).min(1.0)).sin();
        let exp = if p.heel_kick != 0.0 { 0.7 } else { 1.0 };
        let y = p.ankle_y - p.lift * (std::f64::consts::PI * s.powf(exp)).sin().powf(1.2);
        RawFoot { ankle: [x, y], pitch: p.heel_off * (1.0 - smooth(0.0, 0.55, s)).powf(1.4), stance: false }
    }

    /// The pose at `phase` (cycles). `go` in 0..1 blends both feet to a standstill, for stopping
    /// to bow or wave.
    pub fn pose(&self, phase: f64, go: f64) -> Pose {
        let p = &self.params;
        let reach = (p.thigh + p.shin) * 0.983; // a planted leg is nearly, not perfectly, straight
        let rest_hip = p.ankle_y - reach;
        let mut raw = [self.foot(phase), self.foot(phase + 0.5)];
        if go < 1.0 {
            for (i, fo) in raw.iter_mut().enumerate() {
                let rest = 40.0 + if i == 1 { -2.0 } else { 2.0 };
                fo.ankle = [rest + (fo.ankle[0] - rest) * go, p.ankle_y + (fo.ankle[1] - p.ankle_y) * go];
                fo.pitch *= go;
                fo.stance = true;
            }
        }
        let mut hip_y = rest_hip;
        let half = ((phase % 0.5) + 0.5) % 0.5;
        if p.heel_kick != 0.0 && go >= 1.0 {
            // run: compress over the planted foot, highest mid-flight
            hip_y = if half < p.duty {
                rest_hip + 1.4 * (std::f64::consts::PI * half / p.duty).sin()
            } else {
                rest_hip - 2.6 * (std::f64::consts::PI * (half - p.duty) / (0.5 - p.duty)).sin()
            };
        } else {
            // walk: lowest at double support, highest as the legs pass
            for fo in raw.iter().filter(|f| f.stance) {
                let dx = fo.ankle[0] - 40.0;
                hip_y = hip_y.max(fo.ankle[1] - (reach * reach - dx * dx).max(1.0).sqrt());
            }
        }
        let hip = [40.0, hip_y];
        let feet = raw.map(|fo| Foot { ankle: fo.ankle, knee: knee(hip, fo.ankle, p.thigh, p.shin), pitch: fo.pitch, stance: fo.stance });
        let front = if feet[0].ankle[0] >= feet[1].ankle[0] { 0 } else { 1 };
        Pose { hip, feet, front, bob: hip_y - rest_hip }
    }
}
