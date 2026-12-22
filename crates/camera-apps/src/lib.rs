//! Camera applications (CFA4-CAMERA-APPS-001).
//!
//! Three modules — [`ctrl`], [`track`] and [`mark`] — hold the additive project
//! sections and the engine command ids. Camera Entity data stays in
//! `cfa4-camera-core` (F1); this crate does not duplicate it.
//!
//! CA5 fills CAM-TRACK: session/job state, F2/F3 solve wiring, scene handoff and
//! JSON/CSV export. CAM-CTRL and CAM-MARK stay at the CA1 skeleton.
//!
//! Layer: L1, same as `camera-core` and `project`, so the document model can
//! store the sections without an upward edge (R5.9).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use thiserror::Error;

pub mod commands;
pub mod ctrl;
pub mod export;
pub mod mark;
pub mod pgm;
pub mod solve;
pub mod track;
pub mod units;

pub use commands::{CTRL_COMMANDS, MARK_COMMANDS, TRACK_COMMANDS, all_command_ids};
pub use ctrl::CameraCtrlProject;
pub use export::{export_csv, export_json};
pub use mark::CameraMarkProject;
pub use solve::{SolveOutcome, SolveRequest, apply_outcome, calibrate_sequence, solve, track_sequence};
pub use track::CameraTrackProject;
pub use units::{DisplayUnit, feet_to_metres, metres_to_feet};

/// Re-export so callers keep using Camera Entity from F1, not a copy.
pub use cfa4_camera_core::{CameraEntity, CameraId, CameraProject};
pub use cfa4_time::Tick;

#[derive(Debug, Error, PartialEq)]
pub enum CameraAppsError {
    #[error("invalid camera-apps data: {0}")]
    Invalid(String),
}

/// English engine error used by CA1 mutating commands that later phases still fill in.
pub const CA1_NOT_IMPLEMENTED: &str = "this camera-apps command is not implemented in the CA1 skeleton";
