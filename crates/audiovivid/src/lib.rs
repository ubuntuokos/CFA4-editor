// SPDX-License-Identifier: GPL-3.0-or-later
//! Pure-Rust Audio Vivid (GY/T 363-2023, T/UWA 009.1) decoder, first stage.
//!
//! See the README for what is and is not implemented.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod bwe;
mod error;
mod fdns;
mod grouping;
mod header;
mod hoa;
mod imdct;
mod multichannel;
mod nn;
mod nn_tables;
mod quant;
mod range;
mod spectrum;
mod stereo;
mod tables;
mod tns;

pub use bwe::{
    BweConfig, BweSide, Whitening, bwe_decode, bwe_enabled_mono, bwe_enabled_multi, bwe_enabled_stereo, hoa_config, mono_config, multi_config,
    parse_bwe_side_bits, stereo_config, target_energy,
};
pub use error::{Error, Result};
pub use fdns::{LPC_ORDER, dequantize_lsf, inverse_fdns, lpc_envelope, lsf_to_lpc, parse_fd_shaping_side_bits};
pub use grouping::{GroupInfo, inverse_grouping, parse_group_bits};
pub use header::{AATF_SYNCWORD, AasfHeader, AatfHeader, CodecId, CodingProfile, Layout, NnType, StreamHeader, parse_aasf_header, parse_aatf_header};
pub use hoa::{
    HoaAllocation, HoaGroup, HoaPair, HoaSide, N_SFB_HOA_LBR, hoa_coefficients, hoa_group_chans, hoa_inverse_dmx, hoa_split_bytes, hoa_synthesize,
    parse_hoa_side_bits,
};
pub use imdct::{Synthesis, WindowType, frame_window};
pub use multichannel::{
    MC_ILD_CODEBOOK, McAllocation, McPair, McSide, SAFE_BYTES, lfe_bytes, mc_bit_allocation, mc_upmix, pair_channels, pair_index_bits, parse_mc_side_bits,
};
pub use nn::{base_network, context_network};
pub use quant::{QcSideInfo, base_table_index, feature_scale, feature_scale_lc, nf_param, parse_qc_bits};
pub use range::RangeDecoder;
pub use spectrum::{FRAME_LEN, decode_channel};
pub use stereo::{StereoSide, available_bits, inverse_ild, ms_upmix, parse_stereo_side_bits, stereo_channel_bytes};
pub use tables::{ChannelConfig, sampling_frequency};
pub use tns::{TnsFilter, TnsInfo, inverse_tns, parse_tns_side_bits};
