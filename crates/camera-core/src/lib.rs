//! Camera Core for CFA4 (CFA4-CAMERA-INTELLIGENCE-001 F1 / F2 / F6).
//!
//! Low-level (L1): types, units, validation, adapter traits, tracking quality,
//! calibration and marker detection, multi-camera registry, clock sync and
//! multi-view fusion. No UI dependencies (R5.9). The engine wires the existing
//! 2D trackers in `cfa4-render` (L3) and the `tcsync` / `st2110` / `capture`
//! clock primitives (L0/L1).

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
pub mod board;
pub mod calib;
pub mod clock;
pub mod commands;
pub mod devices;
pub mod entity;
pub mod fusion;
pub mod homography;
pub mod ids;
pub mod image;
pub mod linalg;
pub mod metrics;
pub mod multicam;
pub mod pinhole;
pub mod pnp;
pub use pnp::solve_pnp_planar;
pub mod project;
pub mod synth;
pub mod tag36h11;
pub mod tracking;
pub mod traits;
pub mod units;
pub mod validate;

pub use adapters::*;
pub use apply::*;
pub use apriltag::*;
pub use board::*;
pub use calib::*;
pub use clock::*;
pub use commands::*;
pub use devices::*;
pub use entity::*;
pub use fusion::*;
pub use homography::Homography;
pub use ids::*;
pub use image::*;
pub use metrics::*;
pub use multicam::*;
pub use pinhole::*;
pub use tracking::*;
pub use traits::*;
pub use units::*;
pub use validate::{Checked, validate_entity, validate_project};

// convenience re-export of time type
pub use cfa4_time::Tick;
