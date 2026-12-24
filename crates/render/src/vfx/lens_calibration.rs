// SPDX-License-Identifier: GPL-3.0-or-later
//! Lens calibration import for the Brown–Conrady mode of `lens_distortion`
//! (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, package N-1).
//!
//! Reads the JSON that OpenCV-style calibration tools write: a `camera_matrix` (3×3, as nested
//! rows, nine numbers in a row, or the `{"rows":3,"cols":3,"data":[…]}` object of OpenCV's
//! `FileStorage`) and `dist_coeffs` (`k1, k2, p1, p2, k3, …` in OpenCV's order, as a flat list, a
//! 1×N / N×1 matrix or a `{"data":[…]}` object). The image size the calibration was made at is
//! optional (`image_width` / `image_height`, `image_size` as `[w, h]` or `{"width","height"}`).
//!
//! The input is hostile: the text is size-capped by the caller ([`MAX_BYTES`]), every number must
//! be finite and inside the range the effect's parameters accept, nothing is clamped silently, and
//! nothing here can panic (R2.1, R2.4). Only the first five distortion terms are used: the
//! rational (`k4..k6`), thin-prism and tilt terms of the larger OpenCV models are not part of the
//! effect's model, so [`Calibration::ignored_terms`] reports them instead of dropping them quietly.

use serde_json::Value;

/// Largest calibration file the importer reads (a real one is a few hundred bytes).
pub const MAX_BYTES: u64 = 256 * 1024;
/// Hard range of the effect's radial parameters (`k1`..`k3`).
pub const K_LIMIT: f64 = 10.0;
/// Hard range of the effect's tangential parameters (`p1`, `p2`).
pub const P_LIMIT: f64 = 1.0;
/// Hard range of the effect's focal length (pixels).
pub const FOCAL_MAX: f64 = 100_000.0;
/// Largest pixel coordinate accepted for the principal point (far beyond any real sensor).
const POINT_LIMIT: f64 = 1.0e6;
/// Largest image side accepted.
const SIZE_LIMIT: f64 = 65_536.0;
/// Longest distortion vector OpenCV defines (14 terms).
const MAX_COEFFS: usize = 14;

/// The values of a calibration file, in the calibration image's pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Calibration {
    pub k1: f64,
    pub k2: f64,
    pub k3: f64,
    pub p1: f64,
    pub p2: f64,
    /// Focal length along x (the effect has one focal length).
    pub fx: f64,
    /// Focal length along y.
    pub fy: f64,
    pub cx: f64,
    pub cy: f64,
    /// Size of the image the calibration was made at, when the file says.
    pub image_size: Option<(u32, u32)>,
    /// A non-zero distortion term beyond `k3` was present and is not applied.
    pub ignored_terms: bool,
}

impl Calibration {
    /// `fx` and `fy` differ by more than one percent (the single focal length is then approximate).
    pub fn anisotropic(&self) -> bool {
        (self.fx - self.fy).abs() > 0.01 * self.fx.max(self.fy)
    }

    /// The calibration scaled to a frame `width` pixels wide: the focal lengths and the principal
    /// point follow the width ratio. A file without an image size is taken as it is (already at
    /// the frame's size).
    pub fn scaled_to(&self, width: u32) -> Calibration {
        let s = match self.image_size {
            Some((w, _)) if w > 0 && width > 0 => f64::from(width) / f64::from(w),
            _ => 1.0,
        };
        Calibration { fx: self.fx * s, fy: self.fy * s, cx: self.cx * s, cy: self.cy * s, ..*self }
    }

    /// The image aspect of the file differs from the target frame's by more than one percent.
    pub fn aspect_differs(&self, width: u32, height: u32) -> bool {
        match self.image_size {
            Some((w, h)) if w > 0 && h > 0 && width > 0 && height > 0 => {
                let (a, b) = (f64::from(w) / f64::from(h), f64::from(width) / f64::from(height));
                (a - b).abs() > 0.01 * a.max(b)
            }
            _ => false,
        }
    }
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().filter(|x| x.is_finite())
}

/// A flat list of numbers out of a list, a matrix (rows or columns) or an OpenCV `data` object.
fn flatten(v: &Value) -> Option<Vec<f64>> {
    match v {
        Value::Array(items) => {
            let mut out = Vec::new();
            for it in items {
                match it {
                    Value::Array(row) => {
                        for x in row {
                            out.push(num(x)?);
                        }
                    }
                    other => out.push(num(other)?),
                }
                if out.len() > 64 {
                    return None;
                }
            }
            Some(out)
        }
        Value::Object(o) => flatten(o.get("data")?),
        _ => None,
    }
}

fn field<'a>(root: &'a Value, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|n| root.get(*n))
}

fn size(root: &Value) -> Result<Option<(u32, u32)>, String> {
    let side = |v: &Value, what: &str| -> Result<u32, String> {
        let x = num(v)
            .filter(|x| x.fract() == 0.0 && (1.0..=SIZE_LIMIT).contains(x))
            .ok_or_else(|| format!("{what} must be a whole number of pixels between 1 and {SIZE_LIMIT}"))?;
        Ok(x as u32)
    };
    if let Some(v) = field(root, &["image_size", "imageSize", "size"]) {
        return match v {
            Value::Array(a) if a.len() == 2 => Ok(Some((side(&a[0], "image_size width")?, side(&a[1], "image_size height")?))),
            Value::Object(o) => match (o.get("width"), o.get("height")) {
                (Some(w), Some(h)) => Ok(Some((side(w, "image_size width")?, side(h, "image_size height")?))),
                _ => Err("image_size needs `width` and `height`".into()),
            },
            _ => Err("image_size must be [width, height]".into()),
        };
    }
    match (field(root, &["image_width", "imageWidth", "width"]), field(root, &["image_height", "imageHeight", "height"])) {
        (Some(w), Some(h)) => Ok(Some((side(w, "image_width")?, side(h, "image_height")?))),
        (None, None) => Ok(None),
        _ => Err("the image size needs both a width and a height".into()),
    }
}

/// Parse a calibration file's text.
pub fn parse(text: &str) -> Result<Calibration, String> {
    if text.len() as u64 > MAX_BYTES {
        return Err(format!("the calibration file is larger than {} KiB", MAX_BYTES / 1024));
    }
    let root: Value = serde_json::from_str(text).map_err(|e| format!("the calibration file is not valid JSON: {e}"))?;
    if !root.is_object() {
        return Err("the calibration file must be a JSON object".into());
    }
    let m = field(&root, &["camera_matrix", "cameraMatrix", "intrinsics", "K"]).ok_or("no `camera_matrix` in the calibration file")?;
    let m = flatten(m).filter(|m| m.len() == 9).ok_or("`camera_matrix` must be a 3×3 matrix of numbers")?;
    let (fx, fy, cx, cy) = (m[0], m[4], m[2], m[5]);
    if !(fx > 0.0 && fx <= FOCAL_MAX && fy > 0.0 && fy <= FOCAL_MAX) {
        return Err(format!("the focal lengths must be between 0 and {FOCAL_MAX} pixels, got {fx} and {fy}"));
    }
    if cx.abs() > POINT_LIMIT || cy.abs() > POINT_LIMIT {
        return Err("the principal point is outside any real sensor".into());
    }
    let d = field(&root, &["dist_coeffs", "distCoeffs", "distortion_coefficients", "distortion", "dist"]).ok_or("no `dist_coeffs` in the calibration file")?;
    let d = flatten(d)
        .filter(|d| (4..=MAX_COEFFS).contains(&d.len()))
        .ok_or_else(|| format!("`dist_coeffs` must hold 4 to {MAX_COEFFS} numbers (k1, k2, p1, p2, k3, …)"))?;
    let (k1, k2, p1, p2) = (d[0], d[1], d[2], d[3]);
    let k3 = d.get(4).copied().unwrap_or(0.0);
    for (name, v, lim) in [("k1", k1, K_LIMIT), ("k2", k2, K_LIMIT), ("k3", k3, K_LIMIT), ("p1", p1, P_LIMIT), ("p2", p2, P_LIMIT)] {
        if v.abs() > lim {
            return Err(format!("`{name}` must be between -{lim} and {lim}, got {v}"));
        }
    }
    let ignored_terms = d.iter().skip(5).any(|v| *v != 0.0);
    Ok(Calibration { k1, k2, k3, p1, p2, fx, fy, cx, cy, image_size: size(&root)?, ignored_terms })
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{"image_width":1920,"image_height":1080,
        "camera_matrix":[[1500.0,0,950.5],[0,1500.0,540.25],[0,0,1]],
        "dist_coeffs":[-0.25,0.08,0.001,-0.002,-0.01]}"#;

    #[test]
    fn reads_opencv_order() {
        let c = parse(GOOD).expect("parses");
        assert_eq!((c.k1, c.k2, c.p1, c.p2, c.k3), (-0.25, 0.08, 0.001, -0.002, -0.01));
        assert_eq!((c.fx, c.fy, c.cx, c.cy), (1500.0, 1500.0, 950.5, 540.25));
        assert_eq!(c.image_size, Some((1920, 1080)));
        assert!(!c.ignored_terms && !c.anisotropic());
    }

    #[test]
    fn accepts_the_other_spellings() {
        let flat = r#"{"cameraMatrix":[800,0,320,0,800,240,0,0,1],"distCoeffs":[[0.1,0.2,0,0]],"image_size":[640,480]}"#;
        let c = parse(flat).expect("flat matrix, 1x4 coefficients");
        assert_eq!((c.k1, c.k2, c.k3, c.cx, c.cy), (0.1, 0.2, 0.0, 320.0, 240.0));
        assert_eq!(c.image_size, Some((640, 480)));
        let fs = r#"{"camera_matrix":{"rows":3,"cols":3,"dt":"d","data":[800,0,320,0,810,240,0,0,1]},
            "distortion_coefficients":{"rows":5,"cols":1,"data":[0,0,0,0,0.5]}}"#;
        let c = parse(fs).expect("FileStorage layout");
        assert_eq!((c.fx, c.fy, c.k3), (800.0, 810.0, 0.5));
        assert_eq!(c.image_size, None);
        assert!(c.anisotropic(), "800 vs 810 is more than 1%");
        let col = r#"{"camera_matrix":[[1,0,0],[0,1,0],[0,0,1]],"dist_coeffs":[[0.1],[0.2],[0.3],[0.4]]}"#;
        assert!(parse(col).is_ok_and(|c| c.p2 == 0.4));
    }

    #[test]
    fn larger_models_report_what_they_drop() {
        let rational = r#"{"camera_matrix":[[900,0,0],[0,900,0],[0,0,1]],"dist_coeffs":[0.1,0,0,0,0,0.2,0,0]}"#;
        assert!(parse(rational).is_ok_and(|c| c.ignored_terms));
        let zeros = r#"{"camera_matrix":[[900,0,0],[0,900,0],[0,0,1]],"dist_coeffs":[0.1,0,0,0,0,0,0,0]}"#;
        assert!(parse(zeros).is_ok_and(|c| !c.ignored_terms));
    }

    #[test]
    fn scales_to_the_frame() {
        let c = parse(GOOD).expect("parses").scaled_to(960);
        assert_eq!((c.fx, c.cx, c.cy), (750.0, 475.25, 270.125));
        let no_size = parse(r#"{"camera_matrix":[[10,0,5],[0,10,5],[0,0,1]],"dist_coeffs":[0,0,0,0]}"#).expect("parses");
        assert_eq!(no_size.scaled_to(3840), no_size);
        assert!(parse(GOOD).is_ok_and(|c| c.aspect_differs(1000, 1000) && !c.aspect_differs(1280, 720)));
    }

    #[test]
    fn hostile_files_are_refused_with_a_reason() {
        let cases = [
            "",
            "[]",
            "not json",
            r#"{"dist_coeffs":[0,0,0,0]}"#,
            r#"{"camera_matrix":[[1,0,0],[0,1,0]],"dist_coeffs":[0,0,0,0]}"#,
            r#"{"camera_matrix":[[0,0,0],[0,0,0],[0,0,1]],"dist_coeffs":[0,0,0,0]}"#,
            r#"{"camera_matrix":[[1e9,0,0],[0,1e9,0],[0,0,1]],"dist_coeffs":[0,0,0,0]}"#,
            r#"{"camera_matrix":[[-5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,0]}"#,
            r#"{"camera_matrix":[[5,0,1e300],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,0]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[11,0,0,0]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,2,0]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,"x"]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,null]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,0],"image_width":1920}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,0],"image_size":[0,10]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,0],"image_size":[1.5,10]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,0],"image_size":[1e12,10]}"#,
            r#"{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[0,0,0,0,0,0,0,0,0,0,0,0,0,0,0]}"#,
        ];
        for c in cases {
            assert!(parse(c).is_err(), "should be refused: {c}");
        }
    }

    #[test]
    fn nan_and_infinity_are_refused() {
        // JSON has no NaN, but a parser extension or a huge exponent must not slip through.
        for bad in ["NaN", "Infinity", "-Infinity", "1e999"] {
            let t = format!(r#"{{"camera_matrix":[[5,0,0],[0,5,0],[0,0,1]],"dist_coeffs":[{bad},0,0,0]}}"#);
            assert!(parse(&t).is_err(), "{bad}");
        }
    }

    #[test]
    fn size_cap_and_deep_nesting_do_not_panic() {
        assert!(parse(&" ".repeat(MAX_BYTES as usize + 1)).is_err());
        let deep = format!("{}1{}", "[".repeat(5000), "]".repeat(5000));
        assert!(parse(&deep).is_err());
        let long = format!(r#"{{"camera_matrix":[{}],"dist_coeffs":[0,0,0,0]}}"#, "1,".repeat(5000) + "1");
        assert!(parse(&long).is_err());
    }
}
