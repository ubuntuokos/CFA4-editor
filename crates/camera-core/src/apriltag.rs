//! AprilTag tag36h11 detection and rendering (own Rust; family codes in [`crate::tag36h11`]).

use crate::CameraError;
use crate::homography::{Homography, fit_homography};
use crate::image::GrayImage;
use crate::tag36h11::{BIT_XY, CODES, NCODES};

/// Detected tag with image corners in clockwise order starting at the tag's top-left
/// (as printed, before any rotation of the payload).
#[derive(Clone, Debug, PartialEq)]
pub struct DetectedTag {
    pub id: u32,
    pub hamming: u32,
    pub corners: [(f64, f64); 4],
    pub center: (f64, f64),
    pub confidence: f64,
}

const MAX_TAGS: usize = 256;
const MAX_HAMMING: u32 = 2;

fn hamming64(a: u64, b: u64) -> u32 {
    (a ^ b).count_ones()
}

fn rotate_bits(code: u64, rot: u32) -> u64 {
    // 36-bit payload; rotate the sampled bit order by 90° `rot` times.
    let mut bits = [0u8; 36];
    for i in 0..36 {
        bits[i] = ((code >> (35 - i)) & 1) as u8;
    }
    let mut cur = bits;
    for _ in 0..(rot % 4) {
        let mut next = [0u8; 36];
        // Map each bit location through a 90° CW rotation of the 8×8 grid.
        for i in 0..36 {
            let (x, y) = BIT_XY[i];
            let nx = 7 - y;
            let ny = x;
            if let Some(j) = BIT_XY.iter().position(|&(bx, by)| bx == nx && by == ny) {
                next[j] = cur[i];
            }
        }
        cur = next;
    }
    let mut out = 0u64;
    for b in cur {
        out = (out << 1) | u64::from(b);
    }
    out
}

fn decode_payload(img: &GrayImage, h: &Homography) -> Option<(u64, f64)> {
    let mut code = 0u64;
    let mut contrast = 0.0;
    for (i, &(bx, by)) in BIT_XY.iter().enumerate() {
        let (u, v) = h.apply(f64::from(bx) + 0.5, f64::from(by) + 0.5)?;
        let s = img.sample(u as f32, v as f32);
        if s > 0.5 {
            code |= 1 << (35 - i);
        }
        contrast += (s - 0.5).abs() as f64;
    }
    Some((code, contrast / 36.0))
}

fn match_code(code: u64) -> Option<(u32, u32, u32)> {
    let mut best = None;
    for rot in 0..4 {
        let rotated = rotate_bits(code, rot);
        for (id, &c) in CODES.iter().enumerate() {
            let d = hamming64(rotated, c);
            if d <= MAX_HAMMING {
                let better = match best {
                    None => true,
                    Some((_, hd, _)) => d < hd,
                };
                if better {
                    best = Some((id as u32, d, rot));
                }
            }
        }
    }
    best
}

fn cross2(o: (f64, f64), a: (f64, f64), b: (f64, f64)) -> f64 {
    (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
}

fn convex_hull(pts: &[(f64, f64)]) -> Vec<(f64, f64)> {
    let mut p = pts.to_vec();
    p.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    p.dedup_by(|a, b| (a.0 - b.0).abs() < 1e-9 && (a.1 - b.1).abs() < 1e-9);
    if p.len() <= 2 {
        return p;
    }
    let mut lower = Vec::new();
    for pt in &p {
        while lower.len() >= 2 && cross2(lower[lower.len() - 2], lower[lower.len() - 1], *pt) <= 0.0 {
            lower.pop();
        }
        lower.push(*pt);
    }
    let mut upper = Vec::new();
    for pt in p.iter().rev() {
        while upper.len() >= 2 && cross2(upper[upper.len() - 2], upper[upper.len() - 1], *pt) <= 0.0 {
            upper.pop();
        }
        upper.push(*pt);
    }
    lower.pop();
    upper.pop();
    lower.extend(upper);
    lower
}

fn simplify_quad(mut hull: Vec<(f64, f64)>) -> Option<[(f64, f64); 4]> {
    if hull.len() < 4 {
        return None;
    }
    while hull.len() > 4 {
        let n = hull.len();
        let mut best_i = 0;
        let mut best_a = f64::INFINITY;
        for i in 0..n {
            let a = hull[(i + n - 1) % n];
            let b = hull[i];
            let c = hull[(i + 1) % n];
            let area = cross2(a, b, c).abs();
            if area < best_a {
                best_a = area;
                best_i = i;
            }
        }
        hull.remove(best_i);
    }
    let mut cx = 0.0;
    let mut cy = 0.0;
    for p in &hull {
        cx += p.0;
        cy += p.1;
    }
    cx /= 4.0;
    cy /= 4.0;
    hull.sort_by(|a, b| (a.1 - cy).atan2(a.0 - cx).total_cmp(&(b.1 - cy).atan2(b.0 - cx)));
    let mut start = 0;
    let mut best = f64::INFINITY;
    for (i, p) in hull.iter().enumerate() {
        let s = p.0 + p.1;
        if s < best {
            best = s;
            start = i;
        }
    }
    let mut q = [(0.0, 0.0); 4];
    for i in 0..4 {
        q[i] = *hull.get((start + i) % 4)?;
    }
    Some(q)
}

fn order_quad(pts: &[(f64, f64)]) -> Option<[(f64, f64); 4]> {
    if pts.len() < 4 {
        return None;
    }
    simplify_quad(convex_hull(pts))
}

fn quad_area(q: &[(f64, f64); 4]) -> f64 {
    let mut a = 0.0;
    for i in 0..4 {
        let j = (i + 1) % 4;
        a += q[i].0 * q[j].1 - q[j].0 * q[i].1;
    }
    a.abs() * 0.5
}

/// Detect tag36h11 markers. Empty image or no tags returns an empty list, not a crash.
pub fn detect_tags(img: &GrayImage) -> Result<Vec<DetectedTag>, CameraError> {
    if img.w < 16 || img.h < 16 {
        return Ok(Vec::new());
    }
    let mut bin = vec![false; img.w * img.h];
    // Adaptive threshold: pixel darker than local mean.
    let r = 3i32;
    for y in 0..img.h {
        for x in 0..img.w {
            let mut sum = 0.0;
            let mut n = 0.0;
            for dy in -r..=r {
                for dx in -r..=r {
                    sum += img.sample((x as i32 + dx) as f32, (y as i32 + dy) as f32);
                    n += 1.0;
                }
            }
            let mean = sum / n;
            let v = img.get(x, y).unwrap_or(1.0);
            if let Some(b) = bin.get_mut(y * img.w + x) {
                *b = v < mean - 0.04 && v < 0.55;
            }
        }
    }
    let mut seen = vec![false; img.w * img.h];
    let mut tags = Vec::new();
    let dirs = [(1i32, 0), (-1, 0), (0, 1), (0, -1)];
    for y0 in 0..img.h {
        for x0 in 0..img.w {
            let idx = y0 * img.w + x0;
            if seen.get(idx).copied().unwrap_or(true) || !bin.get(idx).copied().unwrap_or(false) {
                continue;
            }
            // Flood fill.
            let mut stack = vec![(x0, y0)];
            if let Some(s) = seen.get_mut(idx) {
                *s = true;
            }
            let mut minx = x0;
            let mut maxx = x0;
            let mut miny = y0;
            let mut maxy = y0;
            let mut count = 0usize;
            let mut border = Vec::new();
            while let Some((x, y)) = stack.pop() {
                count += 1;
                if count > img.w * img.h {
                    break;
                }
                minx = minx.min(x);
                maxx = maxx.max(x);
                miny = miny.min(y);
                maxy = maxy.max(y);
                let mut is_border = false;
                for (dx, dy) in dirs {
                    let nx = x as i32 + dx;
                    let ny = y as i32 + dy;
                    if nx < 0 || ny < 0 || nx >= img.w as i32 || ny >= img.h as i32 {
                        is_border = true;
                        continue;
                    }
                    let ni = ny as usize * img.w + nx as usize;
                    if !bin.get(ni).copied().unwrap_or(false) {
                        is_border = true;
                    } else if !seen.get(ni).copied().unwrap_or(true) {
                        if let Some(s) = seen.get_mut(ni) {
                            *s = true;
                        }
                        stack.push((nx as usize, ny as usize));
                    }
                }
                if is_border {
                    border.push((x as f64, y as f64));
                }
            }
            let bw = maxx.saturating_sub(minx) + 1;
            let bh = maxy.saturating_sub(miny) + 1;
            if count < 64 || bw < 12 || bh < 12 || border.len() < 16 {
                continue;
            }
            let Some(quad) = order_quad(&border) else { continue };
            if quad_area(&quad) < 80.0 {
                continue;
            }
            let src = [(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)];
            let Some(h) = fit_homography(&src, &quad) else { continue };
            let Some((code, contrast)) = decode_payload(img, &h) else { continue };
            let Some((id, ham, rot)) = match_code(code) else {
                continue;
            };
            if id as usize >= NCODES {
                continue;
            }
            // Rotate corners so index 0 is the printed top-left.
            let mut corners = quad;
            corners.rotate_left(rot as usize);
            let center =
                ((corners[0].0 + corners[1].0 + corners[2].0 + corners[3].0) * 0.25, (corners[0].1 + corners[1].1 + corners[2].1 + corners[3].1) * 0.25);
            let confidence = ((1.0 - f64::from(ham) / 4.0) * (0.5 + contrast)).clamp(0.0, 1.0);
            tags.push(DetectedTag { id, hamming: ham, corners, center, confidence });
            if tags.len() >= MAX_TAGS {
                return Ok(tags);
            }
        }
    }
    Ok(tags)
}

/// Render a tag36h11 marker into `img` with axis-aligned placement.
pub fn blit_tag(img: &mut GrayImage, id: u32, x0: usize, y0: usize, cell: usize) -> Result<(), CameraError> {
    let code = *CODES.get(id as usize).ok_or_else(|| CameraError::Invalid("unknown AprilTag id".into()))?;
    if cell == 0 {
        return Err(CameraError::Invalid("tag cell size is zero".into()));
    }
    let mut bits = [[true; 8]; 8];
    for y in 0..8 {
        for x in 0..8 {
            bits[y][x] = false; // black border
        }
    }
    for i in 0..36 {
        let (bx, by) = BIT_XY[i];
        let on = ((code >> (35 - i)) & 1) == 1;
        if let Some(row) = bits.get_mut(by as usize)
            && let Some(cellb) = row.get_mut(bx as usize)
        {
            *cellb = on;
        }
    }
    for y in 0..8 {
        for x in 0..8 {
            let white = bits[y][x];
            let v = if white { 1.0 } else { 0.0 };
            for dy in 0..cell {
                for dx in 0..cell {
                    img.set(x0 + x * cell + dx, y0 + y * cell + dy, v);
                }
            }
        }
    }
    Ok(())
}

/// Tag-plane corners in metres, origin at the tag centre, Z = 0, Y down in the tag plane
/// matching image corner order after detection (top-left, top-right, bottom-right, bottom-left).
pub fn tag_object_corners(size_m: f64) -> Option<[[f64; 3]; 4]> {
    if !size_m.is_finite() || size_m <= 0.0 {
        return None;
    }
    let h = size_m * 0.5;
    Some([[-h, -h, 0.0], [h, -h, 0.0], [h, h, 0.0], [-h, h, 0.0]])
}
