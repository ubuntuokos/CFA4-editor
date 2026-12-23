//! Camera Core for CFA4 (CFA4-CAMERA-INTELLIGENCE-001 F1 / F2 / F3 / F5 / F6).
//!
//! Low-level (L1): types, units, validation, adapter traits, tracking quality,
//! calibration, marker detection and sparse SfM reconstruction. No UI
//! dependencies (R5.9). The engine wires the existing 2D trackers in
//! `cfa4-render` (L3).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CameraError {
    #[error("invalid camera data: {0}")]
    Invalid(String),
}

pub mod adapters;
pub mod apply;
pub mod apriltag;
pub mod ba;
pub mod board;
pub mod calib;
pub mod clock;
pub mod commands;
pub mod devices;
pub mod entity;
pub mod essential;
pub mod fusion;
pub mod homography;
pub mod exchange;
pub mod ids;
pub mod image;
pub mod linalg;
pub mod metrics;
pub mod multicam;
pub mod pinhole;
pub mod pnp;
pub use pnp::{solve_pnp, solve_pnp_planar, solve_pnp_ransac};
pub mod project;
pub mod sfm;
pub mod synth;
pub mod tag36h11;
pub mod tracking;
pub mod traits;
pub mod triangulate;
pub mod units;
pub mod validate;

pub use adapters::*;
pub use apply::*;
pub use apriltag::*;
pub use ba::*;
pub use board::*;
pub use calib::*;
pub use clock::*;
pub use commands::*;
pub use devices::*;
pub use entity::*;
pub use essential::*;
pub use fusion::*;
pub use homography::Homography;
pub use exchange::{ExchangeError, ExchangeFormat, ExchangeReport, ExportResult, ImportResult, export_document, format_catalog, import_document, roundtrip};
pub use ids::*;
pub use image::*;
pub use metrics::*;
pub use multicam::*;
pub use pinhole::*;
pub use sfm::*;
pub use tracking::*;
pub use traits::*;
pub use triangulate::*;
pub use units::*;
pub use validate::{Checked, validate_entity, validate_project};

// convenience re-export of time type
pub use cfa4_time::Tick;
