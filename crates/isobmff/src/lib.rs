//! Clean-room ISO Base Media File Format (MP4, ISO/IEC 14496-12/14/15) and QuickTime (MOV) support.
//!
//! - **Demux:** [`open`] parses box headers plus `moov` (and `moof` for fragmented files) from a
//!   [`ByteSource`] and builds per-track [`Sample`] tables; media data is read on demand with
//!   [`Mp4File::read_sample`].
//! - **Mux:** [`Mp4Writer`] writes progressive MP4/MOV (optionally faststart);
//!   [`FragmentedWriter`] writes fragmented MP4.
//!
//! See the crate README for supported boxes and limitations.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod bytes;
mod cenc;
mod codec;
mod concat;
mod demux;
mod dts_uhd;
mod error;
mod mux;
mod source;

pub use bytes::FourCc;
pub use cenc::CencConfig;
pub use codec::{
    AacConfig, ApvConfig, AudioParams, Av1Config, AvcConfig, BitRate, CleanAperture, CodecConfig, ColorInfo, FieldInfo, FlacConfig, HevcConfig, HevcNalArray,
    MasteringDisplay, OpusConfig, PcmConfig, SampleEntry, TimecodeConfig, VideoParams, VpcConfig, parse_asc,
};
pub use concat::{MAX_PARTS, concat};
pub use demux::{Chapter, Edit, Metadata, Mp4File, Sample, SampleGroup, Track, TrackKind, open};
pub use dts_uhd::DtsUhdConfig;
pub use error::{Error, Result};
pub use mux::{
    Brand, Cover, CoverFormat, FragmentedWriter, MAX_CHAPTER_TITLE_BYTES, MAX_CHAPTERS, MAX_COVER_BYTES, Mp4Writer, TrackConfig, WriteSample, WriterOptions,
    replace_chapters,
};
pub use source::ByteSource;
