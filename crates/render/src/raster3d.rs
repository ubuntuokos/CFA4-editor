//! The built-in software 3D preview (plan CFA4-UNREAL-CAPABILITY-ADAPTATION-001 N-5): one picture of a
//! glTF / OBJ / STL scene from its camera at an animation time, drawn by the CFA4's own code.
//!
//! It is a *preview*, not a final render: flat shading from the face normal with one directional light and a
//! little ambient, no textures, no PBR, no shadows, no anti-aliasing. The picture is premultiplied linear RGBA
//! (the compositor's [`Image`]); pixels no triangle covers stay transparent, so the 3D clip composites over
//! the tracks below it.
//!
//! The rasterizer is a CPU z-buffer with half-space triangle filling, parallel over bands of rows. The input is
//! hostile: every size is checked against [`Raster3dLimits`] before memory is taken, a non-finite vertex or
//! matrix drops that triangle (never the picture), and nothing here can panic.

use crate::image::Image;
use cfa4_model3d::{MeshGeometry, Projection, SceneGeometry, mat_mul, transform_point, world_matrices};
use rayon::prelude::*;

/// Resource limits of one picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Raster3dLimits {
    /// Most triangles drawn (instances counted separately).
    pub max_triangles: usize,
    /// Most pixels of the picture.
    pub max_pixels: usize,
}

impl Default for Raster3dLimits {
    fn default() -> Self {
        Self { max_triangles: 4_000_000, max_pixels: 4096 * 4096 }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Raster3dError {
    /// A zero or too large picture.
    Size,
    /// More triangles than [`Raster3dLimits::max_triangles`].
    TooManyTriangles,
    /// The camera's matrix cannot be inverted.
    BadCamera,
}

impl std::fmt::Display for Raster3dError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Raster3dError::Size => f.write_str("the 3D preview size is zero or too large"),
            Raster3dError::TooManyTriangles => f.write_str("the 3D scene has too many triangles for the built-in preview"),
            Raster3dError::BadCamera => f.write_str("the 3D camera cannot be used (its matrix is not invertible)"),
        }
    }
}

impl std::error::Error for Raster3dError {}

/// The camera a picture is taken from: its world matrix (column-major, looking down -Z, +Y up as in glTF) and
/// its projection.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraSetup {
    pub world: [f64; 16],
    pub projection: Projection,
}

const BAND_ROWS: usize = 16;
const DEFAULT_YFOV: f64 = 0.7;
/// Where the light comes from, in camera space (towards the light): up, left, front.
const LIGHT: [f64; 3] = [-0.35, 0.55, 0.76];
const AMBIENT: f64 = 0.25;
const BASE_GREY: f64 = 0.8;

fn world_of_meshes(geo: &SceneGeometry, anim: Option<(usize, f64)>) -> Vec<[f64; 16]> {
    let sel = anim.and_then(|(i, secs)| geo.animations.get(i).map(|a| (a, secs)));
    world_matrices(&geo.scene.nodes, sel)
}

/// Every mesh instance as `(mesh geometry, world matrix)`.
fn instances<'a>(geo: &'a SceneGeometry, world: &'a [[f64; 16]]) -> impl Iterator<Item = (&'a MeshGeometry, &'a [f64; 16])> {
    geo.scene.nodes.iter().zip(world).filter_map(move |(n, w)| n.mesh.and_then(|m| geo.meshes.get(m)).map(|g| (g, w)))
}

/// Total triangles over all instances (saturating).
pub fn triangle_instances(geo: &SceneGeometry) -> usize {
    let w: Vec<[f64; 16]> = vec![cfa4_model3d::IDENTITY; geo.scene.nodes.len()];
    instances(geo, &w).fold(0usize, |a, (g, _)| a.saturating_add(g.indices.len() / 3))
}

/// The camera of a picture. `pick` is the index of a scene camera (`Scene3dClip::camera`); without one, or when
/// no node carries it, the first camera node is used, and a scene with no camera is framed from the front.
pub fn camera_for(geo: &SceneGeometry, anim: Option<(usize, f64)>, pick: Option<u64>) -> CameraSetup {
    let world = world_of_meshes(geo, anim);
    let wanted = pick.and_then(|p| usize::try_from(p).ok());
    let node_cam =
        |want: Option<usize>| geo.scene.nodes.iter().zip(&world).find_map(|(n, w)| n.camera.filter(|c| want.is_none_or(|x| x == *c)).map(|c| (c, w)));
    let found = wanted.and_then(|p| node_cam(Some(p))).or_else(|| node_cam(None));
    if let Some((cam, w)) = found.and_then(|(ci, w)| geo.scene.cameras.get(ci).map(|c| (c, w))) {
        return CameraSetup { world: *w, projection: cam.projection.clone() };
    }
    default_camera(geo, &world)
}

/// A camera in front of the whole scene (the scene's bounds fill about 80 % of the picture).
fn default_camera(geo: &SceneGeometry, world: &[[f64; 16]]) -> CameraSetup {
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for (g, w) in instances(geo, world) {
        for p in &g.positions {
            let q = transform_point(w, [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])]);
            if q.iter().all(|v| v.is_finite()) {
                for k in 0..3 {
                    lo[k] = lo[k].min(q[k]);
                    hi[k] = hi[k].max(q[k]);
                }
            }
        }
    }
    let (c, r) = if lo.iter().chain(&hi).all(|v| v.is_finite()) {
        let c = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, (lo[2] + hi[2]) / 2.0];
        let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
        (c, ((d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt() / 2.0).max(1e-3))
    } else {
        ([0.0; 3], 1.0)
    };
    let dist = r / (DEFAULT_YFOV / 2.0).tan() * 1.25 + r;
    let mut m = cfa4_model3d::IDENTITY;
    m[12] = c[0];
    m[13] = c[1];
    m[14] = c[2] + dist;
    CameraSetup { world: m, projection: Projection::Perspective { yfov: DEFAULT_YFOV, aspect: None, znear: (dist - r).max(dist * 0.01).max(1e-4), zfar: None } }
}

/// The inverse of a column-major affine matrix, `None` when singular or not finite.
fn affine_inverse(m: &[f64; 16]) -> Option<[f64; 16]> {
    let (a, b, c) = ([m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]);
    let cross = |u: [f64; 3], v: [f64; 3]| [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
    let (bc, ca, ab) = (cross(b, c), cross(c, a), cross(a, b));
    let det = a[0] * bc[0] + a[1] * bc[1] + a[2] * bc[2];
    if !det.is_finite() || det.abs() < 1e-18 {
        return None;
    }
    // rows of the inverse 3x3 are bc, ca, ab (divided by det)
    let inv3 = [[bc[0], bc[1], bc[2]], [ca[0], ca[1], ca[2]], [ab[0], ab[1], ab[2]]];
    let mut o = [0.0; 16];
    for (r, row) in inv3.iter().enumerate() {
        for (cidx, v) in row.iter().enumerate() {
            o[cidx * 4 + r] = v / det;
        }
    }
    let t = [m[12], m[13], m[14]];
    for r in 0..3 {
        o[12 + r] = -(o[r] * t[0] + o[4 + r] * t[1] + o[8 + r] * t[2]);
    }
    o[15] = 1.0;
    o.iter().all(|v| v.is_finite()).then_some(o)
}

/// One triangle on the screen: pixel coordinates, a depth key (larger is nearer) and its brightness.
struct ScreenTri {
    x: [f32; 3],
    y: [f32; 3],
    d: [f32; 3],
    shade: f32,
    y_min: i32,
    y_max: i32,
}

struct Lens {
    persp: bool,
    /// tan(yfov / 2) for a perspective lens, the half height for an orthographic one.
    scale: f64,
    near: f64,
    aspect: f64,
}

fn lens_of(p: &Projection, aspect: f64) -> Lens {
    match *p {
        Projection::Perspective { yfov, znear, .. } => {
            let yfov = if yfov.is_finite() && yfov > 1e-3 && yfov < 3.1 { yfov } else { DEFAULT_YFOV };
            let near = if znear.is_finite() && znear > 0.0 { znear } else { 0.01 };
            Lens { persp: true, scale: (yfov / 2.0).tan(), near, aspect }
        }
        Projection::Orthographic { ymag, znear, .. } => {
            let ymag = if ymag.is_finite() && ymag.abs() > 1e-9 { ymag.abs() } else { 1.0 };
            let near = if znear.is_finite() { znear.max(0.0) } else { 0.0 };
            Lens { persp: false, scale: ymag, near, aspect }
        }
    }
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// Draw the scene as seen by `camera` at the animation `anim` (animation index and seconds) into a picture of
/// `w` × `h` pixels.
///
/// # Errors
/// [`Raster3dError`] for a size or triangle count past `limits` and for a camera that cannot be inverted.
pub fn render_scene(
    geo: &SceneGeometry,
    camera: &CameraSetup,
    anim: Option<(usize, f64)>,
    w: usize,
    h: usize,
    limits: &Raster3dLimits,
) -> Result<Image, Raster3dError> {
    if w == 0 || h == 0 || w.checked_mul(h).is_none_or(|p| p > limits.max_pixels || p > Image::MAX_PIXELS) {
        return Err(Raster3dError::Size);
    }
    let world = world_of_meshes(geo, anim);
    let total = instances(geo, &world).fold(0usize, |a, (g, _)| a.saturating_add(g.indices.len() / 3));
    if total > limits.max_triangles {
        return Err(Raster3dError::TooManyTriangles);
    }
    let view = affine_inverse(&camera.world).ok_or(Raster3dError::BadCamera)?;
    let lens = lens_of(&camera.projection, w as f64 / h as f64);

    let mut tris: Vec<ScreenTri> = Vec::with_capacity(total.min(1 << 20));
    for (g, wm) in instances(geo, &world) {
        let m = mat_mul(&view, wm);
        // vertices into camera space once per instance (a non-finite one stays NaN and drops its triangles)
        let cam: Vec<[f64; 3]> = g.positions.iter().map(|p| transform_point(&m, [f64::from(p[0]), f64::from(p[1]), f64::from(p[2])])).collect();
        for t in g.indices.chunks_exact(3) {
            let (Some(a), Some(b), Some(c)) = (cam.get(t[0] as usize), cam.get(t[1] as usize), cam.get(t[2] as usize)) else { continue };
            if ![a, b, c].iter().all(|v| v.iter().all(|x| x.is_finite())) {
                continue;
            }
            push_triangle(&mut tris, [*a, *b, *c], &lens, w, h);
        }
    }

    let mut img = Image::new(w, h);
    if img.px.len() != w * h * 4 {
        return Err(Raster3dError::Size);
    }
    let mut depth = vec![f32::NEG_INFINITY; w * h];
    img.px.par_chunks_mut(w * 4 * BAND_ROWS).zip(depth.par_chunks_mut(w * BAND_ROWS)).enumerate().for_each(|(band, (px, z))| {
        let y0 = band * BAND_ROWS;
        let rows = z.len() / w;
        fill_band(&tris, px, z, w, y0, rows);
    });
    Ok(img)
}

/// Clip one camera-space triangle against the near plane and add what is left to `out`.
fn push_triangle(out: &mut Vec<ScreenTri>, v: [[f64; 3]; 3], lens: &Lens, w: usize, h: usize) {
    // face normal in camera space, turned towards the viewer (a triangle is lit from both sides)
    let n = {
        let (e1, e2) = (sub(v[1], v[0]), sub(v[2], v[0]));
        [e1[1] * e2[2] - e1[2] * e2[1], e1[2] * e2[0] - e1[0] * e2[2], e1[0] * e2[1] - e1[1] * e2[0]]
    };
    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if !len.is_finite() || len < 1e-30 {
        return;
    }
    let to_viewer = if lens.persp { [-v[0][0], -v[0][1], -v[0][2]] } else { [0.0, 0.0, 1.0] };
    let facing = if n[0] * to_viewer[0] + n[1] * to_viewer[1] + n[2] * to_viewer[2] < 0.0 { -1.0 } else { 1.0 };
    let ndl = (facing * (n[0] * LIGHT[0] + n[1] * LIGHT[1] + n[2] * LIGHT[2]) / len).max(0.0);
    let shade = (BASE_GREY * (AMBIENT + (1.0 - AMBIENT) * ndl)) as f32;

    // near plane: keep z <= -near
    let limit = -lens.near;
    let inside = [v[0][2] <= limit, v[1][2] <= limit, v[2][2] <= limit];
    let mut poly: Vec<[f64; 3]> = Vec::with_capacity(4);
    for i in 0..3 {
        let (a, b) = (v[i], v[(i + 1) % 3]);
        if inside[i] {
            poly.push(a);
        }
        if inside[i] != inside[(i + 1) % 3] {
            let dz = b[2] - a[2];
            if dz.abs() > 0.0 {
                let t = (limit - a[2]) / dz;
                poly.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, limit]);
            }
        }
    }
    if poly.len() < 3 {
        return;
    }
    let project = |p: [f64; 3]| -> Option<(f32, f32, f32)> {
        let (nx, ny, key) = if lens.persp {
            let d = -p[2];
            if d <= 0.0 {
                return None;
            }
            (p[0] / (d * lens.scale * lens.aspect), p[1] / (d * lens.scale), 1.0 / d)
        } else {
            (p[0] / (lens.scale * lens.aspect), p[1] / lens.scale, p[2])
        };
        let sx = (nx * 0.5 + 0.5) * w as f64;
        let sy = (0.5 - ny * 0.5) * h as f64;
        (sx.is_finite() && sy.is_finite() && key.is_finite() && sx.abs() < 1e9 && sy.abs() < 1e9).then_some((sx as f32, sy as f32, key as f32))
    };
    for k in 1..poly.len() - 1 {
        let (Some(a), Some(b), Some(c)) = (project(poly[0]), project(poly[k]), project(poly[k + 1])) else { continue };
        let y_lo = a.1.min(b.1).min(c.1).floor().max(0.0) as i32;
        let y_hi = a.1.max(b.1).max(c.1).ceil().min(h as f32) as i32;
        if y_hi <= y_lo || a.0.max(b.0).max(c.0) < 0.0 || a.0.min(b.0).min(c.0) > w as f32 {
            continue;
        }
        out.push(ScreenTri { x: [a.0, b.0, c.0], y: [a.1, b.1, c.1], d: [a.2, b.2, c.2], shade, y_min: y_lo, y_max: y_hi });
    }
}

fn fill_band(tris: &[ScreenTri], px: &mut [f32], z: &mut [f32], w: usize, y0: usize, rows: usize) {
    let (band_lo, band_hi) = (y0 as i32, (y0 + rows) as i32);
    for t in tris {
        if t.y_max <= band_lo || t.y_min >= band_hi {
            continue;
        }
        let area = (t.x[1] - t.x[0]) * (t.y[2] - t.y[0]) - (t.y[1] - t.y[0]) * (t.x[2] - t.x[0]);
        if !area.is_finite() || area.abs() < 1e-9 {
            continue;
        }
        let inv = 1.0 / area;
        let x_lo = t.x[0].min(t.x[1]).min(t.x[2]).floor().max(0.0) as usize;
        let x_hi = (t.x[0].max(t.x[1]).max(t.x[2]).ceil().min(w as f32) as usize).min(w);
        let (ya, yb) = (t.y_min.max(band_lo) as usize, t.y_max.min(band_hi) as usize);
        for y in ya..yb {
            let py = y as f32 + 0.5;
            let row = y - y0;
            for x in x_lo..x_hi {
                let pxx = x as f32 + 0.5;
                let w0 = ((t.x[2] - t.x[1]) * (py - t.y[1]) - (t.y[2] - t.y[1]) * (pxx - t.x[1])) * inv;
                let w1 = ((t.x[0] - t.x[2]) * (py - t.y[2]) - (t.y[0] - t.y[2]) * (pxx - t.x[2])) * inv;
                let w2 = 1.0 - w0 - w1;
                if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                    continue;
                }
                let d = w0 * t.d[0] + w1 * t.d[1] + w2 * t.d[2];
                let i = row * w + x;
                if let Some(slot) = z.get_mut(i).filter(|slot| d > **slot) {
                    *slot = d;
                    if let Some(p) = px.get_mut(i * 4..i * 4 + 4) {
                        p.copy_from_slice(&[t.shade, t.shade, t.shade, 1.0]);
                    }
                }
            }
        }
    }
}

/// The whole step the engine and the compositor take: pick the camera, pose the scene at `anim` and draw it.
///
/// # Errors
/// See [`render_scene`].
pub fn render_view(
    geo: &SceneGeometry,
    camera_pick: Option<u64>,
    anim: Option<(usize, f64)>,
    w: usize,
    h: usize,
    limits: &Raster3dLimits,
) -> Result<Image, Raster3dError> {
    let cam = camera_for(geo, anim, camera_pick);
    render_scene(geo, &cam, anim, w, h, limits)
}

#[cfg(test)]
#[path = "raster3d_tests.rs"]
mod tests;
