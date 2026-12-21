// SPDX-License-Identifier: GPL-3.0-or-later
//! Frame structure of ETSI TS 103 190-1 clause 4.2.1 to 4.2.3: sync frame,
//! `raw_ac4_frame()` and `ac4_toc()` with its presentation and substream info.

use crate::error::{Error, Result};
use cfa4_bitstream::BitReader;

/// Upper bounds that keep hostile streams from allocating without limit.
const MAX_PRESENTATIONS: usize = 64;
const MAX_SUBSTREAMS: usize = 256;
const MAX_ADD_EMDF: usize = 64;

/// `variable_bits(n)` (clause 4.2.2).
pub(crate) fn variable_bits(br: &mut BitReader<'_>, n: u32) -> Result<u32> {
    let mut value: u32 = 0;
    loop {
        value = value.checked_add(br.read_bits(n)?).ok_or(Error::Malformed("variable_bits overflow"))?;
        if !br.read_flag()? {
            return Ok(value);
        }
        value = value.checked_shl(n).and_then(|v| v.checked_add(1 << n)).ok_or(Error::Malformed("variable_bits overflow"))?;
    }
}

/// Channel mode of a substream (table 88, `ch_mode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChannelMode {
    Mono,
    Stereo,
    Ch3_0,
    Ch5_0,
    Ch5_1,
    /// 7.0 / 7.1 variants and anything else (`ch_mode` 5 to 12+).
    Other(u32),
}

impl ChannelMode {
    fn from_value(v: u32) -> ChannelMode {
        match v {
            0 => ChannelMode::Mono,
            1 => ChannelMode::Stereo,
            2 => ChannelMode::Ch3_0,
            3 => ChannelMode::Ch5_0,
            4 => ChannelMode::Ch5_1,
            other => ChannelMode::Other(other),
        }
    }
}

/// One `ac4_substream_info()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubstreamInfo {
    pub channel_mode: ChannelMode,
    /// `sf_multiplier`: 0 = base rate, 1 = 96 kHz, 2 = 192 kHz.
    pub sf_multiplier: u8,
    pub b_iframe: Vec<bool>,
    pub substream_index: u32,
}

/// One `ac4_presentation_info()`, reduced to what decoding needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Presentation {
    pub b_single_substream: bool,
    pub presentation_config: u32,
    pub presentation_version: u32,
    pub b_hsf_ext: bool,
    /// The `ac4_substream_info()` elements in bitstream order.
    pub substreams: Vec<SubstreamInfo>,
    /// Substream indices of `ac4_hsf_ext_substream_info()` elements.
    pub hsf_substreams: Vec<u32>,
}

/// Parsed `ac4_toc()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toc {
    pub bitstream_version: u32,
    pub sequence_counter: u32,
    pub fs_index: u32,
    pub frame_rate_index: u32,
    pub b_iframe_global: bool,
    pub presentations: Vec<Presentation>,
    pub payload_base: usize,
    /// `substream_size[s]` in bytes; `None` when the size is not transmitted
    /// (a single substream that fills the rest of the frame).
    pub substream_sizes: Vec<Option<usize>>,
    /// Number of whole bytes taken by `ac4_toc()` including its `byte_align`.
    pub toc_bytes: usize,
}

/// `frame_len_base` for a frame rate index at the given base rate
/// (tables 83 and 84).
pub fn frame_len_base(fs_index: u32, frame_rate_index: u32) -> Result<usize> {
    const LEN48: [usize; 14] = [1920, 1920, 2048, 1536, 1536, 960, 960, 1024, 768, 768, 512, 384, 384, 2048];
    match (fs_index, frame_rate_index) {
        (1, i) if (i as usize) < LEN48.len() => Ok(LEN48[i as usize]),
        (0, 13) => Ok(2048),
        _ => Err(Error::Malformed("reserved frame_rate_index")),
    }
}

fn frame_rate_factor(frame_rate_index: u32, b_multiplier: bool, multiplier_bit: bool) -> usize {
    match frame_rate_index {
        2..=4 => 1,
        1 if b_multiplier => {
            if multiplier_bit {
                4
            } else {
                2
            }
        }
        0 | 1 | 7 | 8 | 9 if b_multiplier => 2,
        _ => 1,
    }
}

fn read_channel_mode(br: &mut BitReader<'_>) -> Result<ChannelMode> {
    if !br.read_flag()? {
        return Ok(ChannelMode::Mono);
    }
    if !br.read_flag()? {
        return Ok(ChannelMode::Stereo);
    }
    let v = br.read_bits(2)?;
    match v {
        0 => return Ok(ChannelMode::Ch3_0),
        1 => return Ok(ChannelMode::Ch5_0),
        2 => return Ok(ChannelMode::Ch5_1),
        _ => {}
    }
    // 1111xxx
    let x = br.read_bits(3)?;
    let mut ch_mode = 5 + x;
    if x == 7 {
        ch_mode += variable_bits(br, 2)?;
    }
    Ok(ChannelMode::from_value(ch_mode))
}

fn read_content_type(br: &mut BitReader<'_>) -> Result<()> {
    br.read_bits(3)?; // content_classifier
    if br.read_flag()? {
        // b_language_indicator
        if br.read_flag()? {
            br.read_flag()?; // b_start_tag
            br.read_bits(16)?; // language_tag_chunk
        } else {
            let n = br.read_bits(6)? as usize;
            br.skip(n * 8)?;
        }
    }
    Ok(())
}

fn read_substream_info(br: &mut BitReader<'_>, fs_index: u32, factor: usize) -> Result<SubstreamInfo> {
    let channel_mode = read_channel_mode(br)?;
    let mut sf_multiplier = 0u8;
    if fs_index == 1 && br.read_flag()? {
        sf_multiplier = if br.read_flag()? { 2 } else { 1 };
    }
    if br.read_flag()? {
        // b_bitrate_info
        let b = br.read_bits(3)?;
        if b & 1 != 0 {
            br.read_bits(2)?;
        }
    }
    if let ChannelMode::Other(7..=10) = channel_mode {
        br.read_flag()?; // add_ch_base
    }
    if br.read_flag()? {
        read_content_type(br)?;
    }
    let mut b_iframe = Vec::with_capacity(factor);
    for _ in 0..factor {
        b_iframe.push(br.read_flag()?);
    }
    let mut substream_index = br.read_bits(2)?;
    if substream_index == 3 {
        substream_index += variable_bits(br, 2)?;
    }
    Ok(SubstreamInfo { channel_mode, sf_multiplier, b_iframe, substream_index })
}

fn read_hsf_info(br: &mut BitReader<'_>) -> Result<u32> {
    let mut idx = br.read_bits(2)?;
    if idx == 3 {
        idx += variable_bits(br, 2)?;
    }
    Ok(idx)
}

fn read_emdf_info(br: &mut BitReader<'_>) -> Result<()> {
    let mut version = br.read_bits(2)?;
    if version == 3 {
        version += variable_bits(br, 2)?;
    }
    let _ = version;
    let mut key_id = br.read_bits(3)?;
    if key_id == 7 {
        key_id += variable_bits(br, 3)?;
    }
    let _ = key_id;
    if br.read_flag()? {
        read_hsf_info(br)?; // emdf_payloads_substream_info(): same layout
    }
    // emdf_reserved() / emdf_protection (table 80)
    let primary = br.read_bits(2)?;
    let secondary = br.read_bits(2)?;
    let mut n_skip: usize = 0;
    if primary > 0 {
        n_skip += 1 << (2 * (primary - 1));
    }
    if secondary > 0 {
        n_skip += 1 << (2 * (secondary - 1));
    }
    br.skip(n_skip * 8)?;
    Ok(())
}

fn read_presentation(br: &mut BitReader<'_>, fs_index: u32, frame_rate_index: u32) -> Result<Presentation> {
    let b_single_substream = br.read_flag()?;
    let mut presentation_config = 0;
    if !b_single_substream {
        presentation_config = br.read_bits(3)?;
        if presentation_config == 7 {
            presentation_config += variable_bits(br, 2)?;
        }
    }
    let mut presentation_version = 0;
    while br.read_flag()? {
        presentation_version += 1;
        if presentation_version > 255 {
            return Err(Error::Malformed("presentation_version too large"));
        }
    }
    let mut pres =
        Presentation { b_single_substream, presentation_config, presentation_version, b_hsf_ext: false, substreams: Vec::new(), hsf_substreams: Vec::new() };
    let b_add_emdf;
    if !b_single_substream && presentation_config == 6 {
        b_add_emdf = true;
    } else {
        br.read_bits(3)?; // md_compat
        if br.read_flag()? {
            variable_bits(br, 2)?; // presentation_id
        }
        // frame_rate_multiply_info()
        let mut b_multiplier = false;
        let mut multiplier_bit = false;
        match frame_rate_index {
            2..=4 => {
                if br.read_flag()? {
                    b_multiplier = true;
                    multiplier_bit = br.read_flag()?;
                }
            }
            0 | 1 | 7 | 8 | 9 => b_multiplier = br.read_flag()?,
            _ => {}
        }
        let factor = frame_rate_factor(frame_rate_index, b_multiplier, multiplier_bit);
        read_emdf_info(br)?;
        if b_single_substream {
            pres.substreams.push(read_substream_info(br, fs_index, factor)?);
        } else {
            pres.b_hsf_ext = br.read_flag()?;
            // (number of ac4_substream_info elements, hsf after the first)
            let n_infos = match presentation_config {
                0..=2 | 5 => {
                    if presentation_config == 5 {
                        1
                    } else {
                        2
                    }
                }
                3 | 4 => 3,
                _ => 0,
            };
            if n_infos == 0 {
                // presentation_config_ext_info()
                let mut n_skip = br.read_bits(5)? as usize;
                if br.read_flag()? {
                    n_skip += (variable_bits(br, 2)? as usize) << 5;
                }
                br.skip(n_skip.checked_mul(8).ok_or(Error::Malformed("skip overflow"))?)?;
            } else {
                for i in 0..n_infos {
                    pres.substreams.push(read_substream_info(br, fs_index, factor)?);
                    if i == 0 && pres.b_hsf_ext {
                        pres.hsf_substreams.push(read_hsf_info(br)?);
                    }
                }
            }
        }
        br.read_flag()?; // b_pre_virtualized
        b_add_emdf = br.read_flag()?;
    }
    if b_add_emdf {
        let mut n = br.read_bits(2)? as usize;
        if n == 0 {
            n = variable_bits(br, 2)? as usize + 4;
        }
        if n > MAX_ADD_EMDF {
            return Err(Error::Malformed("too many additional EMDF substreams"));
        }
        for _ in 0..n {
            read_emdf_info(br)?;
        }
    }
    Ok(pres)
}

/// Parses `ac4_toc()` from the start of a `raw_ac4_frame()`.
pub fn parse_toc(raw: &[u8]) -> Result<Toc> {
    let mut br = BitReader::new(raw);
    let mut bitstream_version = br.read_bits(2)?;
    if bitstream_version == 3 {
        bitstream_version += variable_bits(&mut br, 2)?;
    }
    let sequence_counter = br.read_bits(10)?;
    if br.read_flag()? {
        // b_wait_frames
        let wait = br.read_bits(3)?;
        if wait > 0 {
            br.read_bits(2)?;
        }
    }
    let fs_index = br.read_bits(1)?;
    let frame_rate_index = br.read_bits(4)?;
    let b_iframe_global = br.read_flag()?;
    let n_presentations = if br.read_flag()? {
        1
    } else if br.read_flag()? {
        variable_bits(&mut br, 2)? as usize + 2
    } else {
        0
    };
    if n_presentations > MAX_PRESENTATIONS {
        return Err(Error::Malformed("too many presentations"));
    }
    let mut payload_base = 0usize;
    if br.read_flag()? {
        payload_base = br.read_bits(5)? as usize + 1;
        if payload_base == 0x20 {
            payload_base += variable_bits(&mut br, 3)? as usize;
        }
    }
    let mut presentations = Vec::with_capacity(n_presentations);
    for _ in 0..n_presentations {
        presentations.push(read_presentation(&mut br, fs_index, frame_rate_index)?);
    }
    // substream_index_table()
    let mut n_substreams = br.read_bits(2)? as usize;
    if n_substreams == 0 {
        n_substreams = variable_bits(&mut br, 2)? as usize + 4;
    }
    if n_substreams > MAX_SUBSTREAMS {
        return Err(Error::Malformed("too many substreams"));
    }
    let b_size_present = if n_substreams == 1 { br.read_flag()? } else { true };
    let mut substream_sizes = Vec::with_capacity(n_substreams);
    for _ in 0..n_substreams {
        if b_size_present {
            let more = br.read_flag()?;
            let mut size = br.read_bits(10)? as usize;
            if more {
                size += (variable_bits(&mut br, 2)? as usize) << 10;
            }
            substream_sizes.push(Some(size));
        } else {
            substream_sizes.push(None);
        }
    }
    br.byte_align();
    Ok(Toc {
        bitstream_version,
        sequence_counter,
        fs_index,
        frame_rate_index,
        b_iframe_global,
        presentations,
        payload_base,
        substream_sizes,
        toc_bytes: br.byte_pos(),
    })
}

/// Splits an `ac4_syncframe()` (annex G) and returns the `raw_ac4_frame()`
/// bytes and the total number of bytes the sync frame occupies.
pub fn split_syncframe(data: &[u8]) -> Result<(&[u8], usize)> {
    let mut br = BitReader::new(data);
    let sync = br.read_bits(16)?;
    if sync != 0xAC40 && sync != 0xAC41 {
        return Err(Error::Malformed("missing AC-4 sync word"));
    }
    let mut size = br.read_bits(16)? as usize;
    if size == 0xFFFF {
        size = br.read_bits(24)? as usize;
    }
    let start = br.byte_pos();
    let end = start.checked_add(size).ok_or(Error::Malformed("frame size overflow"))?;
    let raw = data.get(start..end).ok_or(Error::Truncated)?;
    let mut total = end;
    if sync == 0xAC41 {
        let crc_bytes = data.get(end..end + 2).ok_or(Error::Truncated)?;
        let crc_input = data.get(2..end + 2).ok_or(Error::Truncated)?;
        if crc16(crc_input) != 0 {
            return Err(Error::Malformed("AC-4 frame CRC mismatch"));
        }
        let _ = crc_bytes;
        total = end + 2;
    }
    Ok((raw, total))
}

/// CRC of annex G.4.2: polynomial x^16 + x^15 + x^2 + 1, initial state 0,
/// no reflection, no final XOR. Yields 0 over the payload followed by its CRC.
pub fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x8005 } else { crc << 1 };
        }
    }
    crc
}
