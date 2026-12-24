// SPDX-License-Identifier: GPL-3.0-or-later
//! AASF and AATF container headers (GY/T 363-2023 annex A, tables A.1 to A.7).

use crate::error::{Error, Result};
use crate::tables::{ChannelConfig, sampling_frequency};
use cfa4_bitstream::BitReader;

/// `syncword` of an AATF frame (table A.4): twelve one bits.
pub const AATF_SYNCWORD: u32 = 0xFFF;

/// `audio_codec_id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecId {
    /// 1: lossless audio coding (decoded as in chapter 8 of GB/T 33475.3-2018, not implemented here).
    Lossless,
    /// 2: general bit rate audio coding.
    GeneralBitRate,
}

/// `coding_profile`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodingProfile {
    /// 0: basic framework (channel signals).
    Basic,
    /// 1: object metadata coding framework.
    Object,
    /// 2: FOA / HOA data coding framework.
    Hoa,
}

/// `nn_type`: the neural-network configuration of the general bit rate coder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NnType {
    /// 0: basic configuration.
    Basic,
    /// 1: low-complexity configuration.
    LowComplexity,
}

/// The configuration that follows the profile fields of both container headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    /// Profile 0: a channel layout from table A.8.
    Channels(ChannelConfig),
    /// Profile 1 without sound bed: `object_channel_number` + 1 objects at `bitrate_index_per_channel`.
    Objects { objects: u32, bitrate_index_per_channel: u8 },
    /// Profile 1 with sound bed: a layout plus `object_channel_number` + 1 objects.
    BedAndObjects { bed: ChannelConfig, bed_bitrate_index: u8, objects: u32, bitrate_index_per_channel: u8 },
    /// Profile 2: `order` + 1 is the ambisonics order N (so the field 0 is FOA), with (N + 1)^2 channels; the
    /// field's `order` value is kept.
    Hoa { order: u8 },
}

/// The decoded fields of an AASF header or an AATF frame header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StreamHeader {
    /// Always [`CodecId::GeneralBitRate`] in this decoder (lossless is rejected).
    pub codec_id: CodecId,
    /// `anc_data_index`: an auxiliary data block exists.
    pub anc_data: bool,
    /// `nn_type`.
    pub nn_type: NnType,
    /// `coding_profile`.
    pub profile: CodingProfile,
    /// Sampling frequency in Hz (table A.9).
    pub sampling_frequency: u32,
    /// Bits per input sample: 16 or 24 (`resolution`).
    pub resolution_bits: u8,
    /// Channel / object / HOA configuration.
    pub layout: Layout,
    /// `bitrate_index` (absent for the object profile, which signals per-channel indices in the layout).
    pub bitrate_index: Option<u8>,
    /// Total bit rate in kbit/s resolved through tables A.10 to A.20 where the layout is a table layout.
    pub bitrate_kbps: Option<u32>,
}

impl StreamHeader {
    /// Number of coded channels of the layout (objects are counted one channel each).
    pub fn channels(&self) -> u32 {
        match self.layout {
            Layout::Channels(c) => c.channels(),
            Layout::Objects { objects, .. } => objects,
            Layout::BedAndObjects { bed, objects, .. } => bed.channels().saturating_add(objects),
            Layout::Hoa { order } => (u32::from(order) + 2).pow(2),
        }
    }
}

/// Fields that only the AASF header carries.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AasfHeader {
    /// `aasf_id`.
    pub id: u32,
    /// `header_size` as written (the standard does not define what it counts; `header_bytes` is the
    /// length actually read, rounded up to a whole byte, and is what a caller should skip).
    pub header_size: u32,
    /// `raw_stream_length`, read as 32 bits as in table A.2 (the semantics text says 16 bits).
    pub raw_stream_length: u32,
    /// The stream configuration.
    pub stream: StreamHeader,
    /// Offset of the first raw data block after the byte-aligned header.
    pub header_bytes: usize,
}

/// A parsed AATF frame header.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AatfHeader {
    /// The stream configuration.
    pub stream: StreamHeader,
    /// `crc_check` of `aatf_error_check()`; the CRC polynomial is not given in GY/T 363-2023 (it refers to
    /// GB/T 33475.3-2018), so the value is returned and not verified.
    pub header_crc: u8,
    /// `crc_check` of `frame_error_check()` read directly after the header for the general bit rate coder.
    pub frame_crc: u8,
    /// Offset of the raw data block (byte aligned) from the start of the frame.
    pub payload_offset: usize,
}

fn layout_and_rates(r: &mut BitReader<'_>, profile: CodingProfile) -> Result<Layout> {
    Ok(match profile {
        CodingProfile::Basic => {
            let idx = r.read_bits(7)? as u8;
            Layout::Channels(ChannelConfig::from_index(idx).ok_or(Error::Malformed("reserved channel_number_index"))?)
        }
        CodingProfile::Object => {
            let bed_type = r.read_bits(2)?;
            match bed_type {
                0 => {
                    let objects = r.read_bits(7)? + 1;
                    let rate = r.read_bits(4)? as u8;
                    Layout::Objects { objects, bitrate_index_per_channel: rate }
                }
                1 => {
                    let idx = r.read_bits(7)? as u8;
                    let bed = ChannelConfig::from_index(idx).ok_or(Error::Malformed("reserved channel_number_index"))?;
                    let bed_bitrate_index = r.read_bits(4)? as u8;
                    let objects = r.read_bits(7)? + 1;
                    let rate = r.read_bits(4)? as u8;
                    Layout::BedAndObjects { bed, bed_bitrate_index, objects, bitrate_index_per_channel: rate }
                }
                _ => return Err(Error::Malformed("reserved soundBedType")),
            }
        }
        CodingProfile::Hoa => Layout::Hoa { order: r.read_bits(4)? as u8 },
    })
}

fn profile_of(v: u32) -> Result<CodingProfile> {
    match v {
        0 => Ok(CodingProfile::Basic),
        1 => Ok(CodingProfile::Object),
        2 => Ok(CodingProfile::Hoa),
        _ => Err(Error::Malformed("reserved coding_profile")),
    }
}

fn nn_of(v: u32) -> Result<NnType> {
    match v {
        0 => Ok(NnType::Basic),
        1 => Ok(NnType::LowComplexity),
        _ => Err(Error::Malformed("reserved nn_type")),
    }
}

fn resolution_of(v: u32) -> Result<u8> {
    match v {
        1 => Ok(16),
        2 => Ok(24),
        _ => Err(Error::Malformed("reserved resolution")),
    }
}

/// The table layout whose bit rate table applies to `layout`, if any.
fn table_layout(layout: &Layout) -> Option<ChannelConfig> {
    match *layout {
        Layout::Channels(c) => Some(c),
        Layout::Hoa { order } => match order {
            0 => Some(ChannelConfig::Foa),
            1 => Some(ChannelConfig::Hoa2),
            2 => Some(ChannelConfig::Hoa3),
            _ => None,
        },
        _ => None,
    }
}

fn finish(
    anc_data: bool,
    nn_type: NnType,
    profile: CodingProfile,
    sampling_frequency: u32,
    resolution_bits: u8,
    layout: Layout,
    bitrate_index: Option<u8>,
) -> Result<StreamHeader> {
    let bitrate_kbps = match (bitrate_index, table_layout(&layout)) {
        (Some(i), Some(c)) => Some(c.bitrate_kbps(i).ok_or(Error::Malformed("reserved bitrate_index"))?),
        _ => None,
    };
    Ok(StreamHeader { codec_id: CodecId::GeneralBitRate, anc_data, nn_type, profile, sampling_frequency, resolution_bits, layout, bitrate_index, bitrate_kbps })
}

/// Parses `aasf_header()` (table A.2). Only `audio_codec_id == 2` is decoded.
pub fn parse_aasf_header(data: &[u8]) -> Result<AasfHeader> {
    let mut r = BitReader::new(data);
    let id = r.read_bits(32)?;
    let header_size = r.read_bits(24)?;
    let raw_stream_length = r.read_bits(32)?;
    let codec = r.read_bits(4)?;
    if codec != 2 {
        return Err(if codec == 1 {
            Error::Unsupported("lossless audio coding (chapter 8 of GB/T 33475.3-2018)")
        } else {
            Error::Malformed("reserved audio_codec_id")
        });
    }
    let resolution = resolution_of(r.read_bits(2)?)?;
    let nn_type = nn_of(r.read_bits(3)?)?;
    let profile = profile_of(r.read_bits(3)?)?;
    let anc_data = r.read_bit()?;
    let layout = layout_and_rates(&mut r, profile)?;
    let fs_index = r.read_bits(4)? as u8;
    let fs = sampling_frequency(fs_index).ok_or(Error::Malformed("reserved sampling_frequency_index"))?;
    let bitrate_index = if profile != CodingProfile::Object { Some(r.read_bits(4)? as u8) } else { None };
    r.byte_align();
    let header_bytes = r.byte_pos();
    let stream = finish(anc_data, nn_type, profile, fs, resolution, layout, bitrate_index)?;
    Ok(AasfHeader { id, header_size, raw_stream_length, stream, header_bytes })
}

/// Parses one `aatf_frame()` header (tables A.4, A.6 and A.7) for the general bit rate coder.
pub fn parse_aatf_header(data: &[u8]) -> Result<AatfHeader> {
    let mut r = BitReader::new(data);
    if r.read_bits(12)? != AATF_SYNCWORD {
        return Err(Error::Malformed("AATF syncword not found"));
    }
    let codec = r.read_bits(4)?;
    if codec != 2 {
        return Err(if codec == 1 {
            Error::Unsupported("lossless audio coding (chapter 8 of GB/T 33475.3-2018)")
        } else {
            Error::Malformed("reserved audio_codec_id")
        });
    }
    let anc_data = r.read_bit()?;
    let nn_type = nn_of(r.read_bits(3)?)?;
    let profile = profile_of(r.read_bits(3)?)?;
    let fs_index = r.read_bits(4)? as u8;
    let fs = sampling_frequency(fs_index).ok_or(Error::Malformed("reserved sampling_frequency_index"))?;
    // audio_codec_id == 2: no raw_frame_length; aatf_error_check follows.
    let header_crc = r.read_bits(8)? as u8;
    let layout = layout_and_rates(&mut r, profile)?;
    let resolution = resolution_of(r.read_bits(2)?)?;
    let bitrate_index = if profile != CodingProfile::Object { Some(r.read_bits(4)? as u8) } else { None };
    let frame_crc = r.read_bits(8)? as u8;
    r.byte_align();
    let payload_offset = r.byte_pos();
    let stream = finish(anc_data, nn_type, profile, fs, resolution, layout, bitrate_index)?;
    Ok(AatfHeader { stream, header_crc, frame_crc, payload_offset })
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_bitstream::BitWriter;

    fn aatf(profile: u32, layout_bits: &[(u32, u32)], fs: u32, res: u32, bitrate: Option<u32>) -> Vec<u8> {
        let mut w = BitWriter::new();
        w.write_bits(AATF_SYNCWORD, 12);
        w.write_bits(2, 4);
        w.write_bits(0, 1);
        w.write_bits(0, 3);
        w.write_bits(profile, 3);
        w.write_bits(fs, 4);
        w.write_bits(0xA5, 8);
        for &(v, n) in layout_bits {
            w.write_bits(v, n);
        }
        w.write_bits(res, 2);
        if let Some(b) = bitrate {
            w.write_bits(b, 4);
        }
        w.write_bits(0x3C, 8);
        let mut v = w.finish();
        v.extend_from_slice(&[0u8; 4]);
        v
    }

    #[test]
    fn aatf_stereo_48k() {
        let b = aatf(0, &[(1, 7)], 2, 2, Some(6));
        let h = parse_aatf_header(&b).expect("header");
        assert_eq!(h.stream.layout, Layout::Channels(ChannelConfig::Stereo));
        assert_eq!(h.stream.sampling_frequency, 48_000);
        assert_eq!(h.stream.resolution_bits, 24);
        assert_eq!(h.stream.bitrate_kbps, Some(128));
        assert_eq!(h.stream.channels(), 2);
        assert_eq!((h.header_crc, h.frame_crc), (0xA5, 0x3C));
        assert_eq!(h.payload_offset, 7);
    }

    #[test]
    fn aatf_hoa_and_objects() {
        let h = parse_aatf_header(&aatf(2, &[(2, 4)], 1, 1, Some(5))).expect("hoa");
        assert_eq!(h.stream.layout, Layout::Hoa { order: 2 });
        assert_eq!(h.stream.channels(), 16);
        let h = parse_aatf_header(&aatf(1, &[(0, 2), (4, 7), (7, 4)], 3, 1, None)).expect("objects");
        assert_eq!(h.stream.layout, Layout::Objects { objects: 5, bitrate_index_per_channel: 7 });
        assert_eq!(h.stream.bitrate_index, None);
    }

    #[test]
    fn rejects_bad_input_without_panic() {
        assert!(parse_aatf_header(&[]).is_err());
        assert!(parse_aatf_header(&[0xFF, 0xF1]).is_err()); // lossless
        assert!(parse_aatf_header(&[0x12, 0x34, 0x56, 0x78, 0x9A, 0xBC, 0xDE, 0xF0]).is_err());
        let mut b = aatf(0, &[(0x7f, 7)], 2, 2, Some(1));
        assert!(parse_aatf_header(&b).is_err()); // reserved channel_number_index
        b.truncate(5);
        assert!(parse_aatf_header(&b).is_err());
        for seed in 0..2000u32 {
            let mut x = seed.wrapping_mul(2_654_435_761).wrapping_add(1);
            let data: Vec<u8> = (0..16)
                .map(|_| {
                    x ^= x << 13;
                    x ^= x >> 17;
                    x ^= x << 5;
                    x as u8
                })
                .collect();
            let _ = parse_aatf_header(&data);
            let _ = parse_aasf_header(&data);
        }
    }

    #[test]
    fn aasf_header_round_trip() {
        let mut w = BitWriter::new();
        w.write_bits(0x4156_3341, 32);
        w.write_bits(20, 24);
        w.write_bits(1000, 32);
        w.write_bits(2, 4);
        w.write_bits(1, 2); // resolution
        w.write_bits(1, 3); // nn_type
        w.write_bits(0, 3); // profile
        w.write_bits(0, 1); // anc
        w.write_bits(2, 7); // 5.1
        w.write_bits(0, 4); // fs index: 192 kHz
        w.write_bits(3, 4); // bitrate index: 384
        let mut b = w.finish();
        b.extend_from_slice(&[0u8; 2]);
        let h = parse_aasf_header(&b).expect("header");
        assert_eq!(h.stream.nn_type, NnType::LowComplexity);
        assert_eq!(h.stream.sampling_frequency, 192_000);
        assert_eq!(h.stream.bitrate_kbps, Some(384));
        assert_eq!(h.raw_stream_length, 1000);
        assert_eq!(h.header_bytes, 15);
    }

    #[test]
    fn tables() {
        assert_eq!(ChannelConfig::Mono.bitrate_kbps(0), None);
        assert_eq!(ChannelConfig::Surround712.bitrate_kbps(4), Some(768));
        assert_eq!(ChannelConfig::Surround514.bitrate_kbps(6), None);
        assert_eq!(ChannelConfig::Hoa3.codec_format(), 3);
        assert_eq!(ChannelConfig::from_index(4), None);
    }
}
