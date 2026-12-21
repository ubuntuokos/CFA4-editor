// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure-Rust AC-4 (ETSI TS 103 190) decoder, first stage.
//!
//! See the README for what is and is not implemented.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod asf;
mod decoder;
mod error;
mod huffman;
mod imdct;
mod tables;
#[cfg(test)]
mod testenc;
mod toc;

pub use decoder::{Decoder, Frame};
pub use error::{Error, Result};
pub use toc::{ChannelMode, Presentation, SubstreamInfo, Toc, crc16, frame_len_base, parse_toc, split_syncframe};
