//! SMPTE Extensible Time Label (TLX), CFA4-SMPTE-GAP-002 SG-03 (`docs/plans/CFA4-SMPTE-GAP-002.md`).
//!
//! A TLX is a set of optional items (PTP timestamp, media count, media unit interval, unique
//! source id, source name, ST 12 time code) that labels one media unit. This crate holds:
//!
//! - the item model and its JSON form ([`Tlx::from_json`], [`Tlx::to_json`]); unknown items and
//!   unknown item attributes are kept, as the format is extensible;
//! - the profile checks of RP 2120-3 ([`profile`]);
//! - the conversions to exact CFA4 time ([`convert`]): ST 12 and media count to and from
//!   `cfa4_time::Tick`, PTP time to and from ticks.
//!
//! Clean-room: the structure and the value limits follow the informative JSON schemas of
//! `SMPTE/smpte-32nf-tlx` (BSD-3-Clause, `tlx-smpte-items` and `tlx-smpte-profiles`); no standard
//! text is copied. Every input is hostile (`docs/rules/never-crash.md`): no panics, bounded
//! sizes, every range checked.

#![forbid(unsafe_code)]

pub mod convert;
mod item;
pub mod profile;

pub use item::{MediaCount, MediaUnitInterval, PtpTimestamp, Rational, SourceName, St12, Tlx, UniqueSourceId};

/// Why a TLX was refused.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct TlxError(pub String);

/// Largest JSON text [`Tlx::from_json`] reads (bytes).
pub const MAX_JSON_BYTES: usize = 1 << 20;

pub(crate) fn err<T>(msg: impl Into<String>) -> Result<T, TlxError> {
    Err(TlxError(msg.into()))
}
