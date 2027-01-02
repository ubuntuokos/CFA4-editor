//! CFA4 Lottie reader (plan CFA4-TITLE-CREDITS-001, chapter 21, C26a).
//!
//! [`parse`] reads a Lottie JSON document into a checked [`model::Animation`], [`dotlottie`]
//! picks the animation of a dotLottie manifest, and [`eval::frame`] evaluates an animation at a
//! frame into a tree of paths and paints that the renderer draws. Written from the public Lottie
//! specification only; expressions and effects are never run.

pub mod dotlottie;
pub mod eval;
pub mod model;
mod parse;

pub use model::Animation;
pub use parse::parse;

/// Largest Lottie JSON file read (21.7).
pub const MAX_FILE_BYTES: usize = 32 * 1024 * 1024;
/// Most layers in the whole animation, precomps included.
pub const MAX_LAYERS: usize = 10_000;
/// Most keyframes of one property.
pub const MAX_KEYS: usize = 100_000;
/// Most path vertices in the whole animation.
pub const MAX_VERTICES: usize = 1_000_000;
/// Deepest precomp nesting.
pub const MAX_PRECOMP_DEPTH: usize = 16;
/// Longest parent chain.
pub const MAX_PARENT_CHAIN: usize = 64;
/// Most repeater copies.
pub const MAX_REPEAT: usize = 1000;
/// Deepest shape-group nesting (bounds the recursion on hostile input).
pub const MAX_GROUP_DEPTH: usize = 32;
/// Longest text kept from a text layer or a name.
pub const MAX_TEXT_CHARS: usize = 10_000;
/// Largest embedded image (decoded bytes).
pub const MAX_IMAGE_BYTES: usize = 16 * 1024 * 1024;

/// Why a Lottie file could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    TooLarge { bytes: usize },
    Json(String),
    NotLottie(String),
    Limit(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::TooLarge { bytes } => write!(f, "the Lottie file is too large ({bytes} bytes, at most {MAX_FILE_BYTES})"),
            Error::Json(e) => write!(f, "the Lottie file is not valid JSON: {e}"),
            Error::NotLottie(e) => write!(f, "this is not a Lottie animation: {e}"),
            Error::Limit(e) => write!(f, "the Lottie animation is too large: {e}"),
        }
    }
}

impl std::error::Error for Error {}

/// Something in the file CFA4 does not draw (the rest still draws).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Warning {
    /// Where: a layer name (and shape item) path.
    pub at: String,
    pub message: String,
}

/// A parsed animation with what was left out.
#[derive(Debug, Clone, PartialEq)]
pub struct Parsed {
    pub animation: Animation,
    pub warnings: Vec<Warning>,
}

#[cfg(test)]
mod tests;
