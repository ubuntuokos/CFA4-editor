// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure-Rust Audio Vivid (GY/T 363-2023, T/UWA 009.1) decoder, first stage.
//!
//! See the README for what is and is not implemented.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod error;
mod header;
mod tables;

pub use error::{Error, Result};
pub use header::{AATF_SYNCWORD, AasfHeader, AatfHeader, CodecId, CodingProfile, Layout, NnType, StreamHeader, parse_aasf_header, parse_aatf_header};
pub use tables::{ChannelConfig, sampling_frequency};
