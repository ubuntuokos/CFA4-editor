//! Camera Core for CFA4 (CFA4-CAMERA-INTELLIGENCE-001 F1/F5).
//!
//! Low-level (L1): types, units, validation, adapter traits, engine command I/O
//! and versioned tracking exchange (JSON/CSV). No UI dependencies (R5.9).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CameraError {
    #[error("invalid camera data: {0}")]
    Invalid(String),
}

pub mod commands;
pub mod entity;
pub mod exchange;
pub mod ids;
pub mod project;
pub mod traits;
pub mod units;
pub mod validate;

pub use commands::*;
pub use entity::*;
pub use exchange::{ExchangeError, ExchangeFormat, ExchangeReport, ExportResult, ImportResult, export_document, format_catalog, import_document, roundtrip};
pub use ids::*;

pub use traits::*;
pub use units::*;
pub use validate::{Checked, validate_entity, validate_project};

// convenience re-export of time type
pub use cfa4_time::Tick;
