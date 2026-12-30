//! Hard limits: every size that comes from a recipe or a project is checked against these.

/// Most waypoints of one path.
pub const MAX_WAYPOINTS: usize = 256;
/// Most keyframes one bake may produce.
pub const MAX_BAKE_KEYS: usize = 1025;
/// Coordinates beyond this are rejected (pixels; far outside any frame).
pub const MAX_COORD: f64 = 1_000_000.0;
/// Subdivisions of one cubic segment for the arc-length table.
pub const SEGMENT_STEPS: usize = 32;
/// Most units (characters, words) one stagger run may time.
pub const MAX_UNITS: usize = 100_000;
/// Most copies one repeater may make.
pub const MAX_COPIES: usize = 10_000;
/// Most points one trimmed path may be sampled into.
pub const MAX_TRIM_POINTS: usize = 4097;
/// Most full turns of a spiral layout (either direction).
pub const MAX_SPIRAL_TURNS: f64 = 1_000.0;
/// Most keyframes of one effector.
pub const MAX_EFFECTOR_KEYS: usize = 64;
/// Most particles one frame of an emitter may return (N-7).
pub const MAX_PARTICLES: usize = 20_000;
/// Highest birth rate of an emitter, particles per second.
pub const MAX_RATE: f64 = 1000.0;
/// Strongest air resistance of an emitter, per second.
pub const MAX_DRAG: f64 = 20.0;
/// Longest particle lifetime, seconds.
pub const MAX_LIFE: f64 = 3600.0;
