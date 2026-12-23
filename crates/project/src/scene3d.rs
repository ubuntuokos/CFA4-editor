//! 3D assets of a project (plan CFA4-OPENUSD-3D-001, U1; schema v19) and their clips (plan
//! CFA4-UNREAL-CAPABILITY-ADAPTATION-001, D-6; schema v22).
//!
//! The project holds a *reference* to a 3D file and its dependencies (path and SHA-256), the
//! unsupported-report of the import, a short summary and the node-level overrides. The geometry
//! itself is never stored (U1-A4). A project with no 3D asset has no `scene3d` section at all
//! (P-A1): the field is skipped when empty.
//!
//! Everything read from a project file is hostile: [`Scene3d::sanitize`] drops what exceeds the
//! limits instead of refusing the project.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// Most assets one project may hold.
pub const MAX_ASSETS: usize = 1_000;
/// Most entries in any list of one asset (dependencies, unsupported items, overrides).
pub const MAX_ENTRIES: usize = 10_000;
/// Most clips one project may hold.
pub const MAX_CLIPS: usize = 10_000;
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

/// A 3D clip (D-6): which camera and animation of an asset play, for how long and how fast.
/// It is a definition, not a timeline item: its pictures reach the timeline as plain media after
/// a backend rendered them (OPENUSD-3D-001 §11b/2), so the editor's timeline model is untouched.
/// All times are [`Tick`]s; speed is a rational (`speed_num / speed_den`), never a float.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Scene3dClip {
    pub id: u64,
    pub name: String,
    /// The asset (`Scene3dAsset::id`) this clip plays.
    pub asset: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<u64>,
    /// Where in the animation the clip starts.
    #[serde(default)]
    pub anim_start: Tick,
    /// Length of the clip on the timeline.
    pub duration: Tick,
    #[serde(default = "one")]
    pub speed_num: i64,
    #[serde(default = "one")]
    pub speed_den: i64,
    /// Wrap around at the end of the animation (otherwise it holds the last pose).
    #[serde(default)]
    pub looped: bool,
}

fn one() -> i64 {
    1
}

/// Largest speed numerator or denominator (keeps the Tick arithmetic far from overflow).
pub const MAX_SPEED_TERM: i64 = 1_000_000;

impl Scene3dClip {
    /// The animation time at `local` (ticks from the clip's start), or `None` outside the clip.
    /// `anim_len` is the animation's length; 0 means unknown, then the time is not wrapped.
    pub fn animation_time(&self, local: Tick, anim_len: Tick) -> Option<Tick> {
        if local < Tick::ZERO || local >= self.duration {
            return None;
        }
        let (n, d) = if self.speed_num > 0 && self.speed_den > 0 { (self.speed_num, self.speed_den) } else { (1, 1) };
        let t = self.anim_start + local.mul_ratio(n, d);
        if anim_len <= Tick::ZERO {
            return Some(t.max(Tick::ZERO));
        }
        Some(if self.looped { Tick(t.0.rem_euclid(anim_len.0)) } else { t.clamp(Tick::ZERO, anim_len) })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene3d {
    #[serde(default)]
    pub assets: Vec<Scene3dAsset>,
    /// Clips (schema v22); absent in older projects.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clips: Vec<Scene3dClip>,
}

impl Scene3d {
    pub fn is_empty(&self) -> bool {
        self.assets.is_empty() && self.clips.is_empty()
    }

    pub fn clip(&self, id: u64) -> Option<&Scene3dClip> {
        self.clips.iter().find(|c| c.id == id)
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
        if self.clips.len() > MAX_CLIPS {
            dropped += self.clips.len() - MAX_CLIPS;
            self.clips.truncate(MAX_CLIPS);
        }
        // a clip of a missing asset, with an out-of-range pick or hostile numbers, is dropped
        let assets = &self.assets;
        let before = self.clips.len();
        self.clips.retain(|c| {
            let Some(a) = assets.iter().find(|a| a.id == c.asset) else { return false };
            c.name.len() <= MAX_TEXT
                && c.camera.is_none_or(|i| i < a.summary.cameras)
                && c.animation.is_none_or(|i| i < a.summary.animations)
                && c.duration > Tick::ZERO
                && c.anim_start >= Tick::ZERO
                && (1..=MAX_SPEED_TERM).contains(&c.speed_num)
                && (1..=MAX_SPEED_TERM).contains(&c.speed_den)
        });
        dropped += before - self.clips.len();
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

#[cfg(test)]
mod clip_tests {
    use super::*;

    fn clip(duration: i64, start: i64, num: i64, den: i64, looped: bool) -> Scene3dClip {
        Scene3dClip {
            id: 1,
            name: "c".into(),
            asset: 1,
            camera: None,
            animation: None,
            anim_start: Tick(start),
            duration: Tick(duration),
            speed_num: num,
            speed_den: den,
            looped,
        }
    }

    /// Hostile numbers never panic and the result stays inside the animation (D-6 fuzz gate).
    #[test]
    fn animation_time_survives_extreme_values() {
        let extremes = [i64::MIN, i64::MIN / 4, -1, 0, 1, 7, i64::MAX / 4, i64::MAX];
        for &d in &extremes {
            for &s in &extremes {
                for &(n, m) in &[(0, 0), (1, 0), (-3, 2), (i64::MAX, 1), (1, i64::MAX), (3, 2)] {
                    for &len in &extremes {
                        for looped in [false, true] {
                            for &local in &extremes {
                                let c = clip(d, s, n, m, looped);
                                if let Some(t) = c.animation_time(Tick(local), Tick(len)) {
                                    assert!(t >= Tick::ZERO);
                                    if len > 0 {
                                        assert!(t.0 <= len);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn sanitize_drops_clips_with_hostile_fields() {
        let asset: Scene3dAsset = serde_json::from_value(serde_json::json!({"id": 1, "name": "a", "path": "a.obj", "sha256": "x", "format": "obj",
            "importer_version": 1, "summary": {"nodes": 0, "meshes": 0, "triangles": 0, "cameras": 1, "animations": 1, "materials": 0}}))
        .unwrap();
        let mut s = Scene3d {
            assets: vec![asset],
            clips: vec![
                clip(10, 0, 1, 1, false),
                clip(0, 0, 1, 1, false),
                clip(10, -1, 1, 1, false),
                clip(10, 0, 1, 0, false),
                clip(10, 0, i64::MAX, 1, false),
            ],
        };
        assert_eq!(s.sanitize(), 4);
        assert_eq!(s.clips.len(), 1);
    }
}
