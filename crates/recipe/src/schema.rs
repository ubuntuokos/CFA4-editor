//! The recipe schema (version 2; version 1 files are still read).
//!
//! All times are exact [`Tick`]s. Parameter values are finite numbers, never times. A recipe is
//! pure data: it names targets (slots such as `title` or `media` that the caller binds to real
//! layers later) and describes how their properties move; it contains no code, no expressions and no
//! external references.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// The newest schema version this crate reads and writes.
pub const SCHEMA_VERSION: u32 = 3;
/// The oldest one it still reads. Versions 2 and 3 only add optional fields and variants (J-4, J-6; the
/// free cubic Bezier ease); a recipe that uses one of them must say the version that introduced it.
pub const MIN_SCHEMA_VERSION: u32 = 1;

/// What this engine can apply, by name: the strings a recipe may list in `compat.requires`.
pub const FEATURES: &[&str] = &[
    "easing.sine",
    "easing.expo",
    "easing.circ",
    "easing.back",
    "easing.elastic",
    "easing.bounce",
    "easing.influence",
    "easing.cubic_bezier",
    "path.handles",
    "property.anchor",
    "property.shutter_angle",
    "property.position_path",
    "property.basic_3d",
];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe {
    pub schema_version: u32,
    /// Stable identity across versions: lowercase slug, e.g. `soft-title-rise`.
    pub id: String,
    pub name: String,
    pub category: Category,
    pub summary: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Length of the whole recipe.
    pub duration: Tick,
    #[serde(default)]
    pub parameters: Vec<Parameter>,
    pub steps: Vec<Step>,
    pub license: LicenseRecord,
    pub provenance: Provenance,
    /// What a CFA4 needs in order to apply this recipe (schema 2, J-6). Absent = nothing special.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub compat: Option<Compat>,
}

/// The compatibility record of a recipe (J-6): the oldest CFA4 it works with and the engine
/// features it uses. A CFA4 that lacks one lists the recipe but refuses to apply it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Compat {
    /// `major.minor.patch` of the oldest CFA4 version that applies the recipe.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_app_version: Option<String>,
    /// Names from [`FEATURES`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub requires: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Opening,
    Outro,
    Transition,
    Typography,
    Camera,
    Rhythm,
    Effects,
    Interaction,
    UiEntrance,
    Data,
}

impl Category {
    pub fn as_str(self) -> &'static str {
        match self {
            Category::Opening => "opening",
            Category::Outro => "outro",
            Category::Transition => "transition",
            Category::Typography => "typography",
            Category::Camera => "camera",
            Category::Rhythm => "rhythm",
            Category::Effects => "effects",
            Category::Interaction => "interaction",
            Category::UiEntrance => "ui_entrance",
            Category::Data => "data",
        }
    }
}

/// A named value the user can change when a recipe is applied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Parameter {
    pub name: String,
    pub label: String,
    pub kind: ParamKind,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ParamKind {
    Number { min: f64, max: f64, default: f64 },
    Duration { min: Tick, max: Tick, default: Tick },
    Toggle { default: bool },
    Choice { options: Vec<String>, default: String },
}

/// One timed motion on one target.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Step {
    /// Slot name the step animates.
    pub target: String,
    /// Start inside the recipe.
    pub start: Tick,
    pub duration: Tick,
    pub property: Property,
    /// At least one key (none for `position_path`); times are relative to the step start and strictly increasing.
    #[serde(default)]
    pub keys: Vec<Key>,
    /// The curve a `position_path` step walks along (schema 2, J-4); absent for every other property.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<PathSpec>,
    /// The mask a `mask_shape` step makes (schema 3); absent for every other property.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mask: Option<MaskSpec>,
}

/// A mask shape (schema 3): drawn once on the clip's Opacity effect when the clip has no mask yet;
/// the `mask_feather`, `mask_opacity` and `mask_expansion` steps then animate it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MaskSpec {
    pub shape: MaskShape,
    /// Centre in clip pixels.
    pub center: [f64; 2],
    /// Width and height in pixels (an ellipse's full axes).
    pub size: [f64; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MaskShape {
    Ellipse,
    Rect,
}

/// A curved motion path: waypoints joined by a smooth curve, walked from the step's start to its
/// end. The engine bakes it into position keyframes (`cfa4-motion`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PathSpec {
    /// 2 to [`crate::limits::MAX_PATH_POINTS`] points, `[x, y]` in pixels.
    pub points: Vec<[f64; 2]>,
    /// How the speed along the path changes over the step.
    #[serde(default)]
    pub ease: PathEase,
    /// Spline handles (schema 3): one entry per point, `[in_x, in_y, out_x, out_y]` as offsets from
    /// the point in pixels (`handle_in` points back, `handle_out` forward), or `null` for the
    /// automatic smooth handles of that point. Absent: every point is automatic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handles: Option<Vec<Option<[f64; 4]>>>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PathEase {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Property {
    PositionX,
    PositionY,
    ScaleX,
    ScaleY,
    Rotation,
    Opacity,
    Blur,
    /// The anchor point (schema 2, J-4), in pixels.
    AnchorX,
    AnchorY,
    /// Motion-blur shutter angle in degrees (schema 2, J-4).
    ShutterAngle,
    /// A curved path for the position (schema 2, J-4); the step carries `path`, not keys.
    PositionPath,
    /// The Basic 3D effect (schema 2, J-8): swivel and tilt in degrees, distance to the image.
    Swivel,
    Tilt,
    Distance,
    /// A mask drawn on the clip (schema 3); the step carries `mask`, not keys.
    MaskShape,
    /// The first mask's feather in pixels, opacity (0..1) and expansion in pixels (schema 3).
    MaskFeather,
    MaskOpacity,
    MaskExpansion,
}

impl Property {
    pub fn as_str(self) -> &'static str {
        match self {
            Property::PositionX => "position_x",
            Property::PositionY => "position_y",
            Property::ScaleX => "scale_x",
            Property::ScaleY => "scale_y",
            Property::Rotation => "rotation",
            Property::Opacity => "opacity",
            Property::Blur => "blur",
            Property::AnchorX => "anchor_x",
            Property::AnchorY => "anchor_y",
            Property::ShutterAngle => "shutter_angle",
            Property::PositionPath => "position_path",
            Property::Swivel => "swivel",
            Property::Tilt => "tilt",
            Property::Distance => "distance",
            Property::MaskShape => "mask_shape",
            Property::MaskFeather => "mask_feather",
            Property::MaskOpacity => "mask_opacity",
            Property::MaskExpansion => "mask_expansion",
        }
    }

    /// Whether the property needs schema version 2.
    pub fn needs_v2(self) -> bool {
        matches!(
            self,
            Property::AnchorX | Property::AnchorY | Property::ShutterAngle | Property::PositionPath | Property::Swivel | Property::Tilt | Property::Distance
        )
    }

    /// Whether the property needs schema version 3.
    pub fn needs_v3(self) -> bool {
        matches!(self, Property::MaskShape | Property::MaskFeather | Property::MaskOpacity | Property::MaskExpansion)
    }

    /// Inclusive range of values the property may take.
    pub fn range(self) -> (f64, f64) {
        match self {
            Property::Opacity => (0.0, 1.0),
            Property::Blur => (0.0, 1000.0),
            Property::ScaleX | Property::ScaleY => (-100.0, 100.0),
            Property::Rotation => (-36_000.0, 36_000.0),
            Property::PositionX | Property::PositionY | Property::AnchorX | Property::AnchorY | Property::PositionPath => (-100_000.0, 100_000.0),
            Property::ShutterAngle => (0.0, 360.0),
            Property::Swivel | Property::Tilt => (-90.0, 90.0),
            Property::Distance => (-10_000.0, 10_000.0),
            Property::MaskShape => (0.0, 0.0),
            Property::MaskFeather => (0.0, 2_000.0),
            Property::MaskOpacity => (0.0, 1.0),
            Property::MaskExpansion => (-2_000.0, 2_000.0),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    /// Time relative to the step start.
    pub at: Tick,
    pub value: Value,
    #[serde(default)]
    pub easing: Easing,
    /// Custom ease (schema 2, J-4): how far the curve's handles reach, `[leaving the previous key,
    /// arriving at this key]`, each in 0.01..=1 of the segment's length. Only with `ease_in_out`;
    /// the default handles reach one third.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub influence: Option<[f64; 2]>,
    /// Free cubic Bezier (schema 3), `[x1, y1, x2, y2]` as in CSS `cubic-bezier`: `x1` and `x2` in 0..=1,
    /// `y1` and `y2` in -2..=3 (below 0 or above 1 overshoots). Only with the easing `cubic_bezier`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<[f64; 4]>,
}

/// A literal number or a reference to a [`Parameter`] resolved when the recipe is applied.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Value {
    Literal(f64),
    Param { param: String },
}

/// How the value moves from the previous key to this one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Easing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    /// Keep the previous value until this key, then jump.
    Hold,
    // Presets of the native editor (schema 2, J-4); each shapes the whole segment arriving at the key.
    Sine,
    Expo,
    Circ,
    /// Passes the value by about 10 % and settles back (native `Overshoot`).
    Back,
    Elastic,
    Bounce,
    /// A free cubic Bezier (schema 3); the key carries `curve`.
    CubicBezier,
}

impl Easing {
    /// Whether the easing needs schema version 2.
    pub fn needs_v2(self) -> bool {
        matches!(self, Easing::Sine | Easing::Expo | Easing::Circ | Easing::Back | Easing::Elastic | Easing::Bounce)
    }

    /// Whether the easing needs schema version 3.
    pub fn needs_v3(self) -> bool {
        self == Easing::CubicBezier
    }
}

/// Where a recipe may come from and under what terms.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LicenseRecord {
    /// SPDX identifier from the open list in [`crate::validate::ALLOWED_LICENSES`].
    pub spdx: String,
    /// Where the recipe text comes from (a person, a project, a public specification).
    pub source: String,
    /// Required text for licences that demand attribution.
    #[serde(default)]
    pub attribution: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub origin: Origin,
    pub author: String,
    #[serde(default)]
    pub note: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Origin {
    /// Written for CFA4.
    Own,
    /// Taken from a source with an open licence.
    Imported,
    /// Made by the user.
    UserMade,
}

impl Origin {
    pub fn as_str(self) -> &'static str {
        match self {
            Origin::Own => "own",
            Origin::Imported => "imported",
            Origin::UserMade => "user_made",
        }
    }
}
