//! Geometry reading (plan CFA4-OPENUSD-3D-EXPORT-001, U3a): the triangles behind a [`Scene3d`],
//! for export. Positions and triangle indices only; normals, texture coordinates and colours are
//! not read, and the export report says so.

use crate::deps::sha256_hex;
use crate::{Error, Format, Limits, Scene3d, gltf, obj, stl};
use std::path::Path;

/// One mesh as a position list and a triangle list (three indices per triangle).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshGeometry {
    pub positions: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

/// A scene and the geometry of each of its meshes (`meshes[i]` belongs to `scene.meshes[i]`).
#[derive(Clone, Debug, PartialEq)]
pub struct SceneGeometry {
    pub scene: Scene3d,
    pub meshes: Vec<MeshGeometry>,
    /// The node channels of each animation (`animations[i]` belongs to `scene.animations[i]`); glTF only.
    pub animations: Vec<crate::AnimationTracks>,
}

/// Parse an asset from memory with its geometry. `base_dir` is where a glTF's external buffers
/// are taken from (none: only GLB chunks and data URIs work).
pub fn parse_geometry(bytes: &[u8], format: Format, base_dir: Option<&Path>, limits: &Limits) -> Result<SceneGeometry, Error> {
    if bytes.len() as u64 > limits.max_bytes {
        return Err(Error::TooLarge { what: "file", limit: limits.max_bytes });
    }
    let (scene, meshes, animations) = match format {
        Format::Gltf | Format::Glb => gltf::parse(bytes, format, limits, Some(base_dir))?,
        Format::Obj => obj::parse(bytes, limits, true).map(|(s, m)| (s, m, Vec::new()))?,
        Format::Stl => stl::parse(bytes, limits, true).map(|(s, m)| (s, m, Vec::new()))?,
        // The USD worker returns counts and bounds only, never geometry (U2): there is nothing to export from it.
        Format::Usd => return Err(crate::invalid(format, "USD geometry is not read in this process; export from a USD asset is not available")),
    };
    Ok(SceneGeometry { scene, meshes, animations })
}

/// Read an asset and its geometry from disk; also returns the main file's SHA-256.
pub fn read_geometry_file(path: &Path, limits: &Limits) -> Result<(SceneGeometry, String), Error> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let format = Format::from_extension(ext).ok_or_else(|| Error::UnsupportedType(ext.to_string()))?;
    let io = |e: std::io::Error| Error::Io { path: path.display().to_string(), msg: e.to_string() };
    if std::fs::metadata(path).map_err(io)?.len() > limits.max_bytes {
        return Err(Error::TooLarge { what: "file", limit: limits.max_bytes });
    }
    let bytes = std::fs::read(path).map_err(io)?;
    let dir = path.parent().unwrap_or_else(|| Path::new("."));
    let mut g = parse_geometry(&bytes, format, Some(dir), limits)?;
    crate::resolve_dependencies(&mut g.scene, dir, limits);
    Ok((g, sha256_hex(&bytes)))
}
