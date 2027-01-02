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
//! - [`repeater`]: the Cloner, `count` copies placed by a layout (line, grid, circle, spiral, seeded random scatter) with compounding steps; `Repeater::progress` times
//!   each copy by its stagger rank.
//! - [`effector`]: field/falloff weights (linear, radial, index, repeatable random) that change those copies; strength, phase and the falloff
//!   curve can be keyed over time ([`effector::EffectorKey`]).
//! - [`extrude`]: 3D text extrusion, closed outline contours to a capped, optionally bevelled triangle mesh.
//! - [`particles`]: the basic particle emitter (N-7): seeded, closed-form in time, size and colour curves.
//! - [`trim`]: trim path, a start/end/offset window on a [`MotionPath`], wrapping on closed paths.
//!
//! Nothing here reads files, uses the clock or a random generator, so every machine computes the same
//! values (determinism rule G-8). Errors are values, never panics.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod effector;
pub mod error;
pub mod extrude;
pub mod limits;
pub mod particles;
pub mod path;
pub mod repeater;
pub mod stagger;
pub mod trim;

pub use effector::{Delta, Effector, EffectorKey, Falloff, Field, phase_at, sample_keys};
pub use error::MotionError;
pub use extrude::{ExtrudeParams, ExtrudedMesh, extrude};
pub use particles::{Area as ParticleArea, Emitter as ParticleEmitter, Floor as ParticleFloor, Particle, Shape as ParticleShape};
pub use path::{BakedKey, MotionPath, PathEase, Waypoint};
pub use repeater::{Instance, Layout, Repeater};
pub use stagger::{StaggerOrder, unit_progress, unit_rank};
pub use trim::{Span, TrimPath};
