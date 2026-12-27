//! Warp Stabilizer, **Subspace Warp** method.
//!
//! A hand-held shot of a scene with depth moves different parts of the picture differently, so no
//! single homography can hold it still. Subspace Warp stabilizes it with a mesh:
//!
//! 1. **Analysis** — the clip is decoded small and long feature trajectories are followed through
//!    it ([`crate::trajectories`]).
//! 2. **Smoothing** — the trajectories are smoothed together in a low-dimensional subspace
//!    ([`crate::subspace`], after Liu et al., ACM TOG 2011), which keeps tracks at different depths
//!    consistent. This gives, for every frame, where each tracked point is and where the smoothed
//!    camera wants it.
//! 3. **Mesh** — per frame, a grid of control points is fitted to those pairs. Every control point
//!    takes a Gaussian-weighted local affine fit of the pairs around it, pulled towards the
//!    frame's global affine fit where tracks are sparse, so the warp is local where the clip has
//!    parallax and rigid where it has not.
//! 4. **Framing** — as the other methods: Stabilize Only, Crop, Crop + Auto-scale (the smallest
//!    zoom about the centre that hides every border the mesh exposes, within Maximum Scale),
//!    Synthesize Edges. Preserve Scale has no meaning for a mesh and is ignored.
//!
//! The trajectory analysis is also kept on disk in the media cache's `Analysis` folder (the same
//! folder, keying and fault tolerance as the other methods, [`super::temporal::set_analysis_cache_dir`]),
//! so a clip is analysed once and not again after a restart. The smoothing and the meshes depend
//! on the effect's settings and are recomputed from the stored trajectories.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use cfa4_project::EffectInstance;
use rayon::prelude::*;

use super::perspective::{self, BANDS};
use super::*;
use crate::camera_path::{self, CameraPath, Step};
use crate::camera_smooth;
use crate::camera_warp::{self, Outcome, Reason};
use crate::epipolar::M3;
use crate::subspace::{self, Params, Smoothed};
use crate::track::{Gray, Prepared};
use crate::trajectories::{self, Track, Trajectories};

/// Control grid cells across and down.
const CELLS_X: usize = 16;
const CELLS_Y: usize = 12;

/// A mesh warp of one frame: for each node of a regular grid over the stabilized frame, where the
/// source picture has to be sampled (analysis pixels).
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Mesh {
    pub w: f64,
    pub h: f64,
    /// `(CELLS_X + 1) × (CELLS_Y + 1)` source positions, row-major.
    pub nodes: Vec<Vec2>,
}

impl Mesh {
    pub(crate) fn identity(w: f64, h: f64) -> Self {
        let nodes = (0..=CELLS_Y).flat_map(|j| (0..=CELLS_X).map(move |i| Vec2::new(w * i as f64 / CELLS_X as f64, h * j as f64 / CELLS_Y as f64))).collect();
        Self { w, h, nodes }
    }

    /// Source position for the stabilized position `p` (bilinear in the node grid; clamped to the
    /// grid outside).
    pub(crate) fn eval(&self, p: Vec2) -> Vec2 {
        let gx = (p.x / self.w * CELLS_X as f64).clamp(0.0, CELLS_X as f64 - 1e-9);
        let gy = (p.y / self.h * CELLS_Y as f64).clamp(0.0, CELLS_Y as f64 - 1e-9);
        let (i, j) = (gx.floor() as usize, gy.floor() as usize);
        let (tx, ty) = (gx - i as f64, gy - j as f64);
        let at = |i: usize, j: usize| self.nodes[j * (CELLS_X + 1) + i];
        let lerp = |a: Vec2, b: Vec2, t: f64| Vec2::new(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t);
        let (top, bot) = (lerp(at(i, j), at(i + 1, j), tx), lerp(at(i, j + 1), at(i + 1, j + 1), tx));
        // outside the frame the last cell is extended linearly
        let base = lerp(top, bot, ty);
        let ex = p.x / self.w * CELLS_X as f64 - gx;
        let ey = p.y / self.h * CELLS_Y as f64 - gy;
        if ex == 0.0 && ey == 0.0 {
            return base;
        }
        let dx = Vec2::new(at(i + 1, j).x - at(i, j).x, at(i + 1, j).y - at(i, j).y);
        let dy = Vec2::new(at(i, j + 1).x - at(i, j).x, at(i, j + 1).y - at(i, j).y);
        Vec2::new(base.x + dx.x * ex + dy.x * ey, base.y + dx.y * ex + dy.y * ey)
    }

    fn finite(&self) -> bool {
        self.nodes.iter().all(|n| n.x.is_finite() && n.y.is_finite())
    }
}

/// Solve `n x = r` for the symmetric 3×3 `n` and two right-hand sides; `None` when singular.
fn solve3(n: [[f64; 3]; 3], r: [[f64; 3]; 2]) -> Option<[[f64; 3]; 2]> {
    let det = n[0][0] * (n[1][1] * n[2][2] - n[1][2] * n[2][1]) - n[0][1] * (n[1][0] * n[2][2] - n[1][2] * n[2][0])
        + n[0][2] * (n[1][0] * n[2][1] - n[1][1] * n[2][0]);
    if det.abs() < 1e-12 {
        return None;
    }
    let inv = [
        [(n[1][1] * n[2][2] - n[1][2] * n[2][1]) / det, (n[0][2] * n[2][1] - n[0][1] * n[2][2]) / det, (n[0][1] * n[1][2] - n[0][2] * n[1][1]) / det],
        [(n[1][2] * n[2][0] - n[1][0] * n[2][2]) / det, (n[0][0] * n[2][2] - n[0][2] * n[2][0]) / det, (n[0][2] * n[1][0] - n[0][0] * n[1][2]) / det],
        [(n[1][0] * n[2][1] - n[1][1] * n[2][0]) / det, (n[0][1] * n[2][0] - n[0][0] * n[2][1]) / det, (n[0][0] * n[1][1] - n[0][1] * n[1][0]) / det],
    ];
    let mut out = [[0.0; 3]; 2];
    for c in 0..2 {
        for i in 0..3 {
            out[c][i] = (0..3).map(|k| inv[i][k] * r[c][k]).sum();
        }
    }
    Some(out)
}

/// Weighted least-squares affine map `dst → src` (rows: x then y; columns: ∂/∂x, ∂/∂y, offset at
/// `centre`), pulled towards `prior` by `ridge` (relative to the total weight).
fn local_affine(pairs: &[(Vec2, Vec2)], centre: Vec2, sigma: f64, prior: Option<&[[f64; 3]; 2]>, ridge: f64) -> Option<[[f64; 3]; 2]> {
    let mut n = [[0.0; 3]; 3];
    let mut r = [[0.0; 3]; 2];
    let mut wsum = 0.0;
    for (src, dst) in pairs {
        let (ux, uy) = (dst.x - centre.x, dst.y - centre.y);
        let w = (-(ux * ux + uy * uy) / (2.0 * sigma * sigma)).exp();
        if w < 1e-6 {
            continue;
        }
        let row = [ux, uy, 1.0];
        for a in 0..3 {
            for b in 0..3 {
                n[a][b] += w * row[a] * row[b];
            }
            r[0][a] += w * row[a] * src.x;
            r[1][a] += w * row[a] * src.y;
        }
        wsum += w;
    }
    if wsum < 1e-9 {
        return None;
    }
    if let Some(p) = prior {
        // prior in centred form: Jacobian as is, offset = prior map at the centre
        let off = [p[0][0] * centre.x + p[0][1] * centre.y + p[0][2], p[1][0] * centre.x + p[1][1] * centre.y + p[1][2]];
        let lam = [ridge * wsum * sigma * sigma, ridge * wsum * sigma * sigma, ridge * wsum * 0.01];
        for a in 0..3 {
            n[a][a] += lam[a];
        }
        for c in 0..2 {
            r[c][0] += lam[0] * p[c][0];
            r[c][1] += lam[1] * p[c][1];
            r[c][2] += lam[2] * off[c];
        }
    }
    solve3(n, r)
}

/// The mesh of one frame from its `(source, stabilized)` point pairs.
pub(crate) fn fit_mesh(pairs: &[(Vec2, Vec2)], w: f64, h: f64) -> Mesh {
    let mesh = Mesh::identity(w, h);
    if pairs.len() < 6 {
        return mesh;
    }
    // global affine over every pair (centred at the frame centre, large sigma, no prior)
    let c = Vec2::new(w / 2.0, h / 2.0);
    let Some(g) = local_affine(pairs, c, 1e9, None, 0.0) else { return mesh };
    // the global map as a prior in absolute form: src = J·dst + t with t = offset − J·centre
    let prior = [[g[0][0], g[0][1], g[0][2] - g[0][0] * c.x - g[0][1] * c.y], [g[1][0], g[1][1], g[1][2] - g[1][0] * c.x - g[1][1] * c.y]];
    let sigma = 0.22 * w.max(h);
    let nodes: Vec<Vec2> = (0..mesh.nodes.len())
        .map(|k| {
            let v = Vec2::new(w * (k % (CELLS_X + 1)) as f64 / CELLS_X as f64, h * (k / (CELLS_X + 1)) as f64 / CELLS_Y as f64);
            match local_affine(pairs, v, sigma, Some(&prior), 0.25) {
                Some(a) => Vec2::new(a[0][2], a[1][2]),
                None => Vec2::new(prior[0][0] * v.x + prior[0][1] * v.y + prior[0][2], prior[1][0] * v.x + prior[1][1] * v.y + prior[1][2]),
            }
        })
        .collect();
    let m = Mesh { w, h, nodes };
    if m.finite() { m } else { mesh }
}

/// Smallest zoom about the centre (≥ 1) that hides the borders the mesh exposes, within `max`.
pub(crate) fn cover_scale(mesh: &Mesh, max: f64) -> f64 {
    let (w, h) = (mesh.w, mesh.h);
    let (cx, cy) = (w / 2.0, h / 2.0);
    let covered = |z: f64| {
        let steps = 24;
        (0..=steps).all(|s| {
            let t = s as f64 / steps as f64;
            [(t * w, 0.0), (t * w, h), (0.0, t * h), (w, t * h)].iter().all(|&(x, y)| {
                let q = mesh.eval(Vec2::new(cx + (x - cx) / z, cy + (y - cy) / z));
                q.x >= -0.5 && q.y >= -0.5 && q.x <= w + 0.5 && q.y <= h + 0.5
            })
        })
    };
    if covered(1.0) {
        return 1.0;
    }
    let (mut lo, mut hi) = (1.0, max.max(1.0));
    if !covered(hi) {
        return hi;
    }
    for _ in 0..24 {
        let mid = (lo + hi) / 2.0;
        if covered(mid) {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    hi
}

/// Resample `img` through `mesh` (analysis pixels, scaled by `s` to the layer) with the output
/// zoomed about its centre by `zoom`. Pixels whose source falls outside stay clear.
pub(crate) fn warp(img: &Image, mesh: &Mesh, s: f64, zoom: f64) -> Image {
    let (w, h) = (img.w, img.h);
    let mut out = Image::new(w, h);
    if w == 0 || h == 0 {
        return out;
    }
    let (cx, cy) = (mesh.w / 2.0, mesh.h / 2.0);
    out.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
        for x in 0..w {
            let a = Vec2::new((x as f64 + 0.5) / s, (y as f64 + 0.5) / s);
            let q = mesh.eval(Vec2::new(cx + (a.x - cx) / zoom, cy + (a.y - cy) / zoom));
            let (qx, qy) = (q.x * s, q.y * s);
            if qx < -1.0 || qy < -1.0 || qx > w as f64 + 1.0 || qy > h as f64 + 1.0 {
                continue;
            }
            row[x * 4..x * 4 + 4].copy_from_slice(&img.sample_bilinear(qx as f32, qy as f32));
        }
    });
    out
}

/// Everything one setting of the effect needs.
struct Plan {
    meshes: Vec<Mesh>,
    /// Rolling Shutter Repair: per frame, each band's offset from the global motion (analysis px).
    /// Empty when the repair is off.
    band_offsets: Vec<[Vec2; BANDS]>,
    cover_crop: f64,
    cover_auto: f64,
    /// 3-D Camera only: why the Subspace Warp was used instead (`None`: the 3-D path was used).
    fallback: Option<Reason>,
}

type TrajCache = Mutex<HashMap<u64, Arc<Trajectories>>>;
fn traj_cache() -> &'static TrajCache {
    static C: OnceLock<TrajCache> = OnceLock::new();
    C.get_or_init(Default::default)
}
type PlanCache = Mutex<HashMap<u64, Arc<Plan>>>;
fn plan_cache() -> &'static PlanCache {
    static C: OnceLock<PlanCache> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Forget every cached analysis and plan (called with `clear_stabilizer_cache`).
pub(super) fn clear_cache() {
    if let Ok(mut c) = traj_cache().lock() {
        c.clear();
    }
    if let Ok(mut c) = plan_cache().lock() {
        c.clear();
    }
    if let Ok(mut c) = camera_cache().lock() {
        c.clear();
    }
}

/// Forget the plans only (the analysis and the camera paths stay): for timing what a method adds.
#[cfg(test)]
pub(super) fn drop_plans() {
    if let Ok(mut c) = plan_cache().lock() {
        c.clear();
    }
}

fn mix(h: u64, v: u64) -> u64 {
    (h ^ v).wrapping_mul(0x0100_0000_01b3)
}

fn gray_of(img: &Image) -> Gray {
    let px = img.px.par_chunks(4).map(|p| cfa4_color::linear_to_srgb(luma([p[0], p[1], p[2]]).clamp(0.0, 1.0))).collect();
    Gray::new(img.w, img.h, px)
}

/// Bump when the trajectory analysis changes (features, tracker, analysis size): old files stop matching.
const ANALYSIS_VERSION: u64 = 1;
const FILE_MAGIC: &[u8; 8] = b"CFA4SWT1";
/// Limits a stored file must keep to be believed (the in-memory analysis keeps far below them).
const MAX_FRAMES: usize = 20_000;
const MAX_TRACKS: usize = 200_000;
const MAX_POINTS: usize = 8_000_000;

/// The on-disk key: the media/range key plus every setting the trajectories depend on.
fn disk_key(media: u64, n: usize, fps: f64, detailed: bool) -> u64 {
    [0x5355_4254u64, ANALYSIS_VERSION, media, n as u64, fps.to_bits(), detailed as u64, trajectories::TARGET_POINTS as u64]
        .into_iter()
        .fold(0xcbf2_9ce4_8422_2325, mix)
}

fn file_for(dir: &Path, key: u64) -> PathBuf {
    dir.join(format!("subspace-{key:016x}.bin"))
}

fn encode(key: u64, t: &Trajectories) -> Vec<u8> {
    let points: usize = t.tracks.iter().map(|k| k.pts.len()).sum();
    let mut b = Vec::with_capacity(40 + t.tracks.len() * 8 + points * 16);
    b.extend_from_slice(FILE_MAGIC);
    b.extend_from_slice(&key.to_le_bytes());
    for v in [t.w, t.h, t.frames, t.tracks.len()] {
        b.extend_from_slice(&(v as u32).to_le_bytes());
    }
    for k in &t.tracks {
        b.extend_from_slice(&(k.start as u32).to_le_bytes());
        b.extend_from_slice(&(k.pts.len() as u32).to_le_bytes());
    }
    for k in &t.tracks {
        for p in &k.pts {
            b.extend_from_slice(&p.x.to_le_bytes());
            b.extend_from_slice(&p.y.to_le_bytes());
        }
    }
    b
}

/// Stored trajectories, or `None` for anything that is not exactly what [`encode`] wrote for `key`.
pub(crate) fn decode(key: u64, b: &[u8]) -> Option<Trajectories> {
    let (magic, rest) = b.split_at_checked(8)?;
    if magic != FILE_MAGIC {
        return None;
    }
    let u32_at = |o: usize| Some(u32::from_le_bytes(rest.get(o..o.checked_add(4)?)?.try_into().ok()?) as usize);
    if u64::from_le_bytes(rest.get(0..8)?.try_into().ok()?) != key {
        return None;
    }
    let (w, h, frames, n) = (u32_at(8)?, u32_at(12)?, u32_at(16)?, u32_at(20)?);
    if !(1..=16_384).contains(&w) || !(1..=16_384).contains(&h) || !(1..=MAX_FRAMES).contains(&frames) || n > MAX_TRACKS {
        return None;
    }
    let table = rest.get(24..)?.get(..n.checked_mul(8)?)?;
    let mut spans = Vec::with_capacity(n);
    let mut total = 0usize;
    for c in table.chunks_exact(8) {
        let start = u32::from_le_bytes(c[0..4].try_into().ok()?) as usize;
        let len = u32::from_le_bytes(c[4..8].try_into().ok()?) as usize;
        if len == 0 || start.checked_add(len)? > frames {
            return None;
        }
        total = total.checked_add(len)?;
        if total > MAX_POINTS {
            return None;
        }
        spans.push((start, len));
    }
    let body = rest.get(24 + n * 8..)?;
    if body.len() != total.checked_mul(16)? {
        return None;
    }
    let mut vals = body.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap_or([0; 8])));
    let mut tracks = Vec::with_capacity(n);
    for (start, len) in spans {
        let mut pts = Vec::with_capacity(len);
        for _ in 0..len {
            let (x, y) = (vals.next()?, vals.next()?);
            if !x.is_finite() || !y.is_finite() {
                return None;
            }
            pts.push(Vec2::new(x, y));
        }
        tracks.push(trajectories::Track { start, pts });
    }
    Some(Trajectories { w, h, frames, tracks })
}

/// Write `t` under a temporary name first, then rename: a crash never leaves a half file under
/// the real one.
fn store(dir: &Path, key: u64, t: &Trajectories) {
    let tmp = dir.join(format!(".subspace-{key:016x}.{}.tmp", std::process::id()));
    let done = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&tmp, encode(key, t))).and_then(|_| std::fs::rename(&tmp, file_for(dir, key)));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

fn trajectories_of(env: &dyn FxEnv, now: f64, detailed: bool) -> Option<(Arc<Trajectories>, f64)> {
    trajectories_in(env, now, detailed, super::temporal::analysis_cache_dir().as_deref())
}

/// The clip's trajectories: from memory, then from the analysis folder `dir`, and only then
/// analysed (and stored in both).
pub(crate) fn trajectories_in(env: &dyn FxEnv, now: f64, detailed: bool, dir: Option<&Path>) -> Option<(Arc<Trajectories>, f64)> {
    let fps = env.frame_rate().max(1.0);
    let key = [0x5355_4253u64, env.clip_key(), detailed as u64].into_iter().fold(0xcbf2_9ce4_8422_2325, mix);
    if let Some(t) = traj_cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
        return Some((t, fps));
    }
    let n = ((env.clip_seconds() * fps).round() as usize).clamp(1, 20_000);
    let remember = |tr: Arc<Trajectories>| {
        if let Ok(mut c) = traj_cache().lock() {
            if c.len() > 16 {
                c.clear();
            }
            c.insert(key, tr.clone());
        }
        (tr, fps)
    };
    let on_disk = dir.zip(env.media_key()).map(|(d, m)| (d, disk_key(m, n, fps, detailed)));
    if let Some((d, k)) = on_disk
        && let Some(t) = std::fs::read(file_for(d, k)).ok().and_then(|b| decode(k, &b))
        && t.frames == n
    {
        return Some(remember(Arc::new(t)));
    }
    let src_w = env.source_size().0.max(1) as f32;
    let scale = ((if detailed { 960.0 } else { 480.0 }) / src_w).min(1.0);
    super::temporal::analysis_begin(n);
    // the pool threads carry the job's cancel flag and hints, so a stop is seen between frames
    let ctx = cfa4_media::cancel::Context::current();
    let frames: Vec<Option<Prepared>> = (0..n)
        .into_par_iter()
        .map(|k| {
            ctx.clone().run(|| {
                if cfa4_media::cancel::cancelled() {
                    return None;
                }
                let f = env.source_frame(k as f64 / fps - now, scale).map(|f| Prepared::new(gray_of(&f)));
                super::temporal::analysis_tick();
                f
            })
        })
        .collect();
    let tr = Arc::new(trajectories::analyse(&frames, &|| cfa4_media::cancel::cancelled())?);
    // a clip with frames that failed to decode stays in memory only: it may analyse fully later
    if let Some((d, k)) = on_disk
        && frames.iter().all(Option::is_some)
    {
        store(d, k, &tr);
    }
    Some(remember(tr))
}

/// Rolling Shutter Repair: how far each horizontal band moves beyond the clip's global motion
/// (the same measurement as the Perspective method's, from the tracks), added up over the clip,
/// and the trajectories with those offsets taken out, as a global shutter would have seen them.
fn repaired(tr: &Trajectories) -> (Trajectories, Vec<[Vec2; BANDS]>) {
    let (w, h) = (tr.w as f64, tr.h as f64);
    let mut offsets = vec![[Vec2::ZERO; BANDS]; tr.frames];
    for k in 1..tr.frames {
        let (mut src, mut dst) = (Vec::new(), Vec::new());
        for t in &tr.tracks {
            if let (Some(a), Some(b)) = (t.at(k - 1), t.at(k)) {
                src.push(a);
                dst.push(b);
            }
        }
        let r = if src.len() >= 8 {
            let step = perspective::fit_step(&src, &dst, w, h);
            perspective::band_residuals(&step, &src, &dst, h)
        } else {
            [Vec2::ZERO; BANDS]
        };
        for b in 0..BANDS {
            offsets[k][b] = offsets[k - 1][b] + r[b];
        }
    }
    let tracks = tr
        .tracks
        .iter()
        .map(|t| Track {
            start: t.start,
            pts: t.pts.iter().enumerate().map(|(i, p)| offsets.get(t.start + i).map_or(*p, |o| *p - perspective::offset_at(o, p.y / h))).collect(),
        })
        .collect();
    (Trajectories { w: tr.w, h: tr.h, frames: tr.frames, tracks }, offsets)
}

/// The 3-D Camera method's settings (`None`: the Subspace Warp itself).
#[derive(Clone, Copy)]
struct Camera3d {
    fov: f64,
    detailed: bool,
}

#[allow(clippy::too_many_arguments)]
fn plan(
    env: &dyn FxEnv,
    tr: &Trajectories,
    detailed: bool,
    smooth_frames: f64,
    no_motion: bool,
    max_scale: f64,
    rolling: bool,
    three_d: Option<Camera3d>,
) -> Option<Arc<Plan>> {
    let key = [
        0x5355_504Cu64,
        env.clip_key(),
        detailed as u64,
        smooth_frames.to_bits(),
        no_motion as u64,
        max_scale.to_bits(),
        rolling as u64,
        three_d.map_or(0, |c| c.fov.to_bits() ^ 1),
    ]
    .into_iter()
    .fold(0xcbf2_9ce4_8422_2325, mix);
    if let Some(p) = plan_cache().lock().ok().and_then(|c| c.get(&key).cloned()) {
        record_fallback(p.fallback);
        return Some(p);
    }
    let (repaired_tr, band_offsets) = if rolling { repaired(tr) } else { (Trajectories::default(), Vec::new()) };
    let tr = if rolling { &repaired_tr } else { tr };
    let window = if no_motion { tr.frames.min(90) } else { ((smooth_frames * 6.0).round() as usize).clamp(16, 90) };
    let sigma = if no_motion { window as f64 } else { smooth_frames.clamp(1.0, window as f64 / 3.0) };
    let mut fallback = None;
    let mut smoothed: Option<Smoothed> = None;
    if let Some(c) = three_d {
        let dir = super::temporal::analysis_cache_dir();
        let path = camera_path_in(env, tr, c.fov, c.detailed, rolling, dir.as_deref())?;
        let sm = camera_smooth::smooth(&path, sigma, no_motion);
        match camera_warp::target_pairs(tr, &path, &sm, c.fov) {
            Outcome::Pairs(p) => smoothed = Some(p),
            Outcome::Fallback(r) => fallback = Some(r),
        }
    }
    let smoothed: Smoothed = smoothed
        .unwrap_or_else(|| subspace::smooth(tr, &Params { window, rank: 6, sigma }).unwrap_or_else(|| Smoothed { frames: vec![Vec::new(); tr.frames] }));
    let (aw, ah) = (tr.w as f64, tr.h as f64);
    let meshes: Vec<Mesh> = smoothed.frames.par_iter().map(|pairs| fit_mesh(pairs, aw, ah)).collect();
    let worst = |max: f64| meshes.par_iter().map(|m| cover_scale(m, max)).reduce(|| 1.0, f64::max);
    let p = Arc::new(Plan { cover_crop: worst(4.0), cover_auto: worst(max_scale), meshes, band_offsets, fallback });
    record_fallback(p.fallback);
    if let Ok(mut c) = plan_cache().lock() {
        if c.len() > 64 {
            c.clear();
        }
        c.insert(key, p.clone());
    }
    Some(p)
}

// ---- the 3-D camera path on disk ------------------------------------------------------------

/// Bump when the camera-path estimate changes (`camera_path`, `epipolar`): old files stop matching.
const CAMERA_VERSION: u64 = 1;
const CAMERA_MAGIC: &[u8; 8] = b"CFA4CAM1";

type CameraCache = Mutex<HashMap<u64, Arc<CameraPath>>>;
fn camera_cache() -> &'static CameraCache {
    static C: OnceLock<CameraCache> = OnceLock::new();
    C.get_or_init(Default::default)
}

/// Why the last 3-D Camera plan fell back to the Subspace Warp: 0 none, 1 low parallax, 2 no pose.
static LAST_FALLBACK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn record_fallback(r: Option<Reason>) {
    let v = match r {
        None => 0,
        Some(Reason::LowParallax) => 1,
        Some(Reason::NoPose) => 2,
    };
    LAST_FALLBACK.store(v, std::sync::atomic::Ordering::Relaxed);
}

/// `Some("lowParallax" | "noPose")` when the latest 3-D Camera plan used the Subspace Warp instead.
pub fn camera_fallback() -> Option<&'static str> {
    match LAST_FALLBACK.load(std::sync::atomic::Ordering::Relaxed) {
        1 => Some("lowParallax"),
        2 => Some("noPose"),
        _ => None,
    }
}

fn camera_disk_key(media: u64, n: usize, fps: f64, detailed: bool, rolling: bool, fov: f64) -> u64 {
    [
        0x5355_4243u64,
        ANALYSIS_VERSION,
        CAMERA_VERSION,
        media,
        n as u64,
        fps.to_bits(),
        detailed as u64,
        rolling as u64,
        fov.to_bits(),
        trajectories::TARGET_POINTS as u64,
    ]
    .into_iter()
    .fold(0xcbf2_9ce4_8422_2325, mix)
}

fn camera_file_for(dir: &Path, key: u64) -> PathBuf {
    dir.join(format!("stabilizer-camera-{key:016x}.bin"))
}

pub(super) fn encode_camera(key: u64, p: &CameraPath) -> Vec<u8> {
    let n = p.rotations.len();
    let mut b = Vec::with_capacity(20 + n * (72 + 24) + p.steps.len() * 18);
    b.extend_from_slice(CAMERA_MAGIC);
    b.extend_from_slice(&key.to_le_bytes());
    b.extend_from_slice(&(n as u32).to_le_bytes());
    for r in &p.rotations {
        for v in r.iter().flatten() {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    for c in &p.centers {
        for v in c {
            b.extend_from_slice(&v.to_le_bytes());
        }
    }
    for s in &p.steps {
        b.push(s.ok as u8);
        b.push(s.low_parallax as u8);
        b.extend_from_slice(&(s.inliers as u32).to_le_bytes());
        b.extend_from_slice(&s.scale.to_le_bytes());
    }
    b
}

/// A stored camera path, or `None` for anything that is not exactly what [`encode_camera`] wrote
/// for `key` (wrong magic or key, a size that does not add up, a non-finite number).
pub(super) fn decode_camera(key: u64, b: &[u8]) -> Option<CameraPath> {
    let (magic, rest) = b.split_at_checked(8)?;
    if magic != CAMERA_MAGIC || u64::from_le_bytes(rest.get(0..8)?.try_into().ok()?) != key {
        return None;
    }
    let n = u32::from_le_bytes(rest.get(8..12)?.try_into().ok()?) as usize;
    if !(2..=MAX_FRAMES).contains(&n) {
        return None;
    }
    let body = rest.get(12..)?;
    let per_step = 14usize;
    if body.len() != n.checked_mul(96)?.checked_add((n - 1).checked_mul(per_step)?)? {
        return None;
    }
    let f = |o: usize| -> Option<f64> {
        let v = f64::from_le_bytes(body.get(o..o.checked_add(8)?)?.try_into().ok()?);
        v.is_finite().then_some(v)
    };
    let mut rotations: Vec<M3> = Vec::with_capacity(n);
    for i in 0..n {
        let mut r = [[0.0; 3]; 3];
        for (j, v) in r.iter_mut().flatten().enumerate() {
            *v = f(i * 72 + j * 8)?;
        }
        rotations.push(r);
    }
    let mut centers = Vec::with_capacity(n);
    for i in 0..n {
        let mut c = [0.0; 3];
        for (j, v) in c.iter_mut().enumerate() {
            *v = f(n * 72 + i * 24 + j * 8)?;
        }
        centers.push(c);
    }
    let base = n * 96;
    let mut steps = Vec::with_capacity(n - 1);
    for i in 0..n - 1 {
        let o = base + i * per_step;
        let (ok, low) = (*body.get(o)?, *body.get(o + 1)?);
        if ok > 1 || low > 1 {
            return None;
        }
        let inliers = u32::from_le_bytes(body.get(o + 2..o + 6)?.try_into().ok()?) as usize;
        steps.push(Step { ok: ok == 1, low_parallax: low == 1, inliers, scale: f(o + 6)? });
    }
    Some(CameraPath { rotations, centers, steps })
}

fn store_camera(dir: &Path, key: u64, p: &CameraPath) {
    let tmp = dir.join(format!(".stabilizer-camera-{key:016x}.{}.tmp", std::process::id()));
    let done =
        std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&tmp, encode_camera(key, p))).and_then(|_| std::fs::rename(&tmp, camera_file_for(dir, key)));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
}

/// The clip's camera path: from memory, then from the analysis folder `dir`, and only then
/// estimated from the trajectories `tr` (and stored in both). `None` when the estimate was stopped.
pub(crate) fn camera_path_in(env: &dyn FxEnv, tr: &Trajectories, fov: f64, detailed: bool, rolling: bool, dir: Option<&Path>) -> Option<Arc<CameraPath>> {
    let fps = env.frame_rate().max(1.0);
    let mem_key =
        [0x5355_4244u64, env.clip_key(), detailed as u64, rolling as u64, fov.to_bits(), tr.frames as u64].into_iter().fold(0xcbf2_9ce4_8422_2325, mix);
    if let Some(p) = camera_cache().lock().ok().and_then(|c| c.get(&mem_key).cloned()) {
        return Some(p);
    }
    let on_disk = dir.zip(env.media_key()).map(|(d, m)| (d, camera_disk_key(m, tr.frames, fps, detailed, rolling, fov)));
    let remember = |p: Arc<CameraPath>| {
        if let Ok(mut c) = camera_cache().lock() {
            if c.len() > 16 {
                c.clear();
            }
            c.insert(mem_key, p.clone());
        }
        p
    };
    if let Some((d, k)) = on_disk
        && let Some(p) = std::fs::read(camera_file_for(d, k)).ok().and_then(|b| decode_camera(k, &b))
        && p.rotations.len() == tr.frames
    {
        return Some(remember(Arc::new(p)));
    }
    let p = Arc::new(camera_path::estimate(tr, fov, &|| cfa4_media::cancel::cancelled())?);
    if let Some((d, k)) = on_disk {
        store_camera(d, k, &p);
    }
    Some(remember(p))
}

/// Warp Stabilizer with Method = Subspace Warp: see the module docs. Leaves the image unchanged
/// without an environment or when the clip can't be analysed.
pub fn warp_stabilizer(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    run(img, e, cx, false);
}

/// Warp Stabilizer with Method = 3-D Camera: the same mesh warp, with the smoothing done on a 3-D
/// camera path ([`crate::camera_path`]); the Subspace Warp's own smoothing where the clip has no
/// usable parallax (see [`camera_fallback`]).
pub fn warp_stabilizer_3d(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>) {
    run(img, e, cx, true);
}

fn run(img: &mut Image, e: &EffectInstance, cx: &FxCtx<'_>, three_d: bool) {
    let Some(env) = cx.env else { return };
    let detailed = bv(e, "detailed");
    let Some((tr, fps)) = trajectories_of(env, cx.seconds, detailed) else { return };
    let k = ((cx.seconds * fps).round().max(0.0) as usize).min(tr.frames - 1);
    let smooth = fv(e, "smoothness", cx) as f64 / 100.0 * fps;
    let crop_less = fv(e, "crop_less", cx) as f64 / 100.0;
    let max_scale = (fv(e, "max_scale", cx) as f64 / 100.0).max(1.0);
    let camera = three_d.then(|| Camera3d { fov: (fv(e, "fov", cx) as f64).clamp(10.0, 150.0), detailed });
    let Some(plan) = plan(env, &tr, detailed, smooth * (0.5 + crop_less), chv(e, "result") == 1, max_scale, bv(e, "rolling_shutter"), camera) else { return };
    let framing = chv(e, "framing");
    let safe = 1.0 + fv(e, "action_safe", cx) as f64 / 100.0;
    let extra = fv(e, "additional_scale", cx) as f64 / 100.0;
    let zoom = match framing {
        2 => plan.cover_auto * safe,
        _ => 1.0,
    } * extra;
    let s = img.w as f64 / tr.w as f64;
    let (lw, lh) = (img.w as f64, img.h as f64);
    let mesh = &plan.meshes[k];
    // Rolling Shutter Repair: every row back to where the global motion puts it, then the mesh
    let src = match plan.band_offsets.get(k) {
        Some(offsets) => perspective::undo_row_offsets(img, offsets, s),
        None => img.clone(),
    };
    *img = warp(&src, mesh, s, zoom);
    match framing {
        1 => {
            let (mx, my) = (lw * (1.0 - 1.0 / plan.cover_crop) / 2.0, lh * (1.0 - 1.0 / plan.cover_crop) / 2.0);
            crate::effects::crop(img, (mx / lw) as f32, (my / lh) as f32, (mx / lw) as f32, (my / lh) as f32, 0.0);
        }
        3 => {
            let (cx0, cy0) = (mesh.w / 2.0, mesh.h / 2.0);
            let w = img.w;
            img.px.par_chunks_mut(w * 4).enumerate().for_each(|(y, row)| {
                for x in 0..w {
                    let p = &mut row[x * 4..x * 4 + 4];
                    if p[3] < 0.999 {
                        let a = Vec2::new((x as f64 + 0.5) / s, (y as f64 + 0.5) / s);
                        let q = mesh.eval(Vec2::new(cx0 + (a.x - cx0) / zoom, cy0 + (a.y - cy0) / zoom));
                        let mut b = src.sample_bilinear_clamped((q.x * s) as f32, (q.y * s) as f32);
                        over(&mut b, [p[0], p[1], p[2], p[3]]);
                        p.copy_from_slice(&b);
                    }
                }
            });
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid_pairs(f: impl Fn(Vec2) -> Vec2) -> Vec<(Vec2, Vec2)> {
        (0..120).map(|i| Vec2::new(((i * 37) % 190) as f64 + 5.0, ((i * 61) % 120) as f64 + 4.0)).map(|d| (f(d), d)).collect()
    }

    #[test]
    fn mesh_without_motion_is_the_identity_and_a_shift_is_a_shift() {
        let id = fit_mesh(&grid_pairs(|d| d), 200.0, 128.0);
        for (a, b) in id.nodes.iter().zip(&Mesh::identity(200.0, 128.0).nodes) {
            assert!((*a - *b).length() < 1e-3, "{a:?} {b:?}");
        }
        let shift = fit_mesh(&grid_pairs(|d| Vec2::new(d.x + 6.0, d.y - 3.0)), 200.0, 128.0);
        assert!((shift.eval(Vec2::new(100.0, 64.0)) - Vec2::new(106.0, 61.0)).length() < 1e-3);
        assert_eq!(fit_mesh(&[], 200.0, 128.0), Mesh::identity(200.0, 128.0));
    }

    #[test]
    fn mesh_follows_a_depth_dependent_field_better_than_one_affine() {
        // the left half moves 8 px, the right half 2 px (parallax)
        let f = |d: Vec2| Vec2::new(d.x + if d.x < 100.0 { 8.0 } else { 2.0 }, d.y);
        let pairs: Vec<(Vec2, Vec2)> = (0..400).map(|i| Vec2::new(((i * 37) % 196) as f64 + 2.0, ((i * 61) % 124) as f64 + 2.0)).map(|d| (f(d), d)).collect();
        let mesh = fit_mesh(&pairs, 200.0, 128.0);
        let err = |p: Vec2| (mesh.eval(p) - f(p)).length();
        assert!(err(Vec2::new(30.0, 60.0)) < 2.0 && err(Vec2::new(170.0, 60.0)) < 2.0, "{} {}", err(Vec2::new(30.0, 60.0)), err(Vec2::new(170.0, 60.0)));
    }

    #[test]
    fn cover_scale_grows_with_the_shift_and_warp_moves_the_picture() {
        let id = Mesh::identity(64.0, 48.0);
        assert_eq!(cover_scale(&id, 3.0), 1.0);
        let far = Mesh { nodes: Mesh::identity(64.0, 48.0).nodes.iter().map(|n| Vec2::new(n.x + 30.0, n.y)).collect(), ..id.clone() };
        assert_eq!(cover_scale(&far, 3.0), 3.0);
        let near = Mesh { nodes: id.nodes.iter().map(|n| Vec2::new(n.x + 3.0, n.y)).collect(), ..id.clone() };
        let z = cover_scale(&near, 3.0);
        assert!(z > 1.0 && z < 1.5, "{z}");
        // warp: a mesh shifting the source by +4 px moves the picture 4 px left
        let mut img = Image::new(64, 48);
        for y in 0..48 {
            for x in 0..64 {
                img.px[(y * 64 + x) * 4..(y * 64 + x) * 4 + 4].copy_from_slice(&[x as f32 / 64.0, 0.0, 0.0, 1.0]);
            }
        }
        let out = warp(&img, &Mesh { nodes: id.nodes.iter().map(|n| Vec2::new(n.x + 4.0, n.y)).collect(), ..id }, 1.0, 1.0);
        assert!((out.get(20, 10)[0] - 24.0 / 64.0).abs() < 1e-4);
        assert_eq!(out.get(62, 10)[3], 0.0);
    }
}
