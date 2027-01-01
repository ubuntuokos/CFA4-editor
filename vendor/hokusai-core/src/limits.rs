// SPDX-License-Identifier: MIT OR Apache-2.0
//! CFA4 addition: bounds on the work and the numbers of one input event. A brush file is
//! untrusted input, and upstream 0.3.0 has no upper bound on the dabs it lays per event.

/// Dabs of one event. The mypaint-brushes set peaks at about 353 000 on a full 8K diagonal jump.
pub const MAX_DABS_PER_EVENT: u32 = 500_000;
/// Sum of `(2 * radius + 2)²` over the dabs and smudge samples of one event: roughly the pixels
/// visited. The heaviest mypaint-brushes preset (`classic/fur`) reaches about 6e8 on a very fast
/// stroke (100 px per 8 ms on 4K); every other one stays under 2e8.
pub const MAX_DAB_AREA_PER_EVENT: f64 = 1.0e9;
/// Largest accepted pointer coordinate.
pub const MAX_COORDINATE: f32 = 1.0e6;
/// Largest dab centre the engine may compute (pointer plus brush offsets).
pub const MAX_DAB_COORDINATE: f32 = 1.0e7;

/// Why an event was refused. The brush state and the surface may be half updated: the caller
/// discards the whole stroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StrokeError {
    #[error("pointer input is not finite or out of range")]
    InvalidInput,
    #[error("the brush asks for more work than one input event may do")]
    TooMuchWork,
    #[error("the brush settings move the dab out of range")]
    OutOfRange,
}
