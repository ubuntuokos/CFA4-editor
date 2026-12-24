//! CFA4-LINEART-001, phase L1: the core of the animated line-art layer.
//!
//! Pure calculation (time in, drawing data out), no DOM, no I/O, no `unsafe`, no panics
//! (`docs/plans/CFA4-LINEART-001.md` IV.1). The maths is a Rust port of `lib/motion.ts`,
//! `lib/gait.ts`, `lib/daynight.ts` and `lib/ink.ts` of
//! <https://github.com/jdhruv14/line-art-animation> (commit `f9be4688`, MIT, Copyright (c) 2026
//! JDhruv14; see `LICENSE-line-art-animation`). The port is held to the original's numbers by
//! `tests/reference.rs`, which reads `docs/plans/CFA4-LINEART-001/lineart-reference.json`.
//!
//! * [`motion`]: easing, seeded random, springs, pendulums, wind, keyed sequences and curves.
//! * [`gait`]: the walk, shuffle and run solver (a planted foot never slides).
//! * [`daynight`]: the time-of-day palette.
//! * [`figures`]: the L3 figures (own design), as lists of drawing primitives.
//! * [`ink`]: figure-space geometry and the path data of the pen drawing primitives.
//!
//! Time here is figure time in seconds and phase in cycles (`f64`), as in the original; the
//! caller maps `cfa4_time::Tick` to it (the renderer, L3, owns that conversion).

pub mod daynight;
pub mod gait;
pub mod figures;
pub mod ink;
pub mod motion;

/// A 2-D point in figure or scene units.
pub type Vec2 = [f64; 2];
