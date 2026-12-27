//! Brown–Conrady lens model (radial `k1..k3` and tangential `p1`, `p2`) for the `lens_distortion`
//! effect's "Brown-Conrady" mode (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, package D-4).
//!
//! The coefficients use the usual calibration convention (the same one OpenCV, Nuke's
//! LensDistortion and Unreal's lens-file fit write): with normalised coordinates
//! `x = (u - cx) / f`, `y = (v - cy) / f` and `r² = x² + y²`
//!
//! ```text
//! radial = 1 + k1·r² + k2·r⁴ + k3·r⁶
//! xd = x·radial + 2·p1·x·y + p2·(r² + 2·x²)
//! yd = y·radial + p1·(r² + 2·y²) + 2·p2·x·y
//! ```
//!
//! maps an *undistorted* point to where the lens put it (*distorted*). Removing distortion from a
//! plate therefore samples the source at the forward model; adding it to a clean render has to
//! invert the model, which is done with a bounded fixed-point iteration (never a loop on input
//! numbers, R2.4). Everything here is pure `f64` maths on sanitised numbers and cannot panic.

/// Largest fixed-point iteration count of the inverse (OpenCV uses 5; 24 also converges at the
/// edges of strong barrel distortion).
const INVERSE_ITERATIONS: usize = 24;
/// Normalised coordinates beyond this are outside any sane lens; they map to "no source".
const LIMIT: f64 = 1.0e3;

/// Lens coefficients in the calibration convention above.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrownConrady {
    pub k1: f64,
    pub k2: f64,
    pub k3: f64,
    pub p1: f64,
    pub p2: f64,
}

/// Replace a non-finite coefficient by zero and keep the others in a range where the polynomial
/// stays finite for `|r| ≤ LIMIT`-ish inputs.
fn sane(v: f64, limit: f64) -> f64 {
    if v.is_finite() { v.clamp(-limit, limit) } else { 0.0 }
}

impl BrownConrady {
    /// Build from raw parameter values (hostile input is made finite and bounded).
    pub fn new(k1: f64, k2: f64, k3: f64, p1: f64, p2: f64) -> Self {
        Self { k1: sane(k1, 10.0), k2: sane(k2, 10.0), k3: sane(k3, 10.0), p1: sane(p1, 1.0), p2: sane(p2, 1.0) }
    }

    /// True when every coefficient is zero (the model is the identity).
    pub fn is_identity(&self) -> bool {
        self.k1 == 0.0 && self.k2 == 0.0 && self.k3 == 0.0 && self.p1 == 0.0 && self.p2 == 0.0
    }

    /// Undistorted → distorted (normalised coordinates).
    pub fn distort(&self, x: f64, y: f64) -> (f64, f64) {
        let r2 = x * x + y * y;
        let radial = 1.0 + r2 * (self.k1 + r2 * (self.k2 + r2 * self.k3));
        (x * radial + 2.0 * self.p1 * x * y + self.p2 * (r2 + 2.0 * x * x), y * radial + self.p1 * (r2 + 2.0 * y * y) + 2.0 * self.p2 * x * y)
    }

    /// Distorted → undistorted (normalised coordinates), or `None` when the iteration does not
    /// converge to a finite point (outside the model's valid area).
    pub fn undistort(&self, xd: f64, yd: f64) -> Option<(f64, f64)> {
        if !(xd.is_finite() && yd.is_finite()) || xd.abs() > LIMIT || yd.abs() > LIMIT {
            return None;
        }
        let (mut x, mut y) = (xd, yd);
        for _ in 0..INVERSE_ITERATIONS {
            let r2 = x * x + y * y;
            let radial = 1.0 + r2 * (self.k1 + r2 * (self.k2 + r2 * self.k3));
            if !radial.is_finite() || radial.abs() < 1.0e-9 {
                return None;
            }
            let dx = 2.0 * self.p1 * x * y + self.p2 * (r2 + 2.0 * x * x);
            let dy = self.p1 * (r2 + 2.0 * y * y) + 2.0 * self.p2 * x * y;
            let (nx, ny) = ((xd - dx) / radial, (yd - dy) / radial);
            if !(nx.is_finite() && ny.is_finite()) || nx.abs() > LIMIT || ny.abs() > LIMIT {
                return None;
            }
            x = nx;
            y = ny;
        }
        // Accept only a point that really maps back (rejects the fold-over region of strong
        // pincushion models, where the fixed point oscillates).
        let (bx, by) = self.distort(x, y);
        ((bx - xd).abs() < 1.0e-4 && (by - yd).abs() < 1.0e-4).then_some((x, y))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_model_is_identity() {
        let m = BrownConrady::new(0.0, 0.0, 0.0, 0.0, 0.0);
        assert!(m.is_identity());
        assert_eq!(m.distort(0.3, -0.2), (0.3, -0.2));
        assert_eq!(m.undistort(0.3, -0.2), Some((0.3, -0.2)));
    }

    #[test]
    fn known_radial_value() {
        // k1 = 0.1 at (0.5, 0): r² = 0.25 → radial 1.025.
        let m = BrownConrady::new(0.1, 0.0, 0.0, 0.0, 0.0);
        let (x, y) = m.distort(0.5, 0.0);
        assert!((x - 0.5125).abs() < 1e-12 && y == 0.0);
    }

    #[test]
    fn known_tangential_value() {
        // p1 = 0.01 at (0.2, 0.3): xd = x + 2·p1·x·y, yd = y + p1·(r² + 2y²).
        let m = BrownConrady::new(0.0, 0.0, 0.0, 0.01, 0.0);
        let (x, y) = m.distort(0.2, 0.3);
        assert!((x - (0.2 + 2.0 * 0.01 * 0.2 * 0.3)).abs() < 1e-12);
        assert!((y - (0.3 + 0.01 * (0.13 + 2.0 * 0.09))).abs() < 1e-12);
    }

    #[test]
    fn inverse_round_trips() {
        let m = BrownConrady::new(-0.25, 0.08, -0.01, 0.002, -0.001);
        for &(x, y) in &[(0.0, 0.0), (0.4, 0.1), (-0.7, 0.5), (0.9, -0.6)] {
            let (xd, yd) = m.distort(x, y);
            let (ux, uy) = m.undistort(xd, yd).expect("converges");
            assert!((ux - x).abs() < 1e-6 && (uy - y).abs() < 1e-6, "({x},{y}) -> ({ux},{uy})");
        }
    }

    #[test]
    fn hostile_input_is_finite_and_bounded() {
        let m = BrownConrady::new(f64::NAN, f64::INFINITY, -f64::INFINITY, 1e300, f64::NAN);
        assert!(m.k1 == 0.0 && m.k2 == 0.0 && m.k3 == 0.0 && m.p1 == 1.0 && m.p2 == 0.0);
        let big = BrownConrady::new(1e9, -1e9, 2.0, -5.0, 0.5);
        assert!(big.k1 == 10.0 && big.k2 == -10.0 && big.p1 == -1.0);
        for &(x, y) in &[(f64::NAN, 0.0), (f64::INFINITY, 1.0), (1e300, 1e300), (0.0, f64::NEG_INFINITY)] {
            assert_eq!(m.undistort(x, y), None);
        }
        // extreme but finite coefficients never loop or panic
        let _ = m.undistort(0.9, 0.9);
    }
}
