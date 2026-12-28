//! Units and coordinate helpers for the Camera Core.
//!
//! Coordinates: right-handed, Y up, metres for position/length, millimetres for
//! focal length/sensor, radians internally (degrees at the UI boundary).

use serde::{Deserialize, Serialize};

pub const PI: f64 = std::f64::consts::PI;

pub fn deg_to_rad(deg: f64) -> f64 {
    deg * PI / 180.0
}

pub fn rad_to_deg(rad: f64) -> f64 {
    rad * 180.0 / PI
}

/// A rational number (numerator/denominator), denominator strictly positive.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rational {
    pub num: i64,
    pub den: i64,
}

impl Rational {
    pub fn new(num: i64, den: i64) -> Option<Self> {
        if den == 0 {
            return None;
        }
        // normalise sign so den > 0
        let (n, d) = if den < 0 { (num.checked_neg()?, den.checked_neg()?) } else { (num, den) };
        if d <= 0 {
            return None;
        }
        Some(Self { num: n, den: d })
    }

    pub fn normalized(self) -> Self {
        let g = gcd(self.num.unsigned_abs() as i64, self.den);
        if g == 0 {
            return self;
        }
        Self { num: self.num / g, den: self.den / g }
    }

    pub fn is_valid(&self) -> bool {
        self.den > 0
    }
}

fn gcd(a: i64, b: i64) -> i64 {
    if b == 0 { a.abs() } else { gcd(b, a % b) }
}

/// Kvaternion as (w, x, y, z).
pub type Quat = [f64; 4];
pub type Vec3 = [f64; 3];

pub fn quat_norm(q: Quat) -> f64 {
    (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt()
}

pub fn quat_normalize(q: Quat) -> Option<Quat> {
    let n = quat_norm(q);
    if !n.is_finite() || n == 0.0 {
        return None;
    }
    Some([q[0] / n, q[1] / n, q[2] / n, q[3] / n])
}

/// Stored rotations must already be unit quaternions (F1 §7). Non-finite or non-unit values fail.
pub fn quat_is_unit(q: Quat) -> bool {
    if !all_finite(&q) {
        return false;
    }
    let n = quat_norm(q);
    n.is_finite() && (n - 1.0).abs() <= 1e-6
}

pub fn is_finite_f64(v: f64) -> bool {
    v.is_finite()
}

pub fn all_finite(slice: &[f64]) -> bool {
    slice.iter().all(|v| v.is_finite())
}
