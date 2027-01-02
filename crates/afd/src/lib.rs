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
//! The ST 2016-3 packet content lives in [`anc`] (DECKLINK F3.4.1: the eight user data words
//! of the packet, mapped to [`Afd`] and [`BarData`]); the carrier packet, its parity and checksum
//! belong to `cfa4-anc`. [`track`] keeps the AFD of a recording as change points and reads and
//! writes the `<media>.afd.json` side file (F3.4.2–F3.4.3). The KLV coding of ST 2016-5 is not
//! here.
//!
//! Written from the public document's section and table numbers; no text of the standard is
//! reproduced. Every input is hostile (`docs/rules/never-crash.md`): no panics, every range
//! checked, every decode total.

#![forbid(unsafe_code)]

mod afd;
pub mod anc;
mod bars;
mod geometry;
pub mod track;

pub use afd::{ActiveFormat, Afd, AfdCode, AltCentre, ImageAspect, Placement};
pub use bars::BarData;
pub use geometry::{ActiveImage, Rect, VideoFormat, active_image};
pub use track::{AfdTrack, TrackError};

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
    /// An AFD packet whose data count is not 8.
    #[error("AFD packet has {0} user data words instead of 8")]
    DataCount(usize),
    /// The bars leave no active image.
    #[error("the bars leave no active image")]
    EmptyImage,
    /// A bar size is larger than the frame.
    #[error("bar size {0} is larger than the frame")]
    BarSize(u32),
}
