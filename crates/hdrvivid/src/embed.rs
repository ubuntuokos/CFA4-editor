//! Carriage of HDR Vivid metadata (T/UWA 005.2-1-2026 §7): SEI messages of H.264 / HEVC / VVC, AVS2 / AVS3 extension
//! data, the MP4 `cuvv` box and the HLS / DASH version strings.
//!
//! The functions work on byte slices and know nothing of the codec crates; the codec crates call them.

use crate::{AvsDynamicExtension, Error, Result, StaticMetadata, T35_COUNTRY_CODE, T35Payload, TERMINAL_PROVIDE_CODE};
use cfa4_bitstream::{escape_rbsp, unescape_rbsp};

/// SEI `payloadType` of `user_data_registered_itu_t_t35` (H.264, H.265, H.266).
pub const SEI_USER_DATA_REGISTERED_ITU_T_T35: u32 = 4;
/// SEI `payloadType` of `mastering_display_colour_volume`.
pub const SEI_MASTERING_DISPLAY_COLOUR_VOLUME: u32 = 137;
/// SEI `payloadType` of `content_light_level_info`.
pub const SEI_CONTENT_LIGHT_LEVEL_INFO: u32 = 144;

/// Codec whose SEI NAL unit is built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeiCodec {
    H264,
    Hevc,
    Vvc,
}

impl SeiCodec {
    /// The NAL unit header of a (prefix) SEI NAL unit, temporal id 0, layer 0.
    fn nal_header(self) -> &'static [u8] {
        match self {
            SeiCodec::H264 => &[0x06],
            SeiCodec::Hevc => &[0x4E, 0x01],
            SeiCodec::Vvc => &[0x00, 0xB9],
        }
    }
}

/// One SEI message of an SEI RBSP.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeiMessage {
    pub payload_type: u32,
    pub payload: Vec<u8>,
}

/// Splits an SEI RBSP (emulation prevention already removed, no NAL header) into its messages. Stops at the
/// trailing bits. Truncated messages are an error.
pub fn parse_sei_rbsp(rbsp: &[u8]) -> Result<Vec<SeiMessage>> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i < rbsp.len() {
        // rbsp_trailing_bits: a single 0x80 byte ends the message list.
        if rbsp[i] == 0x80 && i + 1 == rbsp.len() {
            break;
        }
        let read_varint = |i: &mut usize| -> Result<u32> {
            let mut v = 0u32;
            loop {
                let b = *rbsp.get(*i).ok_or(Error::Eof)?;
                *i += 1;
                v = v.checked_add(u32::from(b)).ok_or(Error::Invalid("SEI size overflow"))?;
                if b != 0xFF {
                    return Ok(v);
                }
            }
        };
        let payload_type = read_varint(&mut i)?;
        let size = read_varint(&mut i)? as usize;
        let end = i.checked_add(size).ok_or(Error::Eof)?;
        let payload = rbsp.get(i..end).ok_or(Error::Eof)?.to_vec();
        i = end;
        out.push(SeiMessage { payload_type, payload });
    }
    Ok(out)
}

fn push_varint(out: &mut Vec<u8>, mut v: usize) {
    while v >= 255 {
        out.push(0xFF);
        v -= 255;
    }
    out.push(v as u8);
}

/// An SEI RBSP of the given messages, with the trailing bits.
pub fn write_sei_rbsp(messages: &[SeiMessage]) -> Vec<u8> {
    let mut out = Vec::new();
    for m in messages {
        push_varint(&mut out, m.payload_type as usize);
        push_varint(&mut out, m.payload.len());
        out.extend_from_slice(&m.payload);
    }
    out.push(0x80);
    out
}

/// The `user_data_registered_itu_t_t35` payload of HDR Vivid dynamic metadata: country code 0x26, then the T.35 payload.
pub fn t35_sei_payload(p: &T35Payload) -> Result<Vec<u8>> {
    let mut v = vec![T35_COUNTRY_CODE];
    v.extend(p.write()?);
    Ok(v)
}

/// Reads the HDR Vivid payload out of a `user_data_registered_itu_t_t35` SEI payload; `Ok(None)` when it belongs to
/// another provider (other country or terminal provider code), so that other T.35 users (HDR10+, LCEVC) are left alone.
pub fn parse_t35_sei_payload(payload: &[u8]) -> Result<Option<T35Payload>> {
    if payload.first() != Some(&T35_COUNTRY_CODE) {
        return Ok(None);
    }
    let rest = payload.get(1..).ok_or(Error::Eof)?;
    if rest.get(..2) != Some(&TERMINAL_PROVIDE_CODE.to_be_bytes()[..]) {
        return Ok(None);
    }
    T35Payload::parse(rest).map(Some)
}

/// A complete SEI NAL unit (header and escaped RBSP, no start code) carrying the HDR Vivid dynamic metadata.
pub fn dynamic_sei_nal(codec: SeiCodec, p: &T35Payload) -> Result<Vec<u8>> {
    let rbsp = write_sei_rbsp(&[SeiMessage { payload_type: SEI_USER_DATA_REGISTERED_ITU_T_T35, payload: t35_sei_payload(p)? }]);
    let mut nal = codec.nal_header().to_vec();
    nal.extend(escape_rbsp(&rbsp));
    Ok(nal)
}

/// The HDR Vivid dynamic metadata in an SEI NAL unit (header included), if any. Several HDR Vivid versions in one
/// access unit appear as several messages: all are returned, in order.
pub fn dynamic_from_sei_nal(codec: SeiCodec, nal: &[u8]) -> Result<Vec<T35Payload>> {
    let header = codec.nal_header();
    // Only the NAL unit type matters, not temporal id or layer.
    let ok = match codec {
        SeiCodec::H264 => nal.first().is_some_and(|b| b & 0x1F == 6),
        SeiCodec::Hevc => nal.first().is_some_and(|b| (b >> 1) & 0x3F == 39),
        SeiCodec::Vvc => nal.get(1).is_some_and(|b| b >> 3 == 23),
    };
    if !ok {
        return Ok(Vec::new());
    }
    let body = nal.get(header.len()..).ok_or(Error::Eof)?;
    let mut found = Vec::new();
    for m in parse_sei_rbsp(&unescape_rbsp(body))? {
        if m.payload_type != SEI_USER_DATA_REGISTERED_ITU_T_T35 {
            continue;
        }
        if let Some(p) = parse_t35_sei_payload(&m.payload)? {
            found.push(p);
        }
    }
    Ok(found)
}

/// The static metadata of H.265 / H.274 (`mastering_display_colour_volume`, `content_light_level_info`) from the
/// UWA static metadata. H.274 stores luminance in units of 0.0001 cd/m2 (32 bits); UWA stores the maximum in cd/m2.
/// Primaries are in the SEI order green, blue, red, as in `StaticMetadata`.
pub fn static_to_sei(m: &StaticMetadata) -> (SeiMessage, SeiMessage) {
    let mut mdcv = Vec::with_capacity(24);
    for c in &m.display_primaries {
        mdcv.extend_from_slice(&c[0].to_be_bytes());
        mdcv.extend_from_slice(&c[1].to_be_bytes());
    }
    mdcv.extend_from_slice(&m.white_point[0].to_be_bytes());
    mdcv.extend_from_slice(&m.white_point[1].to_be_bytes());
    mdcv.extend_from_slice(&(u32::from(m.max_display_mastering_luminance) * 10_000).to_be_bytes());
    mdcv.extend_from_slice(&u32::from(m.min_display_mastering_luminance).to_be_bytes());
    let mut cll = Vec::with_capacity(4);
    cll.extend_from_slice(&m.max_content_light_level.to_be_bytes());
    cll.extend_from_slice(&m.max_picture_average_light_level.to_be_bytes());
    (SeiMessage { payload_type: SEI_MASTERING_DISPLAY_COLOUR_VOLUME, payload: mdcv }, SeiMessage { payload_type: SEI_CONTENT_LIGHT_LEVEL_INFO, payload: cll })
}

/// Inverse of [`static_to_sei`]. The maximum luminance is rounded to whole cd/m2 and must fit 16 bits; larger values
/// or malformed payloads are an error.
pub fn static_from_sei(mdcv: &[u8], cll: &[u8]) -> Result<StaticMetadata> {
    if mdcv.len() < 24 || cll.len() < 4 {
        return Err(Error::Eof);
    }
    let u16_at = |b: &[u8], i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
    let max = u32::from_be_bytes([mdcv[16], mdcv[17], mdcv[18], mdcv[19]]);
    let min = u32::from_be_bytes([mdcv[20], mdcv[21], mdcv[22], mdcv[23]]);
    let max_cd = u16::try_from(max.div_ceil(10_000).min(u32::from(u16::MAX) + 1)).map_err(|_| Error::Invalid("maximum luminance above 65535 cd/m2"))?;
    let min = u16::try_from(min).map_err(|_| Error::Invalid("minimum luminance above 6.5535 cd/m2"))?;
    Ok(StaticMetadata {
        display_primaries: [[u16_at(mdcv, 0), u16_at(mdcv, 2)], [u16_at(mdcv, 4), u16_at(mdcv, 6)], [u16_at(mdcv, 8), u16_at(mdcv, 10)]],
        white_point: [u16_at(mdcv, 12), u16_at(mdcv, 14)],
        max_display_mastering_luminance: max_cd,
        min_display_mastering_luminance: min,
        max_content_light_level: u16_at(cll, 0),
        max_picture_average_light_level: u16_at(cll, 2),
    })
}

/// AVS `extension_start_code` (00 00 01 B5).
pub const AVS_EXTENSION_START_CODE: [u8; 4] = [0, 0, 1, 0xB5];

/// The bytes of an AVS2 / AVS3 `hdr_dynamic_metadata_extension()` with its start code, to insert after the picture header.
pub fn avs_extension_bytes(e: &AvsDynamicExtension) -> Result<Vec<u8>> {
    let mut v = AVS_EXTENSION_START_CODE.to_vec();
    v.extend(e.write()?);
    Ok(v)
}

/// Finds every HDR Vivid dynamic extension in AVS picture-level data: each `extension_start_code` whose extension starts
/// with id 0101 (the first byte is 0x55 when it is HDR Vivid). Malformed extensions are skipped, not fatal, since the
/// data is the neighbour of other extensions; the byte range ends at the next start code prefix 00 00 01.
pub fn avs_find_dynamic_extensions(data: &[u8]) -> Vec<AvsDynamicExtension> {
    let mut out = Vec::new();
    let mut i = 0usize;
    while i + 4 <= data.len() {
        if data[i..i + 4] == AVS_EXTENSION_START_CODE {
            let start = i + 4;
            let end = (start..data.len().saturating_sub(2)).find(|&j| data[j..j + 3] == [0, 0, 1]).unwrap_or(data.len());
            let ext = data.get(start..end).filter(|e| e.first().is_some_and(|b| b >> 4 == 0b0101));
            if let Some(e) = ext.and_then(|e| AvsDynamicExtension::parse(e).ok()) {
                out.push(e);
            }
            i = end.max(i + 4);
        } else {
            i += 1;
        }
    }
    out
}

/// `cuva_version_map` bit of a version 1..=4 (bit 0 = version 1, as in the example 0x0009 = versions 4 and 1).
pub fn version_map_bit(version: u8) -> Option<u16> {
    (1..=4).contains(&version).then(|| 1u16 << (version - 1))
}

/// The MP4 `CUVVConfigurationBox` (`cuvv`, T/UWA 005.2-1 Table 7) with its box header: 30 bytes.
/// `cuva_version_map` must be non-zero; the oriented code is that of the highest version in the map.
pub fn cuvv_box(cuva_version_map: u16) -> Result<Vec<u8>> {
    if cuva_version_map == 0 || cuva_version_map > 0x000F {
        return Err(Error::Invalid("cuva_version_map must use bits 0..=3 and not be zero"));
    }
    let highest = 16 - cuva_version_map.leading_zeros() as u16; // 1..=4
    let mut b = Vec::with_capacity(30);
    b.extend_from_slice(&30u32.to_be_bytes());
    b.extend_from_slice(b"cuvv");
    b.extend_from_slice(&cuva_version_map.to_be_bytes());
    b.extend_from_slice(&TERMINAL_PROVIDE_CODE.to_be_bytes());
    b.extend_from_slice(&(0x0004 + highest).to_be_bytes());
    b.extend_from_slice(&[0u8; 16]);
    Ok(b)
}

/// Parses a `cuvv` box (header included) and returns `cuva_version_map`.
pub fn parse_cuvv_box(b: &[u8]) -> Result<u16> {
    if b.get(4..8) != Some(&b"cuvv"[..]) {
        return Err(Error::Identifier("not a cuvv box"));
    }
    let size = u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize;
    if size != 30 || b.len() < 30 {
        return Err(Error::Invalid("cuvv box size is not 30"));
    }
    if b[10..12] != TERMINAL_PROVIDE_CODE.to_be_bytes() {
        return Err(Error::Identifier("terminal_provide_code is not 0x0004"));
    }
    Ok(u16::from_be_bytes([b[8], b[9]]))
}

/// The descriptor `cuvv.<version map in binary>` of the HLS `SUPPLEMENTAL-CODECS` attribute and the DASH
/// `scte214:supplementalCodecs` attribute (examples of §7.3.2 and §7.4.2: `cuvv.1101` = versions 4, 3 and 1).
pub fn supplemental_codecs(cuva_version_map: u16) -> Result<String> {
    if cuva_version_map == 0 || cuva_version_map > 0x000F {
        return Err(Error::Invalid("cuva_version_map must use bits 0..=3 and not be zero"));
    }
    Ok(format!("cuvv.{cuva_version_map:b}"))
}

/// Parses `cuvv.<binary>` back into the version map.
pub fn parse_supplemental_codecs(s: &str) -> Result<u16> {
    let bits = s.strip_prefix("cuvv.").ok_or(Error::Identifier("descriptor does not start with cuvv."))?;
    if bits.is_empty() || bits.len() > 4 || !bits.bytes().all(|c| c == b'0' || c == b'1') {
        return Err(Error::Invalid("version map is 1 to 4 binary digits"));
    }
    let v = u16::from_str_radix(bits, 2).map_err(|_| Error::Invalid("version map"))?;
    if v == 0 {
        return Err(Error::Invalid("version map is zero"));
    }
    Ok(v)
}
