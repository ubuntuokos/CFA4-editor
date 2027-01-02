//! AI patches of the Paint effect (CFA4-IMAGE-INTELLIGENCE-001 K5): the pixels a model computed,
//! read from a PNG in the patch folder that is named by its SHA-256, and laid over the picture
//! where that PNG is not transparent.
//!
//! The file is checked against its name every time it is read from disk; a missing or altered file
//! paints nothing (`paint.list` reports it).

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use cfa4_color::ColorPipeline;
use cfa4_media::still::Raster;
use cfa4_project::ItemId;
use cfa4_project::paint::{MAX_COORD, MAX_PATCH_SIDE, PaintPatch};
use rayon::prelude::*;
use sha2::{Digest, Sha256};

use crate::Image;
use crate::effects::FxCtx;

/// Largest patch file.
pub const MAX_PATCH_BYTES: u64 = 64 << 20;
/// Decoded patches kept in memory.
const MEMORY_LIMIT: usize = 256 << 20;

fn folder() -> &'static Mutex<Option<PathBuf>> {
    static DIR: OnceLock<Mutex<Option<PathBuf>>> = OnceLock::new();
    DIR.get_or_init(|| Mutex::new(None))
}

/// Where patch files are kept (`None`: no patch can be read).
pub fn set_patch_dir(dir: Option<PathBuf>) {
    if let Ok(mut d) = folder().lock() {
        *d = dir;
    }
}

pub fn patch_dir() -> Option<PathBuf> {
    folder().lock().ok().and_then(|d| d.clone())
}

/// Lower-case hex SHA-256 of `bytes`, the name of a patch file.
pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The file of patch `sha256` in `dir`; `None` unless it is a well-formed hash.
pub fn file_of(dir: &Path, sha256: &str) -> Option<PathBuf> {
    let ok = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    ok.then(|| dir.join(format!("{sha256}.png")))
}

/// The decoded patch, `None` when its file is missing, too large, altered or not a picture.
pub fn load(sha256: &str) -> Option<Arc<Raster>> {
    type Kept = Vec<(PathBuf, Arc<Raster>)>;
    static KEPT: OnceLock<Mutex<Kept>> = OnceLock::new();
    let path = file_of(&patch_dir()?, sha256)?;
    let kept = KEPT.get_or_init(|| Mutex::new(Vec::new()));
    // a deleted file is gone, also when it was read before
    if !path.is_file() {
        return None;
    }
    if let Some((_, r)) = kept.lock().ok()?.iter().find(|(p, _)| *p == path) {
        return Some(r.clone());
    }
    let mut bytes = Vec::new();
    std::fs::File::open(&path).ok()?.take(MAX_PATCH_BYTES + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > MAX_PATCH_BYTES || hash(&bytes) != sha256 {
        return None;
    }
    let raster = Arc::new(cfa4_media::still::decode_raster("patch.png", &bytes).ok()?);
    if raster.width == 0 || raster.height == 0 || raster.width > MAX_PATCH_SIDE || raster.height > MAX_PATCH_SIDE {
        return None;
    }
    let mut kept = kept.lock().ok()?;
    kept.insert(0, (path, raster.clone()));
    let mut total = 0usize;
    kept.retain(|(_, r)| {
        total = total.saturating_add(r.rgba.len());
        total <= MEMORY_LIMIT
    });
    Some(raster)
}

/// The patch in the sequence's working space, linear and premultiplied.
fn working(raster: &Raster, cx: &FxCtx<'_>) -> Image {
    let mut frame = cfa4_frame::VideoFrame::rgba8(raster.width, raster.height, raster.rgba.clone());
    frame.color = cfa4_color::ColorInfo::SRGB_FULL;
    match cx.project {
        Some(project) => {
            let pipe = cx.env.and_then(|e| e.color_pipeline()).unwrap_or(ColorPipeline { working: cx.working, wide_gamut: false, auto_tone_map: true });
            // no project item has this id, so no colour override applies
            crate::colorman::decode(project, ItemId(u64::MAX), &frame, 1, &pipe)
        }
        None => {
            let (w, h, px) = frame.to_linear_f32_decimated(1);
            Image { w, h, px }
        }
    }
}

/// Lay `p` over `img`. Returns whether any pixel changed.
pub(super) fn apply(img: &mut Image, p: &PaintPatch, opacity: f32, cx: &FxCtx<'_>, work: &mut u64) -> bool {
    let opacity = if opacity.is_finite() { opacity.clamp(0.0, 1.0) } else { 0.0 };
    let place = |v: f32| if v.is_finite() { v.clamp(-MAX_COORD, MAX_COORD) } else { 0.0 };
    let scale = cx.mask_scale;
    if opacity <= 0.0 {
        return false;
    }
    let Some(raster) = load(&p.sha256) else { return false };
    let (x, y) = (place(p.x), place(p.y));
    let clip = |v: f32, max: usize| if v > 0.0 { (v as usize).min(max) } else { 0 };
    let (x0, y0) = (clip((x * scale).floor(), img.w), clip((y * scale).floor(), img.h));
    let (x1, y1) = (clip(((x + raster.width as f32) * scale).ceil(), img.w), clip(((y + raster.height as f32) * scale).ceil(), img.h));
    let area = x1.saturating_sub(x0) as u64 * y1.saturating_sub(y0) as u64;
    if area == 0 || area > *work {
        return false;
    }
    *work -= area;
    let from = working(&raster, cx);
    let stride = img.w * 4;
    img.px
        .par_chunks_mut(stride)
        .enumerate()
        .skip(y0)
        .take(y1 - y0)
        .map(|(row, px)| {
            let mut changed = false;
            let fy = (row as f32 + 0.5) / scale - y;
            for (col, dst) in px.chunks_exact_mut(4).enumerate().skip(x0).take(x1 - x0) {
                let src = from.sample_bilinear((col as f32 + 0.5) / scale - x, fy);
                // outside the mask the picture stays as it is, bit for bit
                if src.iter().all(|v| *v == 0.0) {
                    continue;
                }
                let keep = 1.0 - src[3] * opacity;
                for (d, s) in dst.iter_mut().zip(src) {
                    *d = s * opacity + *d * keep;
                }
                changed = true;
            }
            changed
        })
        .reduce(|| false, |a, b| a | b)
}
