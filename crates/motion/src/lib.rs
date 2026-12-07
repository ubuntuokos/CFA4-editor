//! Motion primitives that the editor does not have yet (F2, rule C-6: only what is missing).
//!
//! The editor already animates anchor, position, scale, rotation, opacity, shutter-angle motion blur
//! and masks with keyframes and a set of easing curves (`cfa4-project`). What it lacks, and what this
//! crate adds as pure, deterministic functions of [`cfa4_time::Tick`] and numbers:
//!
//! - [`path`]: a curved motion path through waypoints, walked at constant speed, that is *baked into
//!   ordinary position keyframes*. The project model and the renderer do not change: the result is
//!   native, editable keyframes.
//! - [`stagger`]: per-unit (character, word, line) start offsets for text motion, as exact tick
//!   arithmetic. Drawing the units is the typography phase (F6b); this is only the timing.
//!
//! Nothing here reads files, uses the clock or a random generator, so every machine computes the same
//! values (determinism rule G-8). Errors are values, never panics.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod error;
pub mod limits;
pub mod path;
pub mod stagger;

pub use error::MotionError;
pub use path::{BakedKey, MotionPath, PathEase, Waypoint};
pub use stagger::{StaggerOrder, unit_progress, unit_rank};
