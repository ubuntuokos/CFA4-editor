//! The recipe schema (version 1).
//!
//! All times are exact [`Tick`]s. Parameter values are finite numbers, never times. A recipe is
//! pure data: it names targets (slots such as `title` or `media` that the caller binds to real
//! layers later) and describes how their properties move; it contains no code, no expressions and no
//! external references.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

/// The only schema version this crate reads.
pub const SCHEMA_VERSION: u32 = 1;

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
    /// At least one key; times are relative to the step start and strictly increasing.
    pub keys: Vec<Key>,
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
        }
    }

    /// Inclusive range of values the property may take.
    pub fn range(self) -> (f64, f64) {
        match self {
            Property::Opacity => (0.0, 1.0),
            Property::Blur => (0.0, 1000.0),
            Property::ScaleX | Property::ScaleY => (-100.0, 100.0),
            Property::Rotation => (-36_000.0, 36_000.0),
            Property::PositionX | Property::PositionY => (-100_000.0, 100_000.0),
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
