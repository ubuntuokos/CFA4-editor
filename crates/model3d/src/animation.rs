//! Node animation and world matrices (plan CFA4-UNREAL-CAPABILITY-ADAPTATION-001 N-5): the translation,
//! rotation and scale channels of a glTF animation, sampled at a time, and the world matrix of every node.
//! Everything here is finite-checked and bounded; hostile input cannot panic.

use crate::{IDENTITY, Node};
use serde::{Deserialize, Serialize};

/// What a channel moves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrackPath {
    Translation,
    Rotation,
    Scale,
}

/// How values between two keys are made.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interpolation {
    Linear,
    Step,
}

/// One channel: `times` (seconds, strictly increasing) and one value per time. Translation and scale use
/// `x, y, z` (`w` is 0); rotation is a quaternion `x, y, z, w`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NodeTrack {
    pub node: usize,
    pub path: TrackPath,
    pub interpolation: Interpolation,
    pub times: Vec<f32>,
    pub values: Vec<[f32; 4]>,
}

/// The channels of one animation (`SceneGeometry::animations[i]` belongs to `Scene3d::animations[i]`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AnimationTracks {
    pub tracks: Vec<NodeTrack>,
}

impl NodeTrack {
    /// The value at `t` seconds (held before the first and after the last key). `None` for an empty track.
    pub fn sample(&self, t: f64) -> Option<[f64; 4]> {
        let n = self.times.len().min(self.values.len());
        if n == 0 || !t.is_finite() {
            return None;
        }
        let v = |i: usize| -> [f64; 4] {
            let a = self.values.get(i).copied().unwrap_or([0.0, 0.0, 0.0, 1.0]);
            [f64::from(a[0]), f64::from(a[1]), f64::from(a[2]), f64::from(a[3])]
        };
        let tm = |i: usize| f64::from(self.times.get(i).copied().unwrap_or(0.0));
        if t <= tm(0) {
            return Some(v(0));
        }
        if t >= tm(n - 1) {
            return Some(v(n - 1));
        }
        // the key interval holding t (times are increasing; a damaged order falls back to the first key)
        let hi = (1..n).find(|&i| tm(i) > t).unwrap_or(n - 1);
        let lo = hi - 1;
        if self.interpolation == Interpolation::Step {
            return Some(v(lo));
        }
        let span = tm(hi) - tm(lo);
        let f = if span > 0.0 { ((t - tm(lo)) / span).clamp(0.0, 1.0) } else { 0.0 };
        let (a, b) = (v(lo), v(hi));
        if self.path == TrackPath::Rotation {
            return Some(slerp(a, b, f));
        }
        Some([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f, a[2] + (b[2] - a[2]) * f, 0.0])
    }
}

fn normalize_q(q: [f64; 4]) -> [f64; 4] {
    let l = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if l > 1e-12 && l.is_finite() { [q[0] / l, q[1] / l, q[2] / l, q[3] / l] } else { [0.0, 0.0, 0.0, 1.0] }
}

fn slerp(a: [f64; 4], mut b: [f64; 4], f: f64) -> [f64; 4] {
    let mut d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3];
    if d < 0.0 {
        d = -d;
        b = [-b[0], -b[1], -b[2], -b[3]];
    }
    let (wa, wb) = if d > 0.9995 {
        (1.0 - f, f)
    } else {
        let th = d.clamp(-1.0, 1.0).acos();
        let s = th.sin();
        (((1.0 - f) * th).sin() / s, (f * th).sin() / s)
    };
    normalize_q([a[0] * wa + b[0] * wb, a[1] * wa + b[1] * wb, a[2] * wa + b[2] * wb, a[3] * wa + b[3] * wb])
}

/// `a * b` for column-major 4×4 matrices.
pub fn mat_mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut o = [0.0; 16];
    for c in 0..4 {
        for r in 0..4 {
            let mut s = 0.0;
            for k in 0..4 {
                s += a[k * 4 + r] * b[c * 4 + k];
            }
            o[c * 4 + r] = s;
        }
    }
    o
}

/// The point `p` moved by the affine part of `m`.
pub fn transform_point(m: &[f64; 16], p: [f64; 3]) -> [f64; 3] {
    [m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12], m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13], m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]]
}

/// Translation, rotation (unit quaternion `x y z w`) and scale of a matrix (shear is dropped).
pub fn decompose(m: &[f64; 16]) -> ([f64; 3], [f64; 4], [f64; 3]) {
    let col = |c: usize| [m[c * 4], m[c * 4 + 1], m[c * 4 + 2]];
    let len = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let (c0, c1, c2) = (col(0), col(1), col(2));
    let (mut sx, sy, sz) = (len(c0), len(c1), len(c2));
    let det = c0[0] * (c1[1] * c2[2] - c1[2] * c2[1]) - c1[0] * (c0[1] * c2[2] - c0[2] * c2[1]) + c2[0] * (c0[1] * c1[2] - c0[2] * c1[1]);
    if det < 0.0 {
        sx = -sx;
    }
    let div = |v: [f64; 3], s: f64| if s.abs() > 1e-12 { [v[0] / s, v[1] / s, v[2] / s] } else { [0.0; 3] };
    let (r0, r1, r2) = (div(c0, sx), div(c1, sy), div(c2, sz));
    // rotation matrix columns r0, r1, r2 -> quaternion
    let (m00, m10, m20, m01, m11, m21, m02, m12, m22) = (r0[0], r0[1], r0[2], r1[0], r1[1], r1[2], r2[0], r2[1], r2[2]);
    let tr = m00 + m11 + m22;
    let q = if tr > 0.0 {
        let s = (tr + 1.0).sqrt() * 2.0;
        [(m21 - m12) / s, (m02 - m20) / s, (m10 - m01) / s, 0.25 * s]
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        [0.25 * s, (m01 + m10) / s, (m02 + m20) / s, (m21 - m12) / s]
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        [(m01 + m10) / s, 0.25 * s, (m12 + m21) / s, (m02 - m20) / s]
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        [(m02 + m20) / s, (m12 + m21) / s, 0.25 * s, (m10 - m01) / s]
    };
    ([m[12], m[13], m[14]], normalize_q(q), [sx, sy, sz])
}

/// A column-major matrix from translation, rotation and scale.
pub fn compose(t: [f64; 3], q: [f64; 4], s: [f64; 3]) -> [f64; 16] {
    let q = normalize_q(q);
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        1.0 - 2.0 * (y * y + z * z),
        2.0 * (x * y + z * w),
        2.0 * (x * z - y * w),
        2.0 * (x * y - z * w),
        1.0 - 2.0 * (x * x + z * z),
        2.0 * (y * z + x * w),
        2.0 * (x * z + y * w),
        2.0 * (y * z - x * w),
        1.0 - 2.0 * (x * x + y * y),
    ];
    [r[0] * s[0], r[1] * s[0], r[2] * s[0], 0.0, r[3] * s[1], r[4] * s[1], r[5] * s[1], 0.0, r[6] * s[2], r[7] * s[2], r[8] * s[2], 0.0, t[0], t[1], t[2], 1.0]
}

/// The world matrix of every node, with animation `anim` (its channels) sampled at `seconds` when given.
/// A node's local matrix is replaced by the sampled translation, rotation and scale (components without a
/// channel keep their value from the node's own matrix). A non-finite result becomes the identity, so a damaged
/// asset cannot poison a picture. The hierarchy is walked with a depth bound (a cycle cannot loop).
pub fn world_matrices(nodes: &[Node], anim: Option<(&AnimationTracks, f64)>) -> Vec<[f64; 16]> {
    let mut local: Vec<[f64; 16]> = nodes.iter().map(|n| n.matrix).collect();
    if let Some((tracks, secs)) = anim {
        let mut touched: Vec<Option<([f64; 3], [f64; 4], [f64; 3])>> = vec![None; nodes.len()];
        for tr in &tracks.tracks {
            let Some(n) = nodes.get(tr.node) else { continue };
            let Some(v) = tr.sample(secs) else { continue };
            if !v.iter().all(|x| x.is_finite()) {
                continue;
            }
            let Some(slot) = touched.get_mut(tr.node) else { continue };
            let (t, q, s) = slot.get_or_insert_with(|| decompose(&n.matrix));
            match tr.path {
                TrackPath::Translation => *t = [v[0], v[1], v[2]],
                TrackPath::Rotation => *q = v,
                TrackPath::Scale => *s = [v[0], v[1], v[2]],
            }
        }
        for (i, tr) in touched.iter().enumerate() {
            if let (Some((t, q, s)), Some(l)) = (tr, local.get_mut(i)) {
                *l = compose(*t, *q, *s);
            }
        }
    }
    let mut world = Vec::with_capacity(nodes.len());
    for i in 0..nodes.len() {
        // chain from the node up to its root (bounded by the node count)
        let mut chain = Vec::new();
        let mut cur = Some(i);
        while let Some(c) = cur {
            if chain.len() > nodes.len() {
                break;
            }
            chain.push(c);
            cur = nodes.get(c).and_then(|n| n.parent);
        }
        let mut m = IDENTITY;
        for &c in chain.iter().rev() {
            if let Some(l) = local.get(c) {
                m = mat_mul(&m, l);
            }
        }
        world.push(if m.iter().all(|x| x.is_finite()) { m } else { IDENTITY });
    }
    world
}
