//! 3D asset readers (plan CFA4-OPENUSD-3D-001, phase U1).
//!
//! glTF 2.0 (`.gltf`, `.glb`), Wavefront OBJ and STL are read into a [`Scene3d`]: hierarchy, local
//! transforms, cameras, mesh statistics and bounds, animation clips, material count. Everything the
//! reader does not carry over is listed in [`Scene3d::unsupported`] (no silent loss, U1-A1). The
//! reader never touches the network and never panics on hostile input (U1-A2): every size is checked,
//! recursion is replaced by bounded loops, and allocation follows [`Limits`].
//!
//! The project stores a reference (path + SHA-256) to the file and to each dependency, not the
//! content (U1-A4); [`read_file`] computes those hashes.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod animation;
mod deps;
mod export;
mod geometry;
mod gltf;
mod humanoid;
mod obj;
mod pose;
mod rig;
mod stl;
mod validate;

#[cfg(test)]
mod humanoid_tests;
#[cfg(test)]
mod pose_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod validate_tests;

pub use animation::{AnimationTracks, Interpolation, NodeTrack, TrackPath, compose, decompose, mat_mul, transform_point, world_matrices};
pub use deps::{hash_file, resolve_dependencies};
pub use export::{ExportFormat, ExportOptions, ExportPlan, LossItem, plan_export, write_export};
pub use geometry::{MeshGeometry, SceneGeometry, parse_geometry, read_geometry_file};
pub use humanoid::{HUMANOID_BONES, HUMANOID_NOTE, Humanoid, validate_humanoid};
pub use pose::{Pose, PoseAsset, PosedMesh};
pub use rig::{MAX_JOINTS, MAX_MORPH_TARGETS};
pub use validate::{Finding, Joint, RULESET_VERSION, Report, RuleResult, Status, Validation, validate_file};

use serde::{Deserialize, Serialize};
use std::path::Path;

/// Version of this importer; stored in the project so a newer importer can be detected.
pub const IMPORTER_VERSION: u32 = 2;

/// Resource limits for one read. Hostile files hit these and fail with [`Error::TooLarge`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Largest file (and largest dependency hashed) in bytes.
    pub max_bytes: u64,
    /// Most nodes, meshes, cameras, animations and dependencies each.
    pub max_items: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_bytes: 512 * 1024 * 1024, max_items: 100_000 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Format {
    Gltf,
    Glb,
    Obj,
    Stl,
    /// OpenUSD (`.usd`, `.usda`, `.usdc`, `.usdz`): read only by the separate USD worker (U2), never in this process.
    Usd,
}

impl Format {
    /// The format an extension names (case-insensitive), if supported.
    pub fn from_extension(ext: &str) -> Option<Format> {
        match ext.to_ascii_lowercase().as_str() {
            "gltf" => Some(Format::Gltf),
            "glb" => Some(Format::Glb),
            "obj" => Some(Format::Obj),
            "stl" => Some(Format::Stl),
            "usd" | "usda" | "usdc" | "usdz" => Some(Format::Usd),
            _ => None,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("unsupported file type: {0}")]
    UnsupportedType(String),
    #[error("cannot read {path}: {msg}")]
    Io { path: String, msg: String },
    #[error("{what} exceeds the limit ({limit})")]
    TooLarge { what: &'static str, limit: u64 },
    #[error("invalid {format:?} file: {msg}")]
    Invalid { format: Format, msg: String },
}

pub(crate) fn invalid(format: Format, msg: impl Into<String>) -> Error {
    Error::Invalid { format, msg: msg.into() }
}

/// One node of the hierarchy. `matrix` is the local transform, column-major 4×4.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    pub matrix: [f64; 16],
    pub mesh: Option<usize>,
    pub camera: Option<usize>,
}

pub const IDENTITY: [f64; 16] = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MeshInfo {
    pub name: String,
    pub vertices: u64,
    pub triangles: u64,
    /// Axis-aligned bounds `(min, max)` when known.
    pub bounds: Option<([f64; 3], [f64; 3])>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Projection {
    Perspective { yfov: f64, aspect: Option<f64>, znear: f64, zfar: Option<f64> },
    Orthographic { xmag: f64, ymag: f64, znear: f64, zfar: f64 },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub name: String,
    pub projection: Projection,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationInfo {
    pub name: String,
    pub channels: usize,
    /// Length in seconds (largest keyframe time), 0 when unknown.
    pub duration_secs: f64,
}

/// A file the asset needs (glTF `.bin` and images, OBJ `.mtl`). `sha256` is `None` until hashed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Dependency {
    /// Relative URI as written in the asset.
    pub uri: String,
    pub sha256: Option<String>,
    /// True when the file could not be found next to the asset.
    pub missing: bool,
}

/// Something the reader did not carry over. `code` is stable, `detail` is for people.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unsupported {
    pub code: String,
    pub detail: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene3d {
    pub format: Format,
    pub nodes: Vec<Node>,
    pub meshes: Vec<MeshInfo>,
    pub cameras: Vec<Camera>,
    pub animations: Vec<AnimationInfo>,
    pub materials: usize,
    pub dependencies: Vec<Dependency>,
    pub unsupported: Vec<Unsupported>,
    /// The source's copyright text (glTF `asset.copyright`), kept on export.
    #[serde(default)]
    pub copyright: Option<String>,
}

impl Scene3d {
    /// The world matrix of node `i`, column-major 4×4.
    pub fn world_matrix(&self, i: usize) -> [f64; 16] {
        export::world(&self.nodes, i)
    }

    pub(crate) fn new(format: Format) -> Self {
        Self {
            format,
            nodes: Vec::new(),
            meshes: Vec::new(),
            cameras: Vec::new(),
            animations: Vec::new(),
            materials: 0,
            dependencies: Vec::new(),
            unsupported: Vec::new(),
            copyright: None,
        }
    }

    pub(crate) fn unsupported(&mut self, code: &str, detail: impl Into<String>) {
        if !self.unsupported.iter().any(|u| u.code == code) {
            self.unsupported.push(Unsupported { code: code.to_string(), detail: detail.into() });
        }
    }

    /// Total triangle count over all meshes.
    pub fn triangle_count(&self) -> u64 {
        self.meshes.iter().fold(0u64, |a, m| a.saturating_add(m.triangles))
    }
}

/// Parse an asset from memory. Dependencies are listed by URI only; use [`read_file`] to hash them.
pub fn parse(bytes: &[u8], format: Format, limits: &Limits) -> Result<Scene3d, Error> {
    if bytes.len() as u64 > limits.max_bytes {
        return Err(Error::TooLarge { what: "file", limit: limits.max_bytes });
    }
    match format {
        Format::Gltf | Format::Glb => gltf::parse(bytes, format, limits, None).map(|r| r.0),
        Format::Obj => obj::parse(bytes, limits, false).map(|r| r.0),
        Format::Stl => stl::parse(bytes, limits, false).map(|r| r.0),
        Format::Usd => Err(invalid(format, "USD files are read by the USD worker, not in this process")),
    }
}

/// Finish a scene a worker read: hash the main file and every dependency (the worker never hashes), the same
/// result as [`read_file`] gives for the in-process formats. Returns the main file's SHA-256.
///
/// # Errors
/// [`Error::Io`] when the file cannot be read, [`Error::TooLarge`] past `limits.max_bytes`.
pub fn finish_external(scene: &mut Scene3d, path: &Path, limits: &Limits) -> Result<String, Error> {
    let hash = hash_file(path, limits.max_bytes).ok_or_else(|| Error::Io { path: path.display().to_string(), msg: "cannot read or too large".into() })?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    resolve_dependencies(scene, dir, limits);
    Ok(hash)
}

/// Read, parse and hash an asset on disk: the main file's SHA-256 and every dependency's.
pub fn read_file(path: &Path, limits: &Limits) -> Result<(Scene3d, String), Error> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let format = Format::from_extension(ext).ok_or_else(|| Error::UnsupportedType(ext.to_string()))?;
    let io = |e: std::io::Error| Error::Io { path: path.display().to_string(), msg: e.to_string() };
    if format == Format::Usd {
        return Err(invalid(format, "USD files are read by the USD worker, not in this process"));
    }
    let len = std::fs::metadata(path).map_err(io)?.len();
    if len > limits.max_bytes {
        return Err(Error::TooLarge { what: "file", limit: limits.max_bytes });
    }
    let bytes = std::fs::read(path).map_err(io)?;
    let mut scene = parse(&bytes, format, limits)?;
    let hash = deps::sha256_hex(&bytes);
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    resolve_dependencies(&mut scene, dir, limits);
    Ok((scene, hash))
}
