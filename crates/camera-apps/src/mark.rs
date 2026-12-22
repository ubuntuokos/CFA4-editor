//! CAM-MARK project section (`camera_mark`): plans, inventory, library, cameras, markers, paths.
//!
//! CA3 is the Plan View / Inventory / camera-marking base. Shot list, viewfinder, checks,
//! storyboard and export stay in later phases; their fields remain so old CA1 files still load.
//! Lengths are stored in metres (plan §3.5). Time is [`Tick`] (R5.10).

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::CameraAppsError;
use crate::units::{DisplayUnit, feet_to_metres, metres_to_feet};

/// Bound on stored collections so a hostile file cannot allocate without limit (R2.4).
pub const MAX_PLANS: usize = 64;
pub const MAX_ELEMENTS: usize = 4096;
pub const MAX_CAMERAS: usize = 256;
pub const MAX_MARKERS: usize = 1024;
pub const MAX_LIBRARY: usize = 256;
pub const MAX_PATH_KEYS: usize = 1024;
pub const MAX_IMPORT_BYTES: usize = 1_000_000;
pub const MAX_NAME_CHARS: usize = 256;

const DEFAULT_GRID_M: f64 = 1.0;
const DEFAULT_PLAN_M: f64 = 20.0;
const DEFAULT_FOCAL_MM: f64 = 50.0;
const DEFAULT_SENSOR_W_MM: f64 = 36.0;
const DEFAULT_SENSOR_H_MM: f64 = 24.0;
const DEFAULT_FOV_FAR_M: f64 = 8.0;
const MIN_ZOOM: f64 = 0.05;
const MAX_ZOOM: f64 = 64.0;

/// Inventory kinds from the CAM-MARK plan (wall, track, road, sidewalk, floor, measure, label).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkElementKind {
    #[default]
    Wall,
    Track,
    Road,
    Sidewalk,
    Floor,
    Measure,
    Label,
}

impl MarkElementKind {
    pub fn parse(name: &str) -> Result<Self, CameraAppsError> {
        match name {
            "wall" => Ok(Self::Wall),
            "track" | "rail" => Ok(Self::Track),
            "road" => Ok(Self::Road),
            "sidewalk" => Ok(Self::Sidewalk),
            "floor" => Ok(Self::Floor),
            "measure" | "ruler" => Ok(Self::Measure),
            "label" => Ok(Self::Label),
            other => Err(CameraAppsError::Invalid(format!("unknown camera_mark element kind {other}"))),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Wall => "wall",
            Self::Track => "track",
            Self::Road => "road",
            Self::Sidewalk => "sidewalk",
            Self::Floor => "floor",
            Self::Measure => "measure",
            Self::Label => "label",
        }
    }
}

/// Actor or equipment marker on the plan.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkMarkerKind {
    #[default]
    Actor,
    Equipment,
}

impl MarkMarkerKind {
    pub fn parse(name: &str) -> Result<Self, CameraAppsError> {
        match name {
            "actor" => Ok(Self::Actor),
            "equipment" => Ok(Self::Equipment),
            other => Err(CameraAppsError::Invalid(format!("unknown camera_mark marker kind {other}"))),
        }
    }
}

/// One 2D top-down plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarkPlan {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_grid_m")]
    pub grid_m: f64,
    #[serde(default = "default_plan_m")]
    pub width_m: f64,
    #[serde(default = "default_plan_m")]
    pub height_m: f64,
}

fn default_grid_m() -> f64 {
    DEFAULT_GRID_M
}
fn default_plan_m() -> f64 {
    DEFAULT_PLAN_M
}

impl Default for MarkPlan {
    fn default() -> Self {
        Self { id: 0, name: String::new(), grid_m: DEFAULT_GRID_M, width_m: DEFAULT_PLAN_M, height_m: DEFAULT_PLAN_M }
    }
}

/// Zoom / pan / fit state of the Plan View.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarkViewport {
    #[serde(default = "default_zoom")]
    pub zoom: f64,
    #[serde(default)]
    pub pan_x_m: f64,
    #[serde(default)]
    pub pan_y_m: f64,
    #[serde(default = "default_true")]
    pub fit: bool,
}

fn default_zoom() -> f64 {
    1.0
}
fn default_true() -> bool {
    true
}

impl Default for MarkViewport {
    fn default() -> Self {
        Self { zoom: 1.0, pan_x_m: 0.0, pan_y_m: 0.0, fit: true }
    }
}

/// One plan element. Positions are stored in metres (plan §3.5).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkElement {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub plan_id: u64,
    #[serde(default)]
    pub kind: MarkElementKind,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub x_m: f64,
    #[serde(default)]
    pub y_m: f64,
    #[serde(default)]
    pub x2_m: f64,
    #[serde(default)]
    pub y2_m: f64,
    #[serde(default)]
    pub width_m: f64,
    #[serde(default)]
    pub height_m: f64,
    #[serde(default)]
    pub rotation_deg: f64,
    #[serde(default)]
    pub text: String,
    /// Library preset this element was placed from. `0` = none.
    #[serde(default)]
    pub library_id: u64,
}

/// Reusable Inventory preset.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkLibraryItem {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub kind: MarkElementKind,
    #[serde(default)]
    pub width_m: f64,
    #[serde(default)]
    pub height_m: f64,
    #[serde(default)]
    pub length_m: f64,
}

/// One keyframe of a camera path. Time is exact (R5.10).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkPathKey {
    #[serde(default)]
    pub time: Tick,
    #[serde(default)]
    pub x_m: f64,
    #[serde(default)]
    pub y_m: f64,
    #[serde(default)]
    pub z_m: f64,
    #[serde(default)]
    pub heading_deg: f64,
    #[serde(default)]
    pub focal_length_mm: f64,
}

/// A camera mark on the plan. Pose and lens follow Camera Entity conventions (F1).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MarkCamera {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub plan_id: u64,
    #[serde(default)]
    pub name: String,
    /// Optional F1 Camera Entity id. `0` = none.
    #[serde(default)]
    pub camera_id: u64,
    #[serde(default = "default_focal")]
    pub focal_length_mm: f64,
    #[serde(default = "default_sensor_w")]
    pub sensor_width_mm: f64,
    #[serde(default = "default_sensor_h")]
    pub sensor_height_mm: f64,
    #[serde(default)]
    pub x_m: f64,
    #[serde(default)]
    pub y_m: f64,
    #[serde(default)]
    pub z_m: f64,
    #[serde(default)]
    pub heading_deg: f64,
    #[serde(default)]
    pub pitch_deg: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub path: Vec<MarkPathKey>,
}

fn default_focal() -> f64 {
    DEFAULT_FOCAL_MM
}
fn default_sensor_w() -> f64 {
    DEFAULT_SENSOR_W_MM
}
fn default_sensor_h() -> f64 {
    DEFAULT_SENSOR_H_MM
}

impl Default for MarkCamera {
    fn default() -> Self {
        Self {
            id: 0,
            plan_id: 0,
            name: String::new(),
            camera_id: 0,
            focal_length_mm: DEFAULT_FOCAL_MM,
            sensor_width_mm: DEFAULT_SENSOR_W_MM,
            sensor_height_mm: DEFAULT_SENSOR_H_MM,
            x_m: 0.0,
            y_m: 0.0,
            z_m: 0.0,
            heading_deg: 0.0,
            pitch_deg: 0.0,
            path: Vec::new(),
        }
    }
}

/// Actor or equipment marker.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkMarker {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub plan_id: u64,
    #[serde(default)]
    pub kind: MarkMarkerKind,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub x_m: f64,
    #[serde(default)]
    pub y_m: f64,
}

/// Computed field-of-view cone on the plan (metres, degrees).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FovCone {
    pub origin_x_m: f64,
    pub origin_y_m: f64,
    pub heading_deg: f64,
    pub hfov_deg: f64,
    pub vfov_deg: f64,
    pub far_m: f64,
    pub left_x_m: f64,
    pub left_y_m: f64,
    pub right_x_m: f64,
    pub right_y_m: f64,
}

/// One shot-list row. Length is exact time (R5.10). Filled in CA4.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MarkShot {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub camera_id: u64,
    #[serde(default)]
    pub duration: Tick,
    #[serde(default)]
    pub notes: String,
}

/// Additive `Project.camera_mark` section.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CameraMarkProject {
    #[serde(default)]
    pub display_unit: DisplayUnit,
    #[serde(default)]
    pub active_plan: u64,
    #[serde(default)]
    pub viewport: MarkViewport,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plans: Vec<MarkPlan>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<MarkElement>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub library: Vec<MarkLibraryItem>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cameras: Vec<MarkCamera>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub markers: Vec<MarkMarker>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shots: Vec<MarkShot>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub storyboard: Vec<String>,
}

impl Default for CameraMarkProject {
    fn default() -> Self {
        Self {
            display_unit: DisplayUnit::Metres,
            active_plan: 0,
            viewport: MarkViewport::default(),
            plans: Vec::new(),
            elements: Vec::new(),
            library: Vec::new(),
            cameras: Vec::new(),
            markers: Vec::new(),
            shots: Vec::new(),
            storyboard: Vec::new(),
        }
    }
}

fn finite(v: f64) -> bool {
    v.is_finite()
}

fn check_name(name: &str) -> Result<(), CameraAppsError> {
    if name.chars().count() > MAX_NAME_CHARS {
        return Err(CameraAppsError::Invalid("camera_mark name is too long".into()));
    }
    Ok(())
}

fn check_len_positive(v: f64, what: &str) -> Result<(), CameraAppsError> {
    if !finite(v) || v <= 0.0 {
        return Err(CameraAppsError::Invalid(format!("{what} must be a positive finite number")));
    }
    Ok(())
}

/// Horizontal / vertical field of view in degrees from focal length and sensor size (millimetres).
pub fn fov_degrees(focal_length_mm: f64, sensor_width_mm: f64, sensor_height_mm: f64) -> Result<(f64, f64), CameraAppsError> {
    check_len_positive(focal_length_mm, "focal length")?;
    check_len_positive(sensor_width_mm, "sensor width")?;
    check_len_positive(sensor_height_mm, "sensor height")?;
    let hfov = 2.0 * (sensor_width_mm / (2.0 * focal_length_mm)).atan();
    let vfov = 2.0 * (sensor_height_mm / (2.0 * focal_length_mm)).atan();
    if !hfov.is_finite() || !vfov.is_finite() || hfov <= 0.0 || vfov <= 0.0 {
        return Err(CameraAppsError::Invalid("field of view is not a positive finite angle".into()));
    }
    Ok((hfov.to_degrees(), vfov.to_degrees()))
}

/// FOV cone of `camera` on the plan, `far_m` metres in front of the camera.
pub fn fov_cone(camera: &MarkCamera, far_m: f64) -> Result<FovCone, CameraAppsError> {
    check_len_positive(far_m, "FOV distance")?;
    if ![camera.x_m, camera.y_m, camera.heading_deg].iter().all(|v| finite(*v)) {
        return Err(CameraAppsError::Invalid("camera pose is not finite".into()));
    }
    let (hfov_deg, vfov_deg) = fov_degrees(camera.focal_length_mm, camera.sensor_width_mm, camera.sensor_height_mm)?;
    let heading = camera.heading_deg.to_radians();
    let half = (hfov_deg.to_radians()) * 0.5;
    let left = heading + half;
    let right = heading - half;
    Ok(FovCone {
        origin_x_m: camera.x_m,
        origin_y_m: camera.y_m,
        heading_deg: camera.heading_deg,
        hfov_deg,
        vfov_deg,
        far_m,
        left_x_m: camera.x_m + far_m * left.cos(),
        left_y_m: camera.y_m + far_m * left.sin(),
        right_x_m: camera.x_m + far_m * right.cos(),
        right_y_m: camera.y_m + far_m * right.sin(),
    })
}

/// Fit `plan` into a viewport of `view_w` × `view_h` pixels. Zoom is pixels per metre.
pub fn fit_viewport(plan: &MarkPlan, view_w: f64, view_h: f64) -> Result<MarkViewport, CameraAppsError> {
    check_len_positive(plan.width_m, "plan width")?;
    check_len_positive(plan.height_m, "plan height")?;
    check_len_positive(view_w, "view width")?;
    check_len_positive(view_h, "view height")?;
    let zoom = (view_w / plan.width_m).min(view_h / plan.height_m);
    if !zoom.is_finite() || zoom <= 0.0 {
        return Err(CameraAppsError::Invalid("fit zoom is not a positive finite number".into()));
    }
    Ok(MarkViewport { zoom: zoom.clamp(MIN_ZOOM, MAX_ZOOM), pan_x_m: 0.0, pan_y_m: 0.0, fit: true })
}

/// Multiply zoom by `factor`, clamped. Non-finite or non-positive factor is rejected.
pub fn zoom_viewport(view: &MarkViewport, factor: f64) -> Result<MarkViewport, CameraAppsError> {
    if !finite(factor) || factor <= 0.0 {
        return Err(CameraAppsError::Invalid("zoom factor must be a positive finite number".into()));
    }
    if !finite(view.zoom) || view.zoom <= 0.0 {
        return Err(CameraAppsError::Invalid("viewport zoom is invalid".into()));
    }
    let zoom = (view.zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
    Ok(MarkViewport { zoom, pan_x_m: view.pan_x_m, pan_y_m: view.pan_y_m, fit: false })
}

/// Convert a stored metre length into the display unit.
pub fn display_length(metres: f64, unit: DisplayUnit) -> Result<f64, CameraAppsError> {
    match unit {
        DisplayUnit::Metres => {
            if !finite(metres) {
                return Err(CameraAppsError::Invalid("length is not finite".into()));
            }
            Ok(metres)
        }
        DisplayUnit::Feet => metres_to_feet(metres),
    }
}

/// Convert a display-unit length back to metres.
pub fn store_length(value: f64, unit: DisplayUnit) -> Result<f64, CameraAppsError> {
    match unit {
        DisplayUnit::Metres => {
            if !finite(value) {
                return Err(CameraAppsError::Invalid("length is not finite".into()));
            }
            Ok(value)
        }
        DisplayUnit::Feet => feet_to_metres(value),
    }
}

/// Built-in Library presets (own names, not copied from a reference app).
pub fn default_library() -> Vec<MarkLibraryItem> {
    vec![
        MarkLibraryItem { id: 0, name: "Wall 4 m".into(), kind: MarkElementKind::Wall, width_m: 0.2, height_m: 0.2, length_m: 4.0 },
        MarkLibraryItem { id: 0, name: "Rail 6 m".into(), kind: MarkElementKind::Track, width_m: 0.4, height_m: 0.1, length_m: 6.0 },
        MarkLibraryItem { id: 0, name: "Road 8 m".into(), kind: MarkElementKind::Road, width_m: 3.0, height_m: 0.05, length_m: 8.0 },
        MarkLibraryItem { id: 0, name: "Sidewalk 4 m".into(), kind: MarkElementKind::Sidewalk, width_m: 1.5, height_m: 0.05, length_m: 4.0 },
        MarkLibraryItem { id: 0, name: "Floor 4×4 m".into(), kind: MarkElementKind::Floor, width_m: 4.0, height_m: 4.0, length_m: 4.0 },
        MarkLibraryItem { id: 0, name: "Measure 2 m".into(), kind: MarkElementKind::Measure, width_m: 0.0, height_m: 0.0, length_m: 2.0 },
        MarkLibraryItem { id: 0, name: "Label".into(), kind: MarkElementKind::Label, width_m: 0.0, height_m: 0.0, length_m: 0.0 },
    ]
}

impl CameraMarkProject {
    pub fn is_empty(&self) -> bool {
        self.display_unit == DisplayUnit::Metres
            && self.active_plan == 0
            && self.viewport == MarkViewport::default()
            && self.plans.is_empty()
            && self.elements.is_empty()
            && self.library.is_empty()
            && self.cameras.is_empty()
            && self.markers.is_empty()
            && self.shots.is_empty()
            && self.storyboard.is_empty()
    }

    pub fn validate(&self) -> Result<(), CameraAppsError> {
        if self.plans.len() > MAX_PLANS
            || self.elements.len() > MAX_ELEMENTS
            || self.cameras.len() > MAX_CAMERAS
            || self.markers.len() > MAX_MARKERS
            || self.library.len() > MAX_LIBRARY
        {
            return Err(CameraAppsError::Invalid("camera_mark collection exceeds the size limit".into()));
        }
        if !finite(self.viewport.zoom) || self.viewport.zoom <= 0.0 || !finite(self.viewport.pan_x_m) || !finite(self.viewport.pan_y_m) {
            return Err(CameraAppsError::Invalid("camera_mark viewport is invalid".into()));
        }
        for p in &self.plans {
            check_name(&p.name)?;
            if ![p.grid_m, p.width_m, p.height_m].iter().all(|v| finite(*v)) || p.grid_m <= 0.0 || p.width_m <= 0.0 || p.height_m <= 0.0 {
                return Err(CameraAppsError::Invalid("camera_mark plan size is invalid".into()));
            }
        }
        for e in &self.elements {
            check_name(&e.name)?;
            check_name(&e.text)?;
            if ![e.x_m, e.y_m, e.x2_m, e.y2_m, e.width_m, e.height_m, e.rotation_deg].iter().all(|v| finite(*v)) {
                return Err(CameraAppsError::Invalid("camera_mark element position is not finite".into()));
            }
        }
        for item in &self.library {
            check_name(&item.name)?;
            if ![item.width_m, item.height_m, item.length_m].iter().all(|v| finite(*v) && *v >= 0.0) {
                return Err(CameraAppsError::Invalid("camera_mark library size is invalid".into()));
            }
        }
        for c in &self.cameras {
            check_name(&c.name)?;
            if !c.focal_length_mm.is_finite() || c.focal_length_mm < 0.0 {
                return Err(CameraAppsError::Invalid("camera_mark camera focal length is invalid".into()));
            }
            if ![c.sensor_width_mm, c.sensor_height_mm, c.x_m, c.y_m, c.z_m, c.heading_deg, c.pitch_deg].iter().all(|v| finite(*v)) {
                return Err(CameraAppsError::Invalid("camera_mark camera pose or sensor is not finite".into()));
            }
            if c.sensor_width_mm < 0.0 || c.sensor_height_mm < 0.0 {
                return Err(CameraAppsError::Invalid("camera_mark camera sensor size is invalid".into()));
            }
            if c.path.len() > MAX_PATH_KEYS {
                return Err(CameraAppsError::Invalid("camera_mark camera path is too long".into()));
            }
            for k in &c.path {
                if k.time.0 < 0 {
                    return Err(CameraAppsError::Invalid("camera_mark path key time is negative".into()));
                }
                if ![k.x_m, k.y_m, k.z_m, k.heading_deg, k.focal_length_mm].iter().all(|v| finite(*v)) {
                    return Err(CameraAppsError::Invalid("camera_mark path key is not finite".into()));
                }
            }
        }
        for m in &self.markers {
            check_name(&m.name)?;
            if ![m.x_m, m.y_m].iter().all(|v| finite(*v)) {
                return Err(CameraAppsError::Invalid("camera_mark marker position is not finite".into()));
            }
        }
        for s in &self.shots {
            if s.duration.0 < 0 {
                return Err(CameraAppsError::Invalid("camera_mark shot duration is negative".into()));
            }
        }
        Ok(())
    }

    fn plan_exists(&self, plan_id: u64) -> bool {
        plan_id == 0 || self.plans.iter().any(|p| p.id == plan_id)
    }

    fn ensure_library(&mut self, alloc: &mut impl FnMut() -> u64) {
        if !self.library.is_empty() {
            return;
        }
        for mut item in default_library() {
            item.id = alloc();
            self.library.push(item);
        }
    }

    /// Add a plan. Empty name becomes `Plan N`. Seeds the Library on first use.
    pub fn add_plan(
        &mut self,
        name: String,
        grid_m: Option<f64>,
        width_m: Option<f64>,
        height_m: Option<f64>,
        alloc: &mut impl FnMut() -> u64,
    ) -> Result<u64, CameraAppsError> {
        if self.plans.len() >= MAX_PLANS {
            return Err(CameraAppsError::Invalid("too many camera_mark plans".into()));
        }
        check_name(&name)?;
        let grid = grid_m.unwrap_or(DEFAULT_GRID_M);
        let width = width_m.unwrap_or(DEFAULT_PLAN_M);
        let height = height_m.unwrap_or(DEFAULT_PLAN_M);
        check_len_positive(grid, "grid spacing")?;
        check_len_positive(width, "plan width")?;
        check_len_positive(height, "plan height")?;
        self.ensure_library(alloc);
        let id = alloc();
        let label = if name.is_empty() { format!("Plan {}", self.plans.len() + 1) } else { name };
        self.plans.push(MarkPlan { id, name: label, grid_m: grid, width_m: width, height_m: height });
        if self.active_plan == 0 {
            self.active_plan = id;
        }
        Ok(id)
    }

    fn resolve_plan(&mut self, plan_id: u64, alloc: &mut impl FnMut() -> u64) -> Result<u64, CameraAppsError> {
        if plan_id != 0 {
            if !self.plans.iter().any(|p| p.id == plan_id) {
                return Err(CameraAppsError::Invalid("unknown camera_mark plan id".into()));
            }
            return Ok(plan_id);
        }
        if self.active_plan != 0 && self.plans.iter().any(|p| p.id == self.active_plan) {
            return Ok(self.active_plan);
        }
        if let Some(first) = self.plans.first() {
            return Ok(first.id);
        }
        self.add_plan(String::new(), None, None, None, alloc)
    }

    pub fn add_element(&mut self, mut element: MarkElement, alloc: &mut impl FnMut() -> u64) -> Result<u64, CameraAppsError> {
        if self.elements.len() >= MAX_ELEMENTS {
            return Err(CameraAppsError::Invalid("too many camera_mark elements".into()));
        }
        check_name(&element.name)?;
        check_name(&element.text)?;
        if ![element.x_m, element.y_m, element.x2_m, element.y2_m, element.width_m, element.height_m, element.rotation_deg].iter().all(|v| finite(*v)) {
            return Err(CameraAppsError::Invalid("camera_mark element position is not finite".into()));
        }
        if element.library_id != 0 {
            let preset =
                self.library.iter().find(|i| i.id == element.library_id).ok_or_else(|| CameraAppsError::Invalid("unknown camera_mark library id".into()))?;
            element.kind = preset.kind;
            if element.name.is_empty() {
                element.name = preset.name.clone();
            }
            if element.width_m == 0.0 {
                element.width_m = preset.width_m;
            }
            if element.height_m == 0.0 {
                element.height_m = preset.height_m;
            }
            if element.x2_m == 0.0 && element.y2_m == 0.0 && preset.length_m > 0.0 {
                element.x2_m = element.x_m + preset.length_m;
                element.y2_m = element.y_m;
            }
        }
        element.plan_id = self.resolve_plan(element.plan_id, alloc)?;
        let id = if element.id == 0 { alloc() } else { element.id };
        if self.elements.iter().any(|e| e.id == id) {
            return Err(CameraAppsError::Invalid("camera_mark element id is already used".into()));
        }
        element.id = id;
        if element.name.is_empty() {
            element.name = element.kind.as_str().to_string();
        }
        self.elements.push(element);
        Ok(id)
    }

    pub fn set_element(&mut self, id: u64, patch: &MarkElement) -> Result<(), CameraAppsError> {
        if id == 0 {
            return Err(CameraAppsError::Invalid("camera_mark element id is missing".into()));
        }
        if patch.plan_id != 0 && !self.plan_exists(patch.plan_id) {
            return Err(CameraAppsError::Invalid("unknown camera_mark plan id".into()));
        }
        let slot = self.elements.iter_mut().find(|e| e.id == id).ok_or_else(|| CameraAppsError::Invalid("unknown camera_mark element id".into()))?;
        if ![patch.x_m, patch.y_m, patch.x2_m, patch.y2_m, patch.width_m, patch.height_m, patch.rotation_deg].iter().all(|v| finite(*v)) {
            return Err(CameraAppsError::Invalid("camera_mark element position is not finite".into()));
        }
        check_name(&patch.name)?;
        check_name(&patch.text)?;
        if patch.plan_id != 0 {
            slot.plan_id = patch.plan_id;
        }
        slot.kind = patch.kind;
        if !patch.name.is_empty() {
            slot.name = patch.name.clone();
        }
        slot.x_m = patch.x_m;
        slot.y_m = patch.y_m;
        slot.x2_m = patch.x2_m;
        slot.y2_m = patch.y2_m;
        slot.width_m = patch.width_m;
        slot.height_m = patch.height_m;
        slot.rotation_deg = patch.rotation_deg;
        slot.text = patch.text.clone();
        if patch.library_id != 0 {
            slot.library_id = patch.library_id;
        }
        Ok(())
    }

    pub fn remove_element(&mut self, id: u64) -> Result<(), CameraAppsError> {
        if id == 0 {
            return Err(CameraAppsError::Invalid("camera_mark element id is missing".into()));
        }
        let before = self.elements.len();
        self.elements.retain(|e| e.id != id);
        if self.elements.len() == before {
            return Err(CameraAppsError::Invalid("unknown camera_mark element id".into()));
        }
        Ok(())
    }

    pub fn add_camera(&mut self, mut camera: MarkCamera, alloc: &mut impl FnMut() -> u64) -> Result<u64, CameraAppsError> {
        if self.cameras.len() >= MAX_CAMERAS {
            return Err(CameraAppsError::Invalid("too many camera_mark cameras".into()));
        }
        check_name(&camera.name)?;
        check_len_positive(camera.focal_length_mm, "focal length")?;
        check_len_positive(camera.sensor_width_mm, "sensor width")?;
        check_len_positive(camera.sensor_height_mm, "sensor height")?;
        if ![camera.x_m, camera.y_m, camera.z_m, camera.heading_deg, camera.pitch_deg].iter().all(|v| finite(*v)) {
            return Err(CameraAppsError::Invalid("camera pose is not finite".into()));
        }
        if camera.path.len() > MAX_PATH_KEYS {
            return Err(CameraAppsError::Invalid("camera_mark camera path is too long".into()));
        }
        for k in &camera.path {
            if k.time.0 < 0 || ![k.x_m, k.y_m, k.z_m, k.heading_deg, k.focal_length_mm].iter().all(|v| finite(*v)) {
                return Err(CameraAppsError::Invalid("camera_mark path key is invalid".into()));
            }
        }
        camera.plan_id = self.resolve_plan(camera.plan_id, alloc)?;
        let id = if camera.id == 0 { alloc() } else { camera.id };
        if self.cameras.iter().any(|c| c.id == id) {
            return Err(CameraAppsError::Invalid("camera_mark camera id is already used".into()));
        }
        camera.id = id;
        if camera.name.is_empty() {
            camera.name = format!("Camera {id}");
        }
        let _ = fov_cone(&camera, DEFAULT_FOV_FAR_M)?;
        self.cameras.push(camera);
        Ok(id)
    }

    pub fn set_camera(&mut self, id: u64, patch: &MarkCamera) -> Result<(), CameraAppsError> {
        if id == 0 {
            return Err(CameraAppsError::Invalid("camera_mark camera id is missing".into()));
        }
        if patch.plan_id != 0 && !self.plan_exists(patch.plan_id) {
            return Err(CameraAppsError::Invalid("unknown camera_mark plan id".into()));
        }
        check_name(&patch.name)?;
        check_len_positive(patch.focal_length_mm, "focal length")?;
        check_len_positive(patch.sensor_width_mm, "sensor width")?;
        check_len_positive(patch.sensor_height_mm, "sensor height")?;
        if ![patch.x_m, patch.y_m, patch.z_m, patch.heading_deg, patch.pitch_deg].iter().all(|v| finite(*v)) {
            return Err(CameraAppsError::Invalid("camera pose is not finite".into()));
        }
        if patch.path.len() > MAX_PATH_KEYS {
            return Err(CameraAppsError::Invalid("camera_mark camera path is too long".into()));
        }
        let slot = self.cameras.iter_mut().find(|c| c.id == id).ok_or_else(|| CameraAppsError::Invalid("unknown camera_mark camera id".into()))?;
        if patch.plan_id != 0 {
            slot.plan_id = patch.plan_id;
        }
        if !patch.name.is_empty() {
            slot.name = patch.name.clone();
        }
        if patch.camera_id != 0 {
            slot.camera_id = patch.camera_id;
        }
        slot.focal_length_mm = patch.focal_length_mm;
        slot.sensor_width_mm = patch.sensor_width_mm;
        slot.sensor_height_mm = patch.sensor_height_mm;
        slot.x_m = patch.x_m;
        slot.y_m = patch.y_m;
        slot.z_m = patch.z_m;
        slot.heading_deg = patch.heading_deg;
        slot.pitch_deg = patch.pitch_deg;
        slot.path = patch.path.clone();
        let _ = fov_cone(slot, DEFAULT_FOV_FAR_M)?;
        Ok(())
    }

    pub fn add_marker(&mut self, mut marker: MarkMarker, alloc: &mut impl FnMut() -> u64) -> Result<u64, CameraAppsError> {
        if self.markers.len() >= MAX_MARKERS {
            return Err(CameraAppsError::Invalid("too many camera_mark markers".into()));
        }
        check_name(&marker.name)?;
        if ![marker.x_m, marker.y_m].iter().all(|v| finite(*v)) {
            return Err(CameraAppsError::Invalid("camera_mark marker position is not finite".into()));
        }
        marker.plan_id = self.resolve_plan(marker.plan_id, alloc)?;
        let id = if marker.id == 0 { alloc() } else { marker.id };
        if self.markers.iter().any(|m| m.id == id) {
            return Err(CameraAppsError::Invalid("camera_mark marker id is already used".into()));
        }
        marker.id = id;
        if marker.name.is_empty() {
            marker.name = match marker.kind {
                MarkMarkerKind::Actor => format!("Actor {id}"),
                MarkMarkerKind::Equipment => format!("Equipment {id}"),
            };
        }
        self.markers.push(marker);
        Ok(id)
    }

    pub fn set_viewport(&mut self, viewport: MarkViewport) -> Result<(), CameraAppsError> {
        if !finite(viewport.zoom) || viewport.zoom <= 0.0 || !finite(viewport.pan_x_m) || !finite(viewport.pan_y_m) {
            return Err(CameraAppsError::Invalid("camera_mark viewport is invalid".into()));
        }
        self.viewport = MarkViewport { zoom: viewport.zoom.clamp(MIN_ZOOM, MAX_ZOOM), pan_x_m: viewport.pan_x_m, pan_y_m: viewport.pan_y_m, fit: viewport.fit };
        Ok(())
    }

    pub fn set_display_unit(&mut self, unit: DisplayUnit) {
        self.display_unit = unit;
    }

    /// Import a `camera_mark` JSON document. `merge` overlays provided fields.
    pub fn import_json(&mut self, raw: &str, merge: bool) -> Result<(), CameraAppsError> {
        if raw.len() > MAX_IMPORT_BYTES {
            return Err(CameraAppsError::Invalid("camera_mark JSON is too large".into()));
        }
        let value: serde_json::Value = serde_json::from_str(raw).map_err(|e| CameraAppsError::Invalid(format!("malformed camera_mark JSON: {e}")))?;
        self.import_value(&value, merge)
    }

    pub fn import_value(&mut self, value: &serde_json::Value, merge: bool) -> Result<(), CameraAppsError> {
        if !value.is_object() {
            return Err(CameraAppsError::Invalid("camera_mark JSON must be an object".into()));
        }
        let incoming: CameraMarkProject =
            serde_json::from_value(value.clone()).map_err(|e| CameraAppsError::Invalid(format!("malformed camera_mark JSON: {e}")))?;
        incoming.validate()?;
        if merge {
            if value.get("display_unit").is_some() {
                self.display_unit = incoming.display_unit;
            }
            if value.get("active_plan").is_some() {
                self.active_plan = incoming.active_plan;
            }
            if value.get("viewport").is_some() {
                self.set_viewport(incoming.viewport)?;
            }
            if value.get("plans").is_some() {
                self.plans = incoming.plans;
            }
            if value.get("elements").is_some() {
                self.elements = incoming.elements;
            }
            if value.get("library").is_some() {
                self.library = incoming.library;
            }
            if value.get("cameras").is_some() {
                self.cameras = incoming.cameras;
            }
            if value.get("markers").is_some() {
                self.markers = incoming.markers;
            }
            if value.get("shots").is_some() {
                self.shots = incoming.shots;
            }
            if value.get("storyboard").is_some() {
                self.storyboard = incoming.storyboard;
            }
        } else {
            *self = incoming;
        }
        self.validate()
    }

    /// Snapshot used by the plan/state query, including computed FOV cones.
    pub fn snapshot(&self) -> Result<serde_json::Value, CameraAppsError> {
        self.validate()?;
        let mut cameras = Vec::new();
        for c in &self.cameras {
            let mut row = serde_json::to_value(c).map_err(|e| CameraAppsError::Invalid(e.to_string()))?;
            if c.focal_length_mm > 0.0
                && c.sensor_width_mm > 0.0
                && c.sensor_height_mm > 0.0
                && let Ok(cone) = fov_cone(c, DEFAULT_FOV_FAR_M)
                && let Some(obj) = row.as_object_mut()
            {
                obj.insert("fov".into(), serde_json::to_value(cone).map_err(|e| CameraAppsError::Invalid(e.to_string()))?);
            }
            cameras.push(row);
        }
        Ok(serde_json::json!({
            "display_unit": self.display_unit,
            "active_plan": self.active_plan,
            "viewport": self.viewport,
            "plans": self.plans,
            "elements": self.elements,
            "library": self.library,
            "cameras": cameras,
            "markers": self.markers,
            "shots": self.shots,
            "storyboard": self.storyboard,
        }))
    }
}
