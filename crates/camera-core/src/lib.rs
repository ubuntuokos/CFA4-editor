//! Camera Core for CFA4 (CFA4-CAMERA-INTELLIGENCE-001 F1).
//!
//! Low-level (L2): types, units, validation, adapter traits and engine command I/O.
//! No UI dependencies (R5.9).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CameraError {
    #[error("invalid camera data: {0}")]
    Invalid(String),
}

pub mod commands;
pub mod entity;
pub mod ids;
pub mod project;
pub mod traits;
pub mod units;
pub mod validate;

pub use commands::*;
pub use entity::*;
pub use ids::*;

pub use traits::*;
pub use units::*;
pub use validate::{Checked, validate_entity, validate_project};

// convenience re-export of time type
pub use cfa4_time::Tick;
