//! Clean-room H.266/VVC bitstream parsing (ITU-T H.266 | ISO/IEC 23090-3).
//!
//! This is the Rust parser and detector of ADR 0013 / VVC-02. It decodes no pictures: the
//! decoding runs in the `cfa4-vvc-decode` helper (VVdeC). Here: NAL unit headers, access-unit
//! splitting of Annex B streams, random-access and non-reference detection, the `vvcC` record of
//! ISO/IEC 14496-15 and the sequence parameter set up to the bit depth.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod config;
pub mod field;
pub mod mp4;
pub mod nal;
pub mod poc;
pub mod sps;

pub use config::VvcConfig;
pub use field::{Parity, field_parity};
pub use nal::{
    AccessUnit, NalHeader, NalType, access_unit_ranges, annexb_access_units, is_disposable, is_random_access, length_prefixed_to_annexb, split_access_units,
};
pub use sps::{ChromaFormat, Sps};

/// Errors from parsing a VVC bitstream. Never a panic.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("truncated {0}")]
    Truncated(&'static str),
    #[error("invalid {0}")]
    Invalid(&'static str),
    #[error("bitstream: {0}")]
    Bits(#[from] cfa4_bitstream::BitError),
    #[error("unsupported VVC stream: {0}")]
    Unsupported(&'static str),
}

pub type Result<T> = std::result::Result<T, Error>;

/// Quick check: does `data` look like a VVC Annex B stream? True when the first NAL units are
/// valid VVC NAL units, an SPS parses and a coded slice follows. A HEVC or AVC stream fails the
/// NAL header rules or the SPS parse; it never passes on the 2-byte header alone.
pub fn detect_annexb(data: &[u8]) -> bool {
    let head = data.get(..data.len().min(1 << 20)).unwrap_or(data);
    let mut saw_sps = false;
    for nal in cfa4_bitstream::annexb_nals(head).into_iter().take(64) {
        let Ok(h) = NalHeader::parse(nal) else { return false };
        match h.nal_type {
            NalType::Sps => match Sps::parse(nal) {
                Ok(_) => saw_sps = true,
                Err(_) => return false,
            },
            t if t.is_vcl() => return saw_sps,
            NalType::Reserved(_) | NalType::Unspecified(_) => return false,
            _ => {}
        }
    }
    false
}
