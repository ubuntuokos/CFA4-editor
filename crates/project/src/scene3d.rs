//! 3D assets of a project (plan CFA4-OPENUSD-3D-001, U1; schema v18).
//!
//! The project holds a *reference* to a 3D file and its dependencies (path and SHA-256), the
//! unsupported-report of the import, a short summary and the node-level overrides. The geometry
//! itself is never stored (U1-A4). A project with no 3D asset has no `scene3d` section at all
//! (P-A1): the field is skipped when empty.
//!
//! Everything read from a project file is hostile: [`Scene3d::sanitize`] drops what exceeds the
//! limits instead of refusing the project.

use serde::{Deserialize, Serialize};

/// Most assets one project may hold.
pub const MAX_ASSETS: usize = 1_000;
/// Most entries in any list of one asset (dependencies, unsupported items, overrides).
pub const MAX_ENTRIES: usize = 10_000;
/// Longest text field in bytes (path, name, URI, detail).
pub const MAX_TEXT: usize = 4_096;

/// How the asset is turned into pictures. Switching loses nothing (P-A3).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Route {
    /// External EXR exchange: a backend reads the file itself (the default).
    #[default]
    A,
    /// Native import by CFA4's own readers.
    B,
}

impl Route {
    pub fn from_name(s: &str) -> Option<Route> {
        match s {
            "A" | "a" => Some(Route::A),
            "B" | "b" => Some(Route::B),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssetDependency {
    pub uri: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    #[serde(default)]
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnsupportedItem {
    pub code: String,
    pub detail: String,
}

/// Counts shown in the asset list.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AssetSummary {
    pub nodes: u64,
    pub meshes: u64,
    pub triangles: u64,
    pub cameras: u64,
    pub animations: u64,
    pub materials: u64,
}

/// A node-level override: the asset file stays untouched (plan §11b/2).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NodeOverride {
    pub node: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub visible: Option<bool>,
    /// Replacement local transform, column-major 4×4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub matrix: Option<[f64; 16]>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene3dAsset {
    pub id: u64,
    pub name: String,
    /// Path as given at import (relative paths are relative to the project file).
    pub path: String,
    pub sha256: String,
    /// `gltf`, `glb`, `obj`, `stl`.
    pub format: String,
    pub importer_version: u32,
    #[serde(default)]
    pub route: Route,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dependencies: Vec<AssetDependency>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsupported: Vec<UnsupportedItem>,
    #[serde(default)]
    pub summary: AssetSummary,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_camera: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_animation: Option<u64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<NodeOverride>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene3d {
    #[serde(default)]
    pub assets: Vec<Scene3dAsset>,
}

impl Scene3d {
    pub fn is_empty(&self) -> bool {
        self.assets.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&Scene3dAsset> {
        self.assets.iter().find(|a| a.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Scene3dAsset> {
        self.assets.iter_mut().find(|a| a.id == id)
    }

    /// Drop what exceeds the limits (called after a project is read). Returns how many things were dropped.
    pub fn sanitize(&mut self) -> usize {
        let mut dropped = 0;
        if self.assets.len() > MAX_ASSETS {
            dropped += self.assets.len() - MAX_ASSETS;
            self.assets.truncate(MAX_ASSETS);
        }
        let ok = |s: &str| s.len() <= MAX_TEXT;
        for a in &mut self.assets {
            for list_len in [a.dependencies.len(), a.unsupported.len(), a.overrides.len()] {
                if list_len > MAX_ENTRIES {
                    dropped += list_len - MAX_ENTRIES;
                }
            }
            a.dependencies.truncate(MAX_ENTRIES);
            a.unsupported.truncate(MAX_ENTRIES);
            a.overrides.truncate(MAX_ENTRIES);
            let before = a.dependencies.len() + a.unsupported.len();
            a.dependencies.retain(|d| ok(&d.uri));
            a.unsupported.retain(|u| ok(&u.code) && ok(&u.detail));
            dropped += before - a.dependencies.len() - a.unsupported.len();
            a.overrides.retain(|o| o.matrix.is_none_or(|m| m.iter().all(|x| x.is_finite())));
            for s in [&mut a.name, &mut a.path] {
                if s.len() > MAX_TEXT {
                    let mut end = MAX_TEXT;
                    while !s.is_char_boundary(end) {
                        end -= 1;
                    }
                    s.truncate(end);
                    dropped += 1;
                }
            }
        }
        dropped
    }
}
