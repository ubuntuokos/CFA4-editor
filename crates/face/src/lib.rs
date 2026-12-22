//! Face detection for CFA4 (CFA4-CFA3-CREATIVE-001 0.4 §3, F2: face-framed Auto Reframe; gaps.md G12).
//!
//! The detector is YuNet (Shiqi Yu, `libfacedetection.train`, BSD-3-Clause): a small (about
//! 320 KB) face detector that takes a picture of any size (a multiple of 32 pixels on each side)
//! and returns face boxes with five landmarks. The model is **not** part of CFA4 and is never
//! committed or embedded: the user downloads it once, after the licence has been shown and
//! accepted (the owner's rule: CFA4 distributes applications, never models). It lives in the
//! model store next to the speech models (`<models dir>/yunet/`), pinned to a commit and checked
//! against its SHA-256 before every load. It runs on the CPU through `tract` (pure Rust).
//!
//! What is here:
//! - [`MODEL`]: the model record (source, licence, size, pinned file) the host shows before the
//!   download, and [`installed`].
//! - [`decode`] and [`nms`]: the model's raw outputs to face boxes (pure functions, tested
//!   without the model).
//! - [`Pick`] and [`pick`]: which face a reframe follows (the largest, the leftmost, the rightmost).
//! - `YuNet` (feature `yunet`): loading the model and detecting faces in an RGB picture.
//!
//! YuNet: <https://github.com/ShiqiYu/libfacedetection.train>, BSD-3-Clause, © 2022-2026 Shiqi Yu.
//! The decoding below follows the model's published output layout (per stride: class score,
//! objectness, box offsets in stride units, five landmark offsets); no code was copied.

use std::io::Read;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::Digest;

#[cfg(feature = "yunet")]
pub use infer::YuNet;

/// One file of the model.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct ModelFile {
    pub name: &'static str,
    pub url: &'static str,
    pub sha256: &'static str,
    pub size: u64,
}

/// The downloadable face model: what the host shows (size, source, licence) before the one-time
/// acceptance and the download.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct ModelInfo {
    pub id: &'static str,
    pub name: &'static str,
    pub description: &'static str,
    pub license: &'static str,
    pub license_url: &'static str,
    pub author: &'static str,
    pub source: &'static str,
    pub files: &'static [ModelFile],
}

impl ModelInfo {
    pub fn size(&self) -> u64 {
        self.files.iter().map(|f| f.size).sum()
    }
}

const FILE: ModelFile = ModelFile {
    name: "yunet_n_dynamic.onnx",
    url: "https://raw.githubusercontent.com/ShiqiYu/libfacedetection.train/dca340aa082c71081a68d17db8e58b33a58a914b/onnx/yunet_n_dynamic.onnx",
    sha256: "104ee26c71d5c270ce79a6b3dced91c91013260d29a6bf18f9296c5b8c4c2b12",
    size: 322_906,
};

static FILES: [ModelFile; 1] = [FILE];

/// The YuNet model record.
pub static MODEL: ModelInfo = ModelInfo {
    id: "yunet",
    name: "YuNet face detector (yunet_n, any picture size)",
    description: "Finds faces in a frame, so Auto Reframe can keep a face in the picture.",
    license: "BSD-3-Clause (libfacedetection.train, model and code)",
    license_url: "https://github.com/ShiqiYu/libfacedetection.train/blob/dca340aa082c71081a68d17db8e58b33a58a914b/LICENSE",
    author: "Shiqi Yu",
    source: "https://github.com/ShiqiYu/libfacedetection.train",
    files: &FILES,
};

/// Errors of loading the model or running it.
#[derive(Debug, thiserror::Error)]
pub enum FaceError {
    #[error("the face model `{0}` is not downloaded")]
    NotInstalled(String),
    #[error("face model: {0}")]
    Model(String),
    #[error("bad picture: {0}")]
    Input(String),
}

/// Where the model's files are kept in the model store.
pub fn model_dir(models_dir: &Path) -> PathBuf {
    models_dir.join(MODEL.id)
}

/// The model is downloaded and its file matches the pinned size and SHA-256.
pub fn installed(models_dir: &Path) -> bool {
    let dir = model_dir(models_dir);
    MODEL.files.iter().all(|f| file_ok(&dir.join(f.name), f))
}

fn file_ok(path: &Path, f: &ModelFile) -> bool {
    let Ok(meta) = std::fs::metadata(path) else { return false };
    if meta.len() != f.size {
        return false;
    }
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let mut h = sha2::Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => h.update(buf.get(..n).unwrap_or_default()),
            Err(_) => return false,
        }
    }
    let hex: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    hex == f.sha256
}

/// A detected face, in pixels of the picture it was found in.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Face {
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// Confidence 0..1.
    pub score: f32,
    /// Right eye, left eye, nose tip, right and left mouth corner.
    pub landmarks: [[f32; 2]; 5],
}

impl Face {
    /// The box's centre.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h / 2.0)
    }

    pub fn area(&self) -> f32 {
        self.w.max(0.0) * self.h.max(0.0)
    }

    fn iou(&self, o: &Face) -> f32 {
        let x0 = self.x.max(o.x);
        let y0 = self.y.max(o.y);
        let x1 = (self.x + self.w).min(o.x + o.w);
        let y1 = (self.y + self.h).min(o.y + o.h);
        let inter = (x1 - x0).max(0.0) * (y1 - y0).max(0.0);
        let union = self.area() + o.area() - inter;
        if union > 0.0 { inter / union } else { 0.0 }
    }
}

/// The strides of the model's three output levels.
pub const STRIDES: [usize; 3] = [8, 16, 32];
/// The picture's sides must be a multiple of this (the coarsest stride).
pub const ALIGN: usize = 32;
/// Faces below this confidence are dropped.
pub const SCORE_THRESHOLD: f32 = 0.6;
/// Overlapping boxes above this intersection over union count as one face.
pub const NMS_IOU: f32 = 0.3;
/// At most this many faces are kept from one picture (hostile pictures stay bounded).
pub const MAX_FACES: usize = 64;

/// One output level of the model: per cell (row-major over `cols × rows` cells), the class score,
/// the objectness, four box values and ten landmark values.
pub struct Level<'a> {
    pub stride: usize,
    pub cols: usize,
    pub rows: usize,
    pub cls: &'a [f32],
    pub obj: &'a [f32],
    pub bbox: &'a [f32],
    pub kps: &'a [f32],
}

/// The raw outputs to face boxes above `threshold`, before [`nms`]. A level whose arrays are
/// shorter than its cells say is read only as far as it goes; non-finite values are skipped.
pub fn decode(levels: &[Level<'_>], threshold: f32) -> Vec<Face> {
    let mut out = Vec::new();
    for l in levels {
        let s = l.stride as f32;
        let cells = l.cols.saturating_mul(l.rows);
        for i in 0..cells {
            let (Some(&c), Some(&o)) = (l.cls.get(i), l.obj.get(i)) else { break };
            let score = (c.clamp(0.0, 1.0) * o.clamp(0.0, 1.0)).sqrt();
            if !score.is_finite() || score < threshold {
                continue;
            }
            let (Some(b), Some(k)) = (l.bbox.get(i * 4..i * 4 + 4), l.kps.get(i * 10..i * 10 + 10)) else { break };
            let (col, row) = ((i % l.cols.max(1)) as f32, (i / l.cols.max(1)) as f32);
            let cx = (col + b[0]) * s;
            let cy = (row + b[1]) * s;
            // the exponent is bounded so a hostile value gives a big box, not infinity
            let w = b[2].clamp(-20.0, 20.0).exp() * s;
            let h = b[3].clamp(-20.0, 20.0).exp() * s;
            let mut landmarks = [[0.0f32; 2]; 5];
            for (n, lm) in landmarks.iter_mut().enumerate() {
                *lm = [(k[2 * n] + col) * s, (k[2 * n + 1] + row) * s];
            }
            let f = Face { x: cx - w / 2.0, y: cy - h / 2.0, w, h, score, landmarks };
            if [f.x, f.y, f.w, f.h].iter().all(|v| v.is_finite()) && landmarks.iter().flatten().all(|v| v.is_finite()) {
                out.push(f);
            }
        }
    }
    out
}

/// Greedy non-maximum suppression: the best box wins, boxes overlapping it by more than `iou` go;
/// at most [`MAX_FACES`] remain, best first.
pub fn nms(mut faces: Vec<Face>, iou: f32) -> Vec<Face> {
    faces.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut keep: Vec<Face> = Vec::new();
    for f in faces {
        if keep.len() >= MAX_FACES {
            break;
        }
        if keep.iter().all(|k| k.iou(&f) <= iou) {
            keep.push(f);
        }
    }
    keep
}

/// Which face a reframe follows when a frame has several.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pick {
    /// The biggest face (the main speaker of a single shot).
    Largest,
    /// The face furthest to the left (the left speaker of a two-shot).
    Leftmost,
    /// The face furthest to the right.
    Rightmost,
}

impl Pick {
    /// From the effect's choice index (0 largest, 1 leftmost, 2 rightmost; anything else largest).
    pub fn from_index(i: u32) -> Self {
        match i {
            1 => Pick::Leftmost,
            2 => Pick::Rightmost,
            _ => Pick::Largest,
        }
    }
}

/// The face `how` asks for; `None` when there is none. Ties go to the higher score.
pub fn pick(faces: &[Face], how: Pick) -> Option<Face> {
    let key = |f: &Face| match how {
        Pick::Largest => f.area(),
        Pick::Leftmost => -f.center().0,
        Pick::Rightmost => f.center().0,
    };
    faces.iter().copied().max_by(|a, b| key(a).total_cmp(&key(b)).then(a.score.total_cmp(&b.score)))
}

/// The model's inference (feature `yunet`: tract).
#[cfg(feature = "yunet")]
mod infer {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::Mutex;

    use tract_onnx::prelude::*;

    use super::{ALIGN, FILE, Face, FaceError, Level, MODEL, NMS_IOU, SCORE_THRESHOLD, STRIDES, decode, installed, model_dir, nms};

    /// Largest picture side the detector takes (bounded work and memory for hostile sizes).
    pub const MAX_SIDE: usize = 4096;

    type Plan = std::sync::Arc<TypedSimplePlan>;

    /// A loaded YuNet model. Plans are made per picture size (the model takes any size) and kept.
    pub struct YuNet {
        proto: tract_onnx::pb::ModelProto,
        plans: Mutex<HashMap<(usize, usize), Plan>>,
    }

    fn err(e: impl std::fmt::Display) -> FaceError {
        FaceError::Model(format!("yunet: {e:#}"))
    }

    impl YuNet {
        /// Load the installed model from `models_dir`. Refuses a missing or modified file.
        pub fn load(models_dir: &Path) -> Result<Self, FaceError> {
            if !installed(models_dir) {
                return Err(FaceError::NotInstalled(MODEL.id.into()));
            }
            Self::from_file(&model_dir(models_dir).join(FILE.name))
        }

        /// Load a model file without the store's checks (tests with a model outside the store).
        pub fn from_file(path: &Path) -> Result<Self, FaceError> {
            let mut proto = tract_onnx::onnx().proto_model_for_path(path).map_err(err)?;
            // The export names its dynamic sides with symbols (`batch`, `height`, `width`) in the
            // value infos as well, which tract cannot unify with a concrete input size: the shapes
            // are worked out from the input alone.
            let g = proto.graph.as_mut().ok_or_else(|| err("the model has no graph"))?;
            g.value_info.clear();
            for o in &mut g.output {
                o.r#type = None;
            }
            if g.output.len() != 12 {
                return Err(err(format!("expected 12 outputs (cls, obj, bbox, kps at 3 strides), the model has {}", g.output.len())));
            }
            Ok(Self { proto, plans: Mutex::new(HashMap::new()) })
        }

        fn plan(&self, w: usize, h: usize) -> Result<Plan, FaceError> {
            if let Some(p) = self.plans.lock().ok().and_then(|m| m.get(&(w, h)).cloned()) {
                return Ok(p);
            }
            let plan = tract_onnx::onnx()
                .model_for_proto_model(&self.proto)
                .and_then(|m| m.with_input_fact(0, f32::fact([1, 3, h, w]).into()))
                .and_then(|m| m.into_optimized())
                .and_then(|m| m.into_runnable())
                .map_err(err)?;
            if let Ok(mut m) = self.plans.lock() {
                // a few sizes in use at a time; a session that keeps changing sizes starts over
                if m.len() > 8 {
                    m.clear();
                }
                m.insert((w, h), plan.clone());
            }
            Ok(plan)
        }

        /// Faces in a packed 8-bit RGB picture of `w × h` pixels, best first, in its pixels. The
        /// picture is padded to a multiple of 32 on the right and at the bottom.
        pub fn detect(&self, rgb: &[u8], w: usize, h: usize) -> Result<Vec<Face>, FaceError> {
            if w == 0 || h == 0 || w > MAX_SIDE || h > MAX_SIDE {
                return Err(FaceError::Input(format!("{w} × {h}: each side must be 1..{MAX_SIDE}")));
            }
            if rgb.len() != w * h * 3 {
                return Err(FaceError::Input(format!("{} bytes for {w} × {h} RGB", rgb.len())));
            }
            let pw = w.div_ceil(ALIGN) * ALIGN;
            let ph = h.div_ceil(ALIGN) * ALIGN;
            // the network reads BGR, 0..255, planar
            let mut input = vec![0f32; 3 * pw * ph];
            for y in 0..h {
                for x in 0..w {
                    let s = (y * w + x) * 3;
                    if let Some(px) = rgb.get(s..s + 3) {
                        for (c, v) in [px[2], px[1], px[0]].into_iter().enumerate() {
                            if let Some(d) = input.get_mut(c * pw * ph + y * pw + x) {
                                *d = f32::from(v);
                            }
                        }
                    }
                }
            }
            let t = Tensor::from_shape(&[1, 3, ph, pw], &input).map_err(err)?;
            let out = self.plan(pw, ph)?.run(tvec!(t.into())).map_err(err)?;
            let owned: Vec<Vec<f32>> =
                out.iter().map(|t| t.to_plain_array_view::<f32>().map(|a| a.iter().copied().collect()).map_err(err)).collect::<Result<_, _>>()?;
            let views: Vec<&[f32]> = owned.iter().map(Vec::as_slice).collect();
            let levels: Vec<Level<'_>> = STRIDES
                .iter()
                .enumerate()
                .map(|(i, &stride)| Level {
                    stride,
                    cols: pw / stride,
                    rows: ph / stride,
                    cls: views.get(i).copied().unwrap_or_default(),
                    obj: views.get(3 + i).copied().unwrap_or_default(),
                    bbox: views.get(6 + i).copied().unwrap_or_default(),
                    kps: views.get(9 + i).copied().unwrap_or_default(),
                })
                .collect();
            let faces = nms(decode(&levels, SCORE_THRESHOLD), NMS_IOU);
            // boxes found in the padding are cut back to the picture
            Ok(faces.into_iter().filter(|f| f.center().0 < w as f32 && f.center().1 < h as f32).collect())
        }
    }
}

#[cfg(test)]
mod tests;
