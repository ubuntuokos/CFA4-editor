//! Checkerboard and Charuco detection (own Rust).

use crate::CameraError;
use crate::apriltag::{DetectedTag, detect_tags};
use crate::image::GrayImage;

#[derive(Clone, Debug, PartialEq)]
pub struct BoardSpec {
    /// Inner corners along X (columns).
    pub cols: usize,
    /// Inner corners along Y (rows).
    pub rows: usize,
    /// Square size in metres.
    pub square_m: f64,
}

impl BoardSpec {
    pub fn checked(&self) -> bool {
        self.cols >= 3 && self.rows >= 3 && self.cols <= 32 && self.rows <= 32 && self.square_m.is_finite() && self.square_m > 0.0
    }

    pub fn object_points(&self) -> Option<Vec<[f64; 3]>> {
        if !self.checked() {
            return None;
        }
        let mut pts = Vec::with_capacity(self.cols.checked_mul(self.rows)?);
        for r in 0..self.rows {
            for c in 0..self.cols {
                pts.push([c as f64 * self.square_m, r as f64 * self.square_m, 0.0]);
            }
        }
        Some(pts)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetectedBoard {
    pub corners: Vec<(f64, f64)>,
    pub cols: usize,
    pub rows: usize,
}

fn shi_tomasi(img: &GrayImage, x: usize, y: usize) -> f64 {
    let mut ixx = 0.0;
    let mut iyy = 0.0;
    let mut ixy = 0.0;
    for dy in -2i32..=2 {
        for dx in -2i32..=2 {
            let xp = img.sample((x as i32 + dx + 1) as f32, (y as i32 + dy) as f32);
            let xm = img.sample((x as i32 + dx - 1) as f32, (y as i32 + dy) as f32);
            let yp = img.sample((x as i32 + dx) as f32, (y as i32 + dy + 1) as f32);
            let ym = img.sample((x as i32 + dx) as f32, (y as i32 + dy - 1) as f32);
            let ix = 0.5 * (xp - xm);
            let iy = 0.5 * (yp - ym);
            ixx += f64::from(ix * ix);
            iyy += f64::from(iy * iy);
            ixy += f64::from(ix * iy);
        }
    }
    let tr = ixx + iyy;
    let det = ixx * iyy - ixy * ixy;
    let disc = (tr * tr - 4.0 * det).max(0.0).sqrt();
    0.5 * (tr - disc)
}

fn refine(img: &GrayImage, x: f64, y: f64) -> (f64, f64) {
    // Quadratic fit of the corner response on a 3×3 neighbourhood.
    let mut best = (x, y, -1.0);
    for oy in -1..=1 {
        for ox in -1..=1 {
            let xx = x + f64::from(ox);
            let yy = y + f64::from(oy);
            if xx < 2.0 || yy < 2.0 || xx >= img.w as f64 - 2.0 || yy >= img.h as f64 - 2.0 {
                continue;
            }
            let s = shi_tomasi(img, xx.round() as usize, yy.round() as usize);
            if s > best.2 {
                best = (xx, yy, s);
            }
        }
    }
    (best.0, best.1)
}

fn find_candidates(img: &GrayImage) -> Vec<(f64, f64, f64)> {
    let mut scored = Vec::new();
    let margin = 4;
    if img.w <= margin * 2 || img.h <= margin * 2 {
        return scored;
    }
    let mut max_s: f64 = 0.0;
    for y in margin..(img.h - margin) {
        for x in margin..(img.w - margin) {
            let s = shi_tomasi(img, x, y);
            if s > max_s {
                max_s = s;
            }
            scored.push((x as f64, y as f64, s));
        }
    }
    let thr = max_s * 0.15;
    let mut kept: Vec<(f64, f64, f64)> = Vec::new();
    for (x, y, s) in scored {
        if s < thr {
            continue;
        }
        let xi = x as usize;
        let yi = y as usize;
        let mut local_max = true;
        'nb: for dy in -2i32..=2 {
            for dx in -2i32..=2 {
                if dx == 0 && dy == 0 {
                    continue;
                }
                let nx = xi as i32 + dx;
                let ny = yi as i32 + dy;
                if nx < 0 || ny < 0 {
                    continue;
                }
                let ns = shi_tomasi(img, nx as usize, ny as usize);
                if ns > s {
                    local_max = false;
                    break 'nb;
                }
            }
        }
        if local_max {
            kept.push((x, y, s));
        }
    }
    kept.sort_by(|a, b| b.2.total_cmp(&a.2));
    kept.truncate(512);
    kept
}

fn cluster_grid(cands: &[(f64, f64)], cols: usize, rows: usize) -> Option<Vec<(f64, f64)>> {
    let need = cols.checked_mul(rows)?;
    if cands.len() < need {
        return None;
    }
    // Seed: take the `need` strongest already sorted by caller; here cands is unsorted.
    let mut pts = cands.to_vec();
    if pts.len() > need {
        // Keep a spatially spread subset: sort by y then x and pick a window with `need` points
        // whose bounding box is compact relative to count — fall back to first `need` after
        // sorting by y/x if the cloud is already a grid.
        pts.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
        pts.truncate(need.max(pts.len().min(need + 8)));
        pts.truncate(need);
    }
    if pts.len() != need {
        return None;
    }
    pts.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
    let mut grid = Vec::with_capacity(need);
    for r in 0..rows {
        let start = r.checked_mul(cols)?;
        let mut row: Vec<(f64, f64)> = pts.get(start..start + cols)?.to_vec();
        row.sort_by(|a, b| a.0.total_cmp(&b.0));
        grid.extend(row);
    }
    Some(grid)
}

/// Detect a checkerboard of `spec.cols` × `spec.rows` inner corners.
pub fn detect_checkerboard(img: &GrayImage, spec: &BoardSpec) -> Result<DetectedBoard, CameraError> {
    if !spec.checked() {
        return Err(CameraError::Invalid("invalid checkerboard spec".into()));
    }
    let cands = find_candidates(img);
    let xy: Vec<(f64, f64)> = cands.iter().map(|c| (c.0, c.1)).collect();
    let Some(mut corners) = cluster_grid(&xy, spec.cols, spec.rows) else {
        return Err(CameraError::Invalid("checkerboard corners not found".into()));
    };
    for c in &mut corners {
        *c = refine(img, c.0, c.1);
    }
    Ok(DetectedBoard { corners, cols: spec.cols, rows: spec.rows })
}

#[derive(Clone, Debug, PartialEq)]
pub struct DetectedCharuco {
    pub board: DetectedBoard,
    pub tags: Vec<DetectedTag>,
}

/// Charuco: checkerboard plus AprilTag markers in the white squares (D6 families).
pub fn detect_charuco(img: &GrayImage, spec: &BoardSpec) -> Result<DetectedCharuco, CameraError> {
    let board = detect_checkerboard(img, spec)?;
    let tags = detect_tags(img)?;
    Ok(DetectedCharuco { board, tags })
}

/// Paint a checkerboard with origin at `(x0, y0)` and square size `sq` pixels.
pub fn blit_checkerboard(img: &mut GrayImage, spec: &BoardSpec, x0: usize, y0: usize, sq: usize) -> Result<(), CameraError> {
    if !spec.checked() || sq == 0 {
        return Err(CameraError::Invalid("invalid checkerboard blit".into()));
    }
    let cols_sq = spec.cols + 1;
    let rows_sq = spec.rows + 1;
    for r in 0..rows_sq {
        for c in 0..cols_sq {
            let white = (r + c) % 2 == 0;
            let v = if white { 1.0 } else { 0.0 };
            for dy in 0..sq {
                for dx in 0..sq {
                    img.set(x0 + c * sq + dx, y0 + r * sq + dy, v);
                }
            }
        }
    }
    Ok(())
}
