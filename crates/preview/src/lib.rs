//! Preview planning for recipes and motion (F3): which quality to render at, what it costs, when a
//! cached preview is still valid, how two variants are compared, and how a preview failure is kept
//! away from the engine.
//!
//! The editor already renders previews into a content-addressed folder (`cfa4-engine`, `previews.rs`:
//! segments named by content hash, yellow/red cost estimate from `cfa4_render::preview`, playback at a
//! reduced scale). This crate adds the missing planning layer on top as pure functions: no file, clock,
//! GPU or random access, so every machine decides the same (determinism rule G-8). All time is
//! [`cfa4_time::Tick`] (R5.10).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod adaptive;
pub mod compare;
pub mod error;
pub mod isolate;
pub mod key;
pub mod quality;

pub use adaptive::{AdaptiveState, DeviceClass, choose};
pub use compare::ComparePlan;
pub use error::PreviewError;
pub use isolate::{PreviewFailure, run_isolated};
pub use key::PreviewKey;
pub use quality::{Quality, estimate_render_time};
