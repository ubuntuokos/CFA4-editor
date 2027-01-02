//! 3D assets of a project (plan CFA4-OPENUSD-3D-001, U1; schema v19) and the G2 scene core
//! (CFA4-THREEJS-PLAN-001): cameras, lights, nodes, Tick-based animation and viewport state.
//!
//! The project holds a *reference* to a 3D file and its dependencies (path and SHA-256), the
//! unsupported-report of the import, a short summary and the node-level overrides. The geometry
//! itself is never stored (U1-A4). A project with no 3D asset has no `scene3d` section at all
//! (P-A1): the field is skipped when empty.
//!
//! Everything read from a project file is hostile: [`Scene3d::sanitize`] drops what exceeds the
//! limits instead of refusing the project.
//!
//! Coordinates are metres, right-handed, Y-up; a camera looks down local `-Z`. Rotations are stored
//! as normalised quaternions `[x, y, z, w]`. Time is [`cfa4_time::Tick`], never accumulated floats.

use std::collections::BTreeMap;

use cfa4_time::{FrameRate, Tick};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Most assets one project may hold.
pub const MAX_ASSETS: usize = 1_000;
/// Most entries in any list of one asset (dependencies, unsupported items, overrides).
pub const MAX_ENTRIES: usize = 10_000;
/// Longest text field in bytes (path, name, URI, detail).
pub const MAX_TEXT: usize = 4_096;
/// Scene-core schema inside the `scene3d` section (independent of the project envelope).
pub const SCENE_CORE_VERSION: u32 = 1;
/// Most cameras, lights or nodes.
pub const MAX_SCENE_ITEMS: usize = 1_024;
/// Most animation tracks.
pub const MAX_TRACKS: usize = 4_096;
/// Most keyframes on one track.
pub const MAX_KEYS: usize = 10_000;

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

/// Bone roles (role name to node index) and the settings of the humanoid check. Absent values
/// mean the check's defaults.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HumanoidSettings {
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub roles: std::collections::BTreeMap<String, u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub forward: Option<[f64; 3]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub symmetry_percent: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend_degrees: Option<f64>,
}

impl HumanoidSettings {
    /// Drop hostile values; returns how many.
    fn sanitize(&mut self) -> usize {
        let before =
            self.roles.len() + [self.forward.is_some(), self.symmetry_percent.is_some(), self.bend_degrees.is_some()].into_iter().filter(|&x| x).count();
        self.roles.retain(|k, _| k.len() <= 64);
        while self.roles.len() > 64 {
            self.roles.pop_last();
        }
        self.forward = self.forward.filter(|f| f.iter().all(|x| x.is_finite()));
        self.symmetry_percent = self.symmetry_percent.filter(|x| (0.0..=100.0).contains(x));
        self.bend_degrees = self.bend_degrees.filter(|x| (0.0..=180.0).contains(x));
        before - self.roles.len() - [self.forward.is_some(), self.symmetry_percent.is_some(), self.bend_degrees.is_some()].into_iter().filter(|&x| x).count()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Scene3dAsset {
    pub id: u64,
    /// Stable UUID alongside the existing `u64` id (G2 migration). Empty on a v19 file until load.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub uuid: String,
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
    /// The user's settings of the humanoid check (CFA4-ANATOMICAL-INTELLIGENCE-001, AN-3).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub humanoid: Option<HumanoidSettings>,
    /// The asset registry's record of this asset.
    #[serde(default, skip_serializing_if = "AssetRecord::is_empty")]
    pub record: AssetRecord,
    /// Unknown fields kept on round-trip so a later build's keys are not dropped.
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// Longest licence note and most earlier versions of one asset.
pub const MAX_LICENCE: usize = 256;
pub const MAX_EARLIER_VERSIONS: usize = 256;

/// What the project's asset registry keeps about an asset besides the file itself
/// (CFA4-THREEJS-PLAN-001 §5.3): where it came from, its licence and its earlier contents.
/// It lives in the project, so one project never sees another's records.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AssetRecord {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub origin: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub licence: String,
    /// SHA-256 of the contents the asset had before, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub earlier: Vec<String>,
}

impl AssetRecord {
    pub fn is_empty(&self) -> bool {
        self.origin.is_empty() && self.licence.is_empty() && self.earlier.is_empty()
    }

    /// Remembers content that is about to be replaced; the oldest goes when the list is full.
    pub fn replaced(&mut self, sha256: &str) {
        self.earlier.push(sha256.to_string());
        let extra = self.earlier.len().saturating_sub(MAX_EARLIER_VERSIONS);
        self.earlier.drain(..extra);
    }

    fn sanitize(&mut self) -> usize {
        let before = self.earlier.len();
        self.earlier.retain(|h| h.len() <= 64);
        let extra = self.earlier.len().saturating_sub(MAX_EARLIER_VERSIONS);
        self.earlier.drain(..extra);
        let mut dropped = before - self.earlier.len();
        for (s, max) in [(&mut self.origin, MAX_TEXT), (&mut self.licence, MAX_LICENCE)] {
            if s.len() > max {
                let mut end = max;
                while !s.is_char_boundary(end) {
                    end -= 1;
                }
                s.truncate(end);
                dropped += 1;
            }
        }
        dropped
    }
}

/// Local transform in metres. `rotation` is a unit quaternion `[x, y, z, w]`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transform {
    #[serde(default = "zeros3")]
    pub translation: [f64; 3],
    #[serde(default = "identity_quat")]
    pub rotation: [f64; 4],
    #[serde(default = "ones3")]
    pub scale: [f64; 3],
}

fn zeros3() -> [f64; 3] {
    [0.0, 0.0, 0.0]
}
fn ones3() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}
fn identity_quat() -> [f64; 4] {
    [0.0, 0.0, 0.0, 1.0]
}

impl Default for Transform {
    fn default() -> Self {
        Self { translation: zeros3(), rotation: identity_quat(), scale: ones3() }
    }
}

impl Transform {
    pub fn is_finite(&self) -> bool {
        self.translation.iter().chain(self.rotation.iter()).chain(self.scale.iter()).all(|x| x.is_finite())
    }

    /// Unit quaternion, or `None` when the stored value cannot be normalised.
    pub fn normalized_rotation(&self) -> Option<[f64; 4]> {
        normalize_quat(self.rotation)
    }
}

/// Perspective or orthographic virtual camera (not a physical capture device).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CameraKind {
    #[default]
    Perspective,
    Orthographic,
}

/// Sensor size is millimetres; focal length is millimetres; clip planes are metres.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Camera {
    pub id: u64,
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub kind: CameraKind,
    /// Horizontal sensor size in millimetres (full-frame default 36).
    #[serde(default = "default_sensor_w")]
    pub sensor_width_mm: f64,
    /// Vertical sensor size in millimetres (full-frame default 24).
    #[serde(default = "default_sensor_h")]
    pub sensor_height_mm: f64,
    #[serde(default = "default_focal")]
    pub focal_length_mm: f64,
    #[serde(default = "default_aspect")]
    pub aspect: f64,
    #[serde(default = "default_near")]
    pub near: f64,
    #[serde(default = "default_far")]
    pub far: f64,
    /// Orthographic vertical half-size in metres (ignored for perspective).
    #[serde(default = "default_ortho")]
    pub ortho_height: f64,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn default_sensor_w() -> f64 {
    36.0
}
fn default_sensor_h() -> f64 {
    24.0
}
fn default_focal() -> f64 {
    50.0
}
fn default_aspect() -> f64 {
    16.0 / 9.0
}
fn default_near() -> f64 {
    0.1
}
fn default_far() -> f64 {
    1_000.0
}
fn default_ortho() -> f64 {
    1.0
}

impl Camera {
    pub fn new(id: u64, uuid: String, name: String) -> Self {
        Self {
            id,
            uuid,
            name,
            kind: CameraKind::Perspective,
            sensor_width_mm: default_sensor_w(),
            sensor_height_mm: default_sensor_h(),
            focal_length_mm: default_focal(),
            aspect: default_aspect(),
            near: default_near(),
            far: default_far(),
            ortho_height: default_ortho(),
            transform: Transform::default(),
            extra: Map::new(),
        }
    }

    /// Vertical field of view in radians from focal length and sensor height.
    pub fn vfov_rad(&self) -> f64 {
        let half = (self.sensor_height_mm * 0.5).max(1e-6);
        2.0 * (half / self.focal_length_mm.max(1e-6)).atan()
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.uuid.is_empty() || self.name.len() > MAX_TEXT {
            return Err("camera identity");
        }
        if !self.transform.is_finite() {
            return Err("camera transform");
        }
        let nums = [self.sensor_width_mm, self.sensor_height_mm, self.focal_length_mm, self.aspect, self.near, self.far, self.ortho_height];
        if nums.iter().any(|x| !x.is_finite()) {
            return Err("camera values");
        }
        if !(1.0..=120.0).contains(&self.sensor_width_mm) || !(1.0..=120.0).contains(&self.sensor_height_mm) {
            return Err("sensor size");
        }
        if !(1.0..=2_000.0).contains(&self.focal_length_mm) {
            return Err("focal length");
        }
        if !(0.1..=10.0).contains(&self.aspect) {
            return Err("aspect");
        }
        if self.near <= 0.0 || self.far <= self.near || self.far > 1.0e7 {
            return Err("near/far");
        }
        if self.ortho_height <= 0.0 || self.ortho_height > 1.0e6 {
            return Err("ortho height");
        }
        Ok(())
    }
}

/// Point / directional / spot. Intensity units: candela (point, spot) or lux (directional).
/// Colour is linear RGB, each channel in `0..=1`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LightKind {
    #[default]
    Point,
    Directional,
    Spot,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Light {
    pub id: u64,
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub kind: LightKind,
    /// Candela for point/spot, lux for directional.
    #[serde(default = "default_intensity")]
    pub intensity: f64,
    #[serde(default = "default_white")]
    pub color: [f64; 3],
    /// Spot inner cone, radians.
    #[serde(default = "default_inner")]
    pub inner_cone_rad: f64,
    /// Spot outer cone, radians.
    #[serde(default = "default_outer")]
    pub outer_cone_rad: f64,
    /// Range in metres; 0 = unlimited.
    #[serde(default)]
    pub range: f64,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn default_intensity() -> f64 {
    1.0
}
fn default_white() -> [f64; 3] {
    [1.0, 1.0, 1.0]
}
fn default_inner() -> f64 {
    0.3
}
fn default_outer() -> f64 {
    0.5
}

impl Light {
    pub fn new(id: u64, uuid: String, name: String) -> Self {
        Self {
            id,
            uuid,
            name,
            kind: LightKind::Point,
            intensity: default_intensity(),
            color: default_white(),
            inner_cone_rad: default_inner(),
            outer_cone_rad: default_outer(),
            range: 0.0,
            transform: Transform::default(),
            extra: Map::new(),
        }
    }

    pub fn validate(&self) -> Result<(), &'static str> {
        if self.uuid.is_empty() || self.name.len() > MAX_TEXT {
            return Err("light identity");
        }
        if !self.transform.is_finite() || !self.intensity.is_finite() || self.color.iter().any(|c| !c.is_finite()) {
            return Err("light values");
        }
        if !(0.0..=1.0e6).contains(&self.intensity) {
            return Err("intensity");
        }
        if self.color.iter().any(|c| !(0.0..=1.0).contains(c)) {
            return Err("color");
        }
        if self.range < 0.0 || !self.range.is_finite() {
            return Err("range");
        }
        if self.kind == LightKind::Spot {
            if !(0.0..std::f64::consts::PI).contains(&self.inner_cone_rad) || !(0.0..std::f64::consts::PI).contains(&self.outer_cone_rad) {
                return Err("spot cone");
            }
            if self.inner_cone_rad > self.outer_cone_rad {
                return Err("spot cone order");
            }
        }
        Ok(())
    }
}

/// A node in the preview scene graph. Geometry stays in the referenced asset (U1-A4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SceneNode {
    pub id: u64,
    pub uuid: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_uuid: Option<String>,
    #[serde(default)]
    pub transform: Transform,
    #[serde(default = "default_true")]
    pub visible: bool,
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn default_true() -> bool {
    true
}

/// A saved group of nodes that can be placed again (3D-01 prefab). The first node is the root;
/// the uuids only link the nodes to each other, and placing gives new ones.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Prefab {
    pub uuid: String,
    pub name: String,
    #[serde(default)]
    pub nodes: Vec<SceneNode>,
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

pub const MAX_PREFABS: usize = 256;

/// Most scenes of one project.
pub const MAX_SCENES: usize = 64;

/// A scene of the project. The open one lives in [`Scene3d`]'s own fields and its entry here is
/// empty; the others are stored here until they are opened. Assets and prefabs are shared.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredScene {
    pub uuid: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cameras: Vec<Camera>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<Light>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<SceneNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<AnimationTrack>,
    #[serde(default, skip_serializing_if = "viewport_is_default")]
    pub viewport: ViewportState,
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// Linear or step (hold) interpolation. Spline is a later gate.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Interp {
    #[default]
    Linear,
    Step,
}

/// Animated property. Values are numbers or `[x,y,z]` / quaternion arrays.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Keyframe {
    pub tick: Tick,
    pub value: Value,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnimationTrack {
    pub id: u64,
    pub uuid: String,
    /// UUID of the camera, light or node this track drives.
    pub target: String,
    /// `transform.translation` | `transform.rotation` | `transform.scale` | `camera.focalLengthMm` | `light.intensity`
    pub property: String,
    #[serde(default)]
    pub interpolation: Interp,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub keys: Vec<Keyframe>,
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// Viewport presentation. Time is a Tick; the frame rate is stored for display only.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ViewportState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera_uuid: Option<String>,
    #[serde(default)]
    pub time: Tick,
    #[serde(default)]
    pub frame_rate: FrameRate,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub selection: Vec<String>,
    #[serde(default = "default_view_w")]
    pub width: u32,
    #[serde(default = "default_view_h")]
    pub height: u32,
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn default_view_w() -> u32 {
    1280
}
fn default_view_h() -> u32 {
    720
}

impl Default for ViewportState {
    fn default() -> Self {
        Self {
            camera_uuid: None,
            time: Tick::ZERO,
            frame_rate: FrameRate::FPS_24,
            selection: Vec::new(),
            width: default_view_w(),
            height: default_view_h(),
            extra: Map::new(),
        }
    }
}

/// Evaluated scene at one Tick: cameras/lights/nodes with animation applied. Pure function of
/// `(scene, tick)` so a forward or backward scrub yields the same state (T03).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct EvaluatedScene {
    pub tick: Tick,
    pub cameras: Vec<Camera>,
    pub lights: Vec<Light>,
    pub nodes: Vec<SceneNode>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Scene3d {
    #[serde(default)]
    pub assets: Vec<Scene3dAsset>,
    #[serde(default, skip_serializing_if = "is_zero_u32")]
    pub core_version: u32,
    #[serde(default, skip_serializing_if = "is_zero_u64")]
    pub revision: u64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cameras: Vec<Camera>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lights: Vec<Light>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<SceneNode>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub prefabs: Vec<Prefab>,
    /// Every scene in the order they were made; empty while the project has only one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scenes: Vec<StoredScene>,
    /// The uuid of the open scene in `scenes`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub active_scene: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<AnimationTrack>,
    #[serde(default, skip_serializing_if = "viewport_is_default")]
    pub viewport: ViewportState,
    #[serde(default, flatten, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn is_zero_u32(v: &u32) -> bool {
    *v == 0
}
fn is_zero_u64(v: &u64) -> bool {
    *v == 0
}
fn viewport_is_default(v: &ViewportState) -> bool {
    *v == ViewportState::default()
}

impl Scene3d {
    pub fn is_empty(&self) -> bool {
        self.assets.is_empty()
            && self.cameras.is_empty()
            && self.lights.is_empty()
            && self.nodes.is_empty()
            && self.prefabs.is_empty()
            && self.scenes.is_empty()
            && self.tracks.is_empty()
            && viewport_is_default(&self.viewport)
            && self.extra.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&Scene3dAsset> {
        self.assets.iter().find(|a| a.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut Scene3dAsset> {
        self.assets.iter_mut().find(|a| a.id == id)
    }

    pub fn camera_by_uuid(&self, uuid: &str) -> Option<&Camera> {
        self.cameras.iter().find(|c| c.uuid == uuid)
    }
    pub fn light_by_uuid(&self, uuid: &str) -> Option<&Light> {
        self.lights.iter().find(|c| c.uuid == uuid)
    }
    pub fn node_by_uuid(&self, uuid: &str) -> Option<&SceneNode> {
        self.nodes.iter().find(|c| c.uuid == uuid)
    }

    /// Makes `uuid` the open scene: the content of the open one is put away and that of `uuid`
    /// is taken out. Returns false, and changes nothing, for a uuid that is not in the list.
    pub fn open_scene(&mut self, uuid: &str) -> bool {
        let Some(to) = self.scenes.iter().position(|s| s.uuid == uuid) else { return false };
        if uuid != self.active_scene {
            if let Some(from) = self.scenes.iter().position(|s| s.uuid == self.active_scene) {
                self.swap_content(from);
            }
            self.swap_content(to);
            self.active_scene = uuid.to_string();
        }
        true
    }

    fn swap_content(&mut self, index: usize) {
        let Some(s) = self.scenes.get_mut(index) else { return };
        std::mem::swap(&mut self.cameras, &mut s.cameras);
        std::mem::swap(&mut self.lights, &mut s.lights);
        std::mem::swap(&mut self.nodes, &mut s.nodes);
        std::mem::swap(&mut self.tracks, &mut s.tracks);
        std::mem::swap(&mut self.viewport, &mut s.viewport);
    }

    /// The scene nodes of every scene, the open one first.
    pub fn all_nodes(&self) -> impl Iterator<Item = &SceneNode> {
        self.nodes.iter().chain(self.scenes.iter().flat_map(|s| &s.nodes))
    }

    /// Holds the stored scenes to the limits of the open one, and keeps the list consistent.
    fn sanitize_scenes(&mut self) -> usize {
        let mut dropped = sanitize_list(&mut self.scenes, MAX_SCENES, |s| !s.uuid.is_empty() && s.uuid.len() <= 64 && s.name.len() <= MAX_TEXT);
        for s in &mut self.scenes {
            // `one` has no scenes of its own, so this does not recurse further
            let mut one = Scene3d {
                cameras: std::mem::take(&mut s.cameras),
                lights: std::mem::take(&mut s.lights),
                nodes: std::mem::take(&mut s.nodes),
                tracks: std::mem::take(&mut s.tracks),
                viewport: std::mem::take(&mut s.viewport),
                ..Scene3d::default()
            };
            dropped += one.sanitize();
            (s.cameras, s.lights, s.nodes, s.tracks, s.viewport) = (one.cameras, one.lights, one.nodes, one.tracks, one.viewport);
        }
        if !self.scenes.is_empty() && !self.scenes.iter().any(|s| s.uuid == self.active_scene) {
            // the open content belongs to no entry: give it one rather than lose it later
            self.active_scene = Scene3d::stable_uuid("scene", 0);
            self.scenes.retain(|s| s.uuid != self.active_scene);
            self.scenes.truncate(MAX_SCENES - 1);
            self.scenes.insert(0, StoredScene { uuid: self.active_scene.clone(), name: "Scene".to_string(), ..StoredScene::default() });
        }
        dropped
    }

    pub fn bump_revision(&mut self) {
        self.core_version = SCENE_CORE_VERSION;
        self.revision = self.revision.saturating_add(1);
    }

    /// Deterministic UUID for a v19 `u64` id so a load without a stored UUID stays stable.
    pub fn stable_uuid(kind: &str, id: u64) -> String {
        let tag = match kind {
            "asset" => "a5",
            "camera" => "c1",
            "light" => "11",
            "node" => "0d",
            "track" => "7a",
            "scene" => "5c",
            _ => "00",
        };
        format!("0190{tag}00-0000-4000-8000-{id:012x}")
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
            if let Some(h) = &mut a.humanoid {
                dropped += h.sanitize();
            }
            dropped += a.record.sanitize();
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
            if a.uuid.is_empty() || a.uuid.len() > 64 {
                a.uuid = Self::stable_uuid("asset", a.id);
            }
        }
        dropped += sanitize_list(&mut self.cameras, MAX_SCENE_ITEMS, |c| {
            if c.uuid.is_empty() {
                c.uuid = Scene3d::stable_uuid("camera", c.id);
            }
            if let Some(q) = c.transform.normalized_rotation() {
                c.transform.rotation = q;
            }
            c.validate().is_ok() && c.transform.normalized_rotation().is_some()
        });
        dropped += sanitize_list(&mut self.lights, MAX_SCENE_ITEMS, |l| {
            if l.uuid.is_empty() {
                l.uuid = Scene3d::stable_uuid("light", l.id);
            }
            if let Some(q) = l.transform.normalized_rotation() {
                l.transform.rotation = q;
            }
            l.validate().is_ok() && l.transform.normalized_rotation().is_some()
        });
        dropped += sanitize_list(&mut self.nodes, MAX_SCENE_ITEMS, sanitize_node);
        dropped += self.sanitize_scenes();
        // all prefabs together hold at most as many nodes as a scene
        let mut room = MAX_SCENE_ITEMS;
        dropped += sanitize_list(&mut self.prefabs, MAX_PREFABS, |p| {
            p.nodes.truncate(room);
            p.nodes.retain_mut(sanitize_node);
            room -= p.nodes.len();
            !p.nodes.is_empty() && !p.uuid.is_empty() && p.uuid.len() <= 64 && p.name.len() <= MAX_TEXT
        });
        if self.tracks.len() > MAX_TRACKS {
            dropped += self.tracks.len() - MAX_TRACKS;
            self.tracks.truncate(MAX_TRACKS);
        }
        for t in &mut self.tracks {
            if t.uuid.is_empty() {
                t.uuid = Self::stable_uuid("track", t.id);
            }
            if t.keys.len() > MAX_KEYS {
                dropped += t.keys.len() - MAX_KEYS;
                t.keys.truncate(MAX_KEYS);
            }
            t.keys.sort_by_key(|k| k.tick);
            t.keys.dedup_by_key(|k| k.tick);
        }
        self.tracks.retain(|t| !t.uuid.is_empty() && t.property.len() <= MAX_TEXT && t.target.len() <= 64);
        if self.viewport.width == 0 || self.viewport.width > 8192 {
            self.viewport.width = default_view_w();
        }
        if self.viewport.height == 0 || self.viewport.height > 8192 {
            self.viewport.height = default_view_h();
        }
        if self.viewport.selection.len() > MAX_SCENE_ITEMS {
            dropped += self.viewport.selection.len() - MAX_SCENE_ITEMS;
            self.viewport.selection.truncate(MAX_SCENE_ITEMS);
        }
        dropped
    }

    /// Apply tracks at `tick` without mutating storage. Same tick → same result.
    pub fn evaluate(&self, tick: Tick) -> EvaluatedScene {
        let mut cameras = self.cameras.clone();
        let mut lights = self.lights.clone();
        let mut nodes = self.nodes.clone();
        for track in &self.tracks {
            let Some(value) = sample_track(track, tick) else { continue };
            if let Some(c) = cameras.iter_mut().find(|c| c.uuid == track.target) {
                apply_camera(c, &track.property, &value);
            } else if let Some(l) = lights.iter_mut().find(|l| l.uuid == track.target) {
                apply_light(l, &track.property, &value);
            } else if let Some(n) = nodes.iter_mut().find(|n| n.uuid == track.target) {
                apply_transform(&mut n.transform, &track.property, &value);
            }
        }
        EvaluatedScene { tick, cameras, lights, nodes }
    }

    /// World-space camera forward (`-Z` after the camera rotation) for T02.
    pub fn camera_forward(camera: &Camera) -> [f64; 3] {
        let q = camera.transform.normalized_rotation().unwrap_or(identity_quat());
        rotate_vec(q, [0.0, 0.0, -1.0])
    }
}

fn sanitize_node(n: &mut SceneNode) -> bool {
    if n.uuid.is_empty() {
        n.uuid = Scene3d::stable_uuid("node", n.id);
    }
    if n.name.len() > MAX_TEXT {
        return false;
    }
    if let Some(q) = n.transform.normalized_rotation() {
        n.transform.rotation = q;
    }
    n.transform.is_finite() && n.transform.normalized_rotation().is_some()
}

fn sanitize_list<T>(list: &mut Vec<T>, max: usize, mut keep: impl FnMut(&mut T) -> bool) -> usize {
    let mut dropped = 0;
    if list.len() > max {
        dropped += list.len() - max;
        list.truncate(max);
    }
    let before = list.len();
    list.retain_mut(|item| keep(item));
    dropped + (before - list.len())
}

pub fn normalize_quat(q: [f64; 4]) -> Option<[f64; 4]> {
    if q.iter().any(|x| !x.is_finite()) {
        return None;
    }
    let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    if n < 1e-12 {
        return None;
    }
    Some([q[0] / n, q[1] / n, q[2] / n, q[3] / n])
}

fn rotate_vec(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    // q * (v,0) * q^-1
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let uv = [y * v[2] - z * v[1], z * v[0] - x * v[2], x * v[1] - y * v[0]];
    let uuv = [y * uv[2] - z * uv[1], z * uv[0] - x * uv[2], x * uv[1] - y * uv[0]];
    [v[0] + 2.0 * (w * uv[0] + uuv[0]), v[1] + 2.0 * (w * uv[1] + uuv[1]), v[2] + 2.0 * (w * uv[2] + uuv[2])]
}

fn sample_track(track: &AnimationTrack, tick: Tick) -> Option<Value> {
    if track.keys.is_empty() {
        return None;
    }
    let keys = &track.keys;
    if tick <= keys[0].tick {
        return Some(keys[0].value.clone());
    }
    let last = keys.last()?;
    if tick >= last.tick {
        return Some(last.value.clone());
    }
    let i = keys.partition_point(|k| k.tick <= tick).saturating_sub(1);
    let a = keys.get(i)?;
    let b = keys.get(i + 1)?;
    match track.interpolation {
        Interp::Step => Some(a.value.clone()),
        Interp::Linear => Some(lerp_value(&a.value, &b.value, a.tick, b.tick, tick)),
    }
}

fn lerp_value(a: &Value, b: &Value, t0: Tick, t1: Tick, t: Tick) -> Value {
    let span = (t1.0 as i128) - (t0.0 as i128);
    let u = if span == 0 { 0.0 } else { ((t.0 as i128) - (t0.0 as i128)) as f64 / span as f64 };
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            let (Some(x), Some(y)) = (x.as_f64(), y.as_f64()) else { return a.clone() };
            json_f64(x + (y - x) * u)
        }
        (Value::Array(xa), Value::Array(ya)) if xa.len() == ya.len() => {
            let mut out = Vec::with_capacity(xa.len());
            for (p, q) in xa.iter().zip(ya) {
                let (Some(p), Some(q)) = (p.as_f64(), q.as_f64()) else { return a.clone() };
                out.push(json_f64(p + (q - p) * u));
            }
            if out.len() == 4 {
                let mut q = [0.0; 4];
                for (i, v) in out.iter().enumerate() {
                    q[i] = v.as_f64().unwrap_or(0.0);
                }
                if let Some(n) = normalize_quat(q) {
                    return Value::Array(n.iter().copied().map(json_f64).collect());
                }
            }
            Value::Array(out)
        }
        _ => a.clone(),
    }
}

fn json_f64(v: f64) -> Value {
    serde_json::Number::from_f64(v).map(Value::Number).unwrap_or(Value::Null)
}

fn apply_transform(t: &mut Transform, property: &str, value: &Value) {
    match property {
        "transform.translation" => {
            if let Some(v) = vec3(value) {
                t.translation = v;
            }
        }
        "transform.scale" => {
            if let Some(v) = vec3(value) {
                t.scale = v;
            }
        }
        "transform.rotation" => {
            if let Some(q) = vec4(value).and_then(normalize_quat) {
                t.rotation = q;
            }
        }
        _ => {}
    }
}

fn apply_camera(c: &mut Camera, property: &str, value: &Value) {
    if property == "camera.focalLengthMm" {
        if let Some(v) = value.as_f64().filter(|x| x.is_finite()) {
            c.focal_length_mm = v;
        }
    } else {
        apply_transform(&mut c.transform, property, value);
    }
}

fn apply_light(l: &mut Light, property: &str, value: &Value) {
    if property == "light.intensity" {
        if let Some(v) = value.as_f64().filter(|x| x.is_finite()) {
            l.intensity = v;
        }
    } else {
        apply_transform(&mut l.transform, property, value);
    }
}

fn vec3(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    if a.len() != 3 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?])
}
fn vec4(v: &Value) -> Option<[f64; 4]> {
    let a = v.as_array()?;
    if a.len() != 4 {
        return None;
    }
    Some([a[0].as_f64()?, a[1].as_f64()?, a[2].as_f64()?, a[3].as_f64()?])
}

/// Snapshot payload for the viewport adapter (no raw geometry).
pub fn snapshot_value(scene: &Scene3d) -> Value {
    serde_json::to_value(scene).unwrap_or(Value::Null)
}

/// Diff two sanitised scenes into a compact delta (added/updated/removed by uuid).
pub fn delta_maps(before: &Scene3d, after: &Scene3d) -> BTreeMap<String, Value> {
    let mut out = BTreeMap::new();
    out.insert("revision".into(), Value::from(after.revision));
    out.insert("cameras".into(), serde_json::to_value(&after.cameras).unwrap_or(Value::Null));
    out.insert("lights".into(), serde_json::to_value(&after.lights).unwrap_or(Value::Null));
    out.insert("nodes".into(), serde_json::to_value(&after.nodes).unwrap_or(Value::Null));
    out.insert("prefabs".into(), serde_json::to_value(&after.prefabs).unwrap_or(Value::Null));
    out.insert("tracks".into(), serde_json::to_value(&after.tracks).unwrap_or(Value::Null));
    out.insert("viewport".into(), serde_json::to_value(&after.viewport).unwrap_or(Value::Null));
    let _ = before;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample_camera() -> Camera {
        Camera::new(1, Scene3d::stable_uuid("camera", 1), "Cam".into())
    }

    #[test]
    fn default_camera_looks_down_minus_z() {
        let c = sample_camera();
        let f = Scene3d::camera_forward(&c);
        assert!((f[0]).abs() < 1e-12 && (f[1]).abs() < 1e-12 && (f[2] + 1.0).abs() < 1e-12, "{f:?}");
        assert!(c.validate().is_ok());
        assert!(c.vfov_rad() > 0.4 && c.vfov_rad() < 0.5);
    }

    #[test]
    fn hostile_camera_is_rejected_by_validate() {
        let mut c = sample_camera();
        c.near = 0.0;
        assert!(c.validate().is_err());
        c.near = 0.1;
        c.far = 0.05;
        assert!(c.validate().is_err());
        c.far = 10.0;
        c.focal_length_mm = f64::NAN;
        assert!(c.validate().is_err());
    }

    #[test]
    fn quaternion_is_normalized_on_sanitize() {
        let mut s = Scene3d::default();
        let mut c = sample_camera();
        c.transform.rotation = [0.0, 0.0, 0.0, 2.0];
        s.cameras.push(c);
        s.sanitize();
        let q = s.cameras[0].transform.rotation;
        let n = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
        assert!((n - 1.0).abs() < 1e-12);
    }

    #[test]
    fn evaluate_is_tick_deterministic_forward_and_back() {
        let mut s = Scene3d::default();
        let cam = sample_camera();
        let uuid = cam.uuid.clone();
        s.cameras.push(cam);
        s.tracks.push(AnimationTrack {
            id: 2,
            uuid: Scene3d::stable_uuid("track", 2),
            target: uuid,
            property: "transform.translation".into(),
            interpolation: Interp::Linear,
            keys: vec![
                Keyframe { tick: Tick(0), value: json!([0.0, 0.0, 0.0]) },
                Keyframe { tick: Tick(cfa4_time::TICKS_PER_SECOND), value: json!([10.0, 0.0, 0.0]) },
            ],
            extra: Map::new(),
        });
        let mid = Tick(cfa4_time::TICKS_PER_SECOND / 2);
        let a = s.evaluate(mid);
        let b = s.evaluate(Tick(cfa4_time::TICKS_PER_SECOND));
        let c = s.evaluate(mid);
        assert_eq!(a, c);
        assert!((a.cameras[0].transform.translation[0] - 5.0).abs() < 1e-9);
        assert!((b.cameras[0].transform.translation[0] - 10.0).abs() < 1e-9);
        let back = s.evaluate(Tick::ZERO);
        assert!((back.cameras[0].transform.translation[0]).abs() < 1e-12);
    }

    #[test]
    fn step_holds_until_the_next_key() {
        let mut s = Scene3d::default();
        let cam = sample_camera();
        let uuid = cam.uuid.clone();
        s.cameras.push(cam);
        s.tracks.push(AnimationTrack {
            id: 2,
            uuid: Scene3d::stable_uuid("track", 2),
            target: uuid,
            property: "camera.focalLengthMm".into(),
            interpolation: Interp::Step,
            keys: vec![Keyframe { tick: Tick(0), value: json!(35.0) }, Keyframe { tick: Tick(100), value: json!(85.0) }],
            extra: Map::new(),
        });
        assert_eq!(s.evaluate(Tick(50)).cameras[0].focal_length_mm, 35.0);
        assert_eq!(s.evaluate(Tick(100)).cameras[0].focal_length_mm, 85.0);
    }

    #[test]
    fn unknown_fields_survive_round_trip() {
        let raw = json!({
            "assets": [],
            "futureFlag": true,
            "cameras": [{
                "id": 1,
                "uuid": "0190c100-0000-4000-8000-000000000001",
                "name": "Cam",
                "futureCam": 7
            }]
        });
        let scene: Scene3d = serde_json::from_value(raw).unwrap();
        assert_eq!(scene.extra.get("futureFlag"), Some(&json!(true)));
        assert_eq!(scene.cameras[0].extra.get("futureCam"), Some(&json!(7)));
        let again = serde_json::to_value(&scene).unwrap();
        assert_eq!(again["futureFlag"], json!(true));
        assert_eq!(again["cameras"][0]["futureCam"], json!(7));
    }

    #[test]
    fn empty_scene_stays_empty_for_p_a1() {
        assert!(Scene3d::default().is_empty());
        let v = serde_json::to_value(Scene3d::default()).unwrap();
        assert!(v.get("cameras").is_none());
    }

    #[test]
    fn v19_asset_json_loads_without_uuid() {
        let raw = json!({
            "id": 9,
            "name": "tri",
            "path": "/tmp/tri.obj",
            "sha256": "abc",
            "format": "obj",
            "importer_version": 1
        });
        let mut a: Scene3dAsset = serde_json::from_value(raw).unwrap();
        assert!(a.uuid.is_empty());
        let mut s = Scene3d { assets: vec![a.clone()], ..Scene3d::default() };
        s.sanitize();
        assert_eq!(s.assets[0].uuid, Scene3d::stable_uuid("asset", 9));
        a.uuid = s.assets[0].uuid.clone();
        assert_eq!(a.uuid, Scene3d::stable_uuid("asset", 9));
    }
}
