//! Active Format Description and Bar Data (SMPTE ST 2016-1), CFA4-SMPTE-GAP-002 SZ-D
//! (`docs/plans/CFA4-SMPTE-GAP-002.md`, chapter B).
//!
//! AFD is a 4-bit code that says what the active image is inside a 4:3 or 16:9 coded frame;
//! Bar Data gives the exact bars when the code alone cannot. This crate holds:
//!
//! - the code model and the AFD information byte ([`Afd`], [`AfdCode`], [`ActiveFormat`]);
//! - Bar Data and its five-byte coding ([`BarData`]);
//! - the geometry: the line numbering of the production formats and the active image rectangle
//!   ([`VideoFormat`], [`active_image`]).
//!
//! The ancillary data packet of ST 2016-3 (DID/SDID, parity, checksum) and the KLV coding of
//! ST 2016-5 are not here; the packet belongs to `cfa4-anc` (DECKLINK F3.1), which can carry the
//! bytes this crate makes.
//!
//! Written from the public document's section and table numbers; no text of the standard is
//! reproduced. Every input is hostile (`docs/rules/never-crash.md`): no panics, every range
//! checked, every decode total.

#![forbid(unsafe_code)]

mod afd;
mod bars;
mod geometry;

pub use afd::{ActiveFormat, Afd, AfdCode, AltCentre, ImageAspect, Placement};
pub use bars::BarData;
pub use geometry::{ActiveImage, Rect, VideoFormat, active_image};

/// Why a value, byte or geometry was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AfdError {
    /// An AFD code above 15.
    #[error("AFD code {0} does not fit 4 bits")]
    CodeRange(u8),
    /// A reserved bit of an information or flags byte is set.
    #[error("reserved bits set in the {0} byte")]
    ReservedBits(&'static str),
    /// The bar flags are not one pair (top and bottom, or left and right) or none.
    #[error("bar data flags {0:#06b} are not a single top/bottom or left/right pair")]
    BarFlags(u8),
    /// A bar value does not fit 14 bits.
    #[error("bar value {0} does not fit 14 bits")]
    BarValue(u32),
    /// A bar value field lacks its `11` marker bits.
    #[error("bar value field {0:#06x} has no marker bits")]
    BarMarker(u16),
    /// A bar line or pixel number is not a line or pixel of the video format.
    #[error("bar position {0} is outside the video format")]
    BarPosition(i64),
    /// The bars leave no active image.
    #[error("the bars leave no active image")]
    EmptyImage,
    /// A bar size is larger than the frame.
    #[error("bar size {0} is larger than the frame")]
    BarSize(u32),
}
