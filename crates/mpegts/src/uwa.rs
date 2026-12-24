//! T/UWA 012.2-2023 (UHD World Association) system-layer additions to GB/T 17975.1 (= ISO/IEC
//! 13818-1): the AVS3 video descriptor (tag 62, §5.4), the AVS2 video descriptor (tag 64, §5.5)
//! and the UTC time stamp carried in the PES private data (§5.6), plus the HDR Vivid PMT
//! descriptors of T/UWA 005.2-1-2026 §7.5.2 (registration descriptor and `CUVV_video_stream_descriptor`). Written from the standard's
//! syntax tables only; no reference code was used.

/// `descriptor_tag` of the AVS3 video descriptor.
pub const AVS3_TAG: u8 = 62;
/// `descriptor_tag` of the AVS2 video descriptor.
pub const AVS2_TAG: u8 = 64;
/// PES `stream_id` of a T/UWA 009.1 (Audio Vivid) stream.
pub const AUDIO_VIVID_STREAM_ID: u8 = 0xDD;
/// PES `stream_id` of a T/AI 109.2 (AVS3) video stream.
pub const AVS3_STREAM_ID: u8 = 0xFD;
/// `stream_type` of GB/T 33475.2 (AVS2) video.
pub const AVS2_STREAM_TYPE: u8 = 0xD2;
/// `stream_type` of T/AI 109.2 (AVS3) video.
pub const AVS3_STREAM_TYPE: u8 = 0xD4;
/// `stream_type` of a T/UWA 009.1 (Audio Vivid) stream.
pub const AUDIO_VIVID_STREAM_TYPE: u8 = 0xD5;

/// The fields both video descriptors share, with the profile/level as signalled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AvsVideoDescriptor {
    /// 3 for AVS3, 2 for AVS2.
    pub generation: u8,
    pub profile_id: u8,
    /// AVS3 only; 0 for AVS2 (its `level_id` is in `level_id`, see below).
    pub level_id: u8,
    pub multiple_frame_rate: bool,
    pub frame_rate_code: u8,
    pub sample_precision: u8,
    pub chroma_format: u8,
    pub colour_primaries: u8,
    pub transfer_characteristics: u8,
    pub matrix_coefficients: u8,
    /// AVS3: this stream is a library stream.
    pub library_stream: bool,
    /// AVS3: a multi-view stream (`td_mode_flag`).
    pub td_mode: bool,
    /// AVS2: number of extension layers.
    pub extension_layers: u8,
}

fn body_of(desc: &[u8], tag: u8) -> Option<&[u8]> {
    let mut i = 0;
    while i + 2 <= desc.len() {
        let len = desc[i + 1] as usize;
        let body = desc.get(i + 2..i + 2 + len)?;
        if desc[i] == tag {
            return Some(body);
        }
        i += 2 + len;
    }
    None
}

/// Find and read the AVS3 video descriptor (Table 1) in a PMT ES descriptor loop. The optional
/// library-stream reference list is length-checked, not returned.
pub fn find_avs3_descriptor(desc: &[u8]) -> Option<AvsVideoDescriptor> {
    let b = body_of(desc, AVS3_TAG)?;
    if b.len() < 7 {
        return None;
    }
    let library_stream = b[3] & 0x08 != 0;
    if !library_stream {
        // count (7 bits) + id_type flag, then 16 bits per referenced stream (a 13-bit PEID or
        // an 8-bit stream_id, each padded with reserved bits)
        let n = (*b.get(7)? >> 1) as usize;
        if b.len() < 8 + 2 * n {
            return None;
        }
    }
    Some(AvsVideoDescriptor {
        generation: 3,
        profile_id: b[0],
        level_id: b[1],
        multiple_frame_rate: b[2] & 0x80 != 0,
        frame_rate_code: b[2] >> 3 & 0x0F,
        sample_precision: b[2] & 7,
        chroma_format: b[3] >> 6,
        library_stream,
        td_mode: b[3] & 0x10 != 0,
        colour_primaries: b[4],
        transfer_characteristics: b[5],
        matrix_coefficients: b[6],
        extension_layers: 0,
    })
}

/// Find and read the AVS2 video descriptor (Table 3).
pub fn find_avs2_descriptor(desc: &[u8]) -> Option<AvsVideoDescriptor> {
    let b = body_of(desc, AVS2_TAG)?;
    let (profile_id, level_id, layers) = (*b.first()?, *b.get(1)?, *b.get(2)?);
    let mut p = 3usize;
    for _ in 0..layers {
        // layer profile, level, type, dependent count, then that many ids
        let dep = *b.get(p + 3)? as usize;
        p = p.checked_add(4 + dep)?;
    }
    let (f0, f1) = (*b.get(p)?, *b.get(p + 1)?);
    Some(AvsVideoDescriptor {
        generation: 2,
        profile_id,
        level_id,
        multiple_frame_rate: f0 & 0x80 != 0,
        frame_rate_code: f0 >> 3 & 0x0F,
        // bit 2 of f0 is avs_still_present
        chroma_format: f0 & 3,
        sample_precision: f1 >> 5,
        colour_primaries: *b.get(p + 2)?,
        transfer_characteristics: *b.get(p + 3)?,
        matrix_coefficients: *b.get(p + 4)?,
        library_stream: false,
        td_mode: false,
        extension_layers: layers,
    })
}

/// A decoded PES private-data time stamp (Table 5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UtcTimeStamp {
    pub version: u8,
    /// The time is real (`utc_time_valid`).
    pub valid: bool,
    /// Milliseconds since 1970-01-01 00:00:00 UTC.
    pub utc_ms: u64,
}

/// Read the 128-bit PES private data as a T/UWA 012.2 time stamp; `None` when the syncword is
/// not 0xFEE.
pub fn parse_timestamp(private: &[u8; 16]) -> Option<UtcTimeStamp> {
    let sync = (private[0] as u16) << 4 | (private[1] >> 4) as u16;
    if sync != 0xFEE {
        return None;
    }
    let mut ms = 0u64;
    for &b in &private[10..16] {
        ms = ms << 8 | b as u64;
    }
    Some(UtcTimeStamp { version: private[1] >> 2 & 3, valid: private[1] >> 1 & 1 != 0, utc_ms: ms })
}

/// `descriptor_tag` of the user-defined `CUVV_video_stream_descriptor` (T/UWA 005.2-1 §7.5.2.3).
pub const CUVV_TAG: u8 = 0xF3;

/// HDR Vivid signalling of a video stream's PMT descriptors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CuvvDescriptor {
    /// The registration descriptor `'cuvv'` (§7.5.2.2) is present.
    pub registered: bool,
    /// `CUVA_Version_map`: bit n set = version n+1 is in the stream (lowest bit = version 1).
    pub version_map: u16,
    pub terminal_provide_code: u16,
    pub terminal_provide_oriented_code: u16,
}

impl CuvvDescriptor {
    /// Highest HDR Vivid version present (1..=16), `None` when the map is empty.
    pub fn highest_version(&self) -> Option<u8> {
        (self.version_map != 0).then(|| 16 - self.version_map.leading_zeros() as u8)
    }
}

/// Find the HDR Vivid descriptors in a PMT ES descriptor loop. Returns `Some` when the
/// `CUVV_video_stream_descriptor` (tag 0xF3 whose body starts with `'cuvv'`, since the tag is
/// user-defined) is found; a registration descriptor alone is not enough for the fields, but
/// sets `registered` when both are present.
pub fn find_cuvv_descriptor(desc: &[u8]) -> Option<CuvvDescriptor> {
    let mut registered = false;
    let mut found = None;
    let mut i = 0;
    while i + 2 <= desc.len() {
        let len = desc[i + 1] as usize;
        let Some(b) = desc.get(i + 2..i + 2 + len) else { break };
        if desc[i] == 0x05 && b.starts_with(b"cuvv") {
            registered = true;
        } else if desc[i] == CUVV_TAG && b.len() >= 10 && b.starts_with(b"cuvv") && found.is_none() {
            found = Some((u16::from_be_bytes([b[4], b[5]]), u16::from_be_bytes([b[6], b[7]]), u16::from_be_bytes([b[8], b[9]])));
        }
        i += 2 + len;
    }
    found.map(|(version_map, terminal_provide_code, terminal_provide_oriented_code)| CuvvDescriptor {
        registered,
        version_map,
        terminal_provide_code,
        terminal_provide_oriented_code,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn cuvv_descriptors() {
        use super::*;
        let d = [0x05, 4, b'c', b'u', b'v', b'v', 0xF3, 10, b'c', b'u', b'v', b'v', 0, 5, 0, 4, 0, 7];
        let c = find_cuvv_descriptor(&d).unwrap();
        assert_eq!((c.registered, c.version_map, c.terminal_provide_code, c.terminal_provide_oriented_code), (true, 5, 4, 7));
        assert_eq!(c.highest_version(), Some(3));
        // tag 0xF3 with another content is somebody else's descriptor; short or cut bodies too
        assert!(find_cuvv_descriptor(&[0xF3, 10, 1, 2, 3, 4, 0, 5, 0, 4, 0, 7]).is_none());
        assert!(find_cuvv_descriptor(&[0xF3, 9, b'c', b'u', b'v', b'v', 0, 5, 0, 4, 0]).is_none());
        assert!(find_cuvv_descriptor(&[0xF3, 200, b'c']).is_none());
        let no_reg = find_cuvv_descriptor(&d[6..]).unwrap();
        assert!(!no_reg.registered);
    }

    use super::*;

    #[test]
    fn avs3_descriptor_fields() {
        // profile 0x22, level 0x6A, mfr=1 frame_rate 8 precision 2, chroma 1 + library flag,
        // primaries 9, transfer 16, matrix 9 (library stream: no reference list)
        let d = [AVS3_TAG, 7, 0x22, 0x6A, 0x80 | 8 << 3 | 2, 1 << 6 | 0x08, 9, 16, 9];
        let f = find_avs3_descriptor(&d).unwrap();
        assert_eq!((f.generation, f.profile_id, f.level_id, f.multiple_frame_rate), (3, 0x22, 0x6A, true));
        assert_eq!((f.frame_rate_code, f.sample_precision, f.chroma_format, f.library_stream), (8, 2, 1, true));
        assert_eq!((f.colour_primaries, f.transfer_characteristics, f.matrix_coefficients), (9, 16, 9));
    }

    #[test]
    fn avs3_main_stream_needs_its_reference_list() {
        // library flag 0: a count byte (1 reference, stream_id form) and 2 bytes for it
        let ok = [AVS3_TAG, 10, 0x22, 1, 0, 0x40, 9, 16, 9, 1 << 1, 0xFD, 0];
        assert!(find_avs3_descriptor(&ok).is_some());
        let short = [AVS3_TAG, 8, 0x22, 1, 0, 0x40, 9, 16, 9, 1 << 1];
        assert!(find_avs3_descriptor(&short).is_none());
    }

    #[test]
    fn avs2_descriptor_with_one_extension_layer() {
        let d = [AVS2_TAG, 13, 0x22, 0x40, 1, 0x20, 0x41, 0, 1, 7, 0x80 | 3 << 3 | 1, 2 << 5, 1, 1, 1];
        let f = find_avs2_descriptor(&d).unwrap();
        assert_eq!((f.generation, f.profile_id, f.level_id, f.extension_layers), (2, 0x22, 0x40, 1));
        assert_eq!((f.frame_rate_code, f.chroma_format, f.sample_precision), (3, 1, 2));
    }

    #[test]
    fn hostile_descriptors_never_panic() {
        for n in 1..24 {
            let mut d = vec![AVS2_TAG, 200, 0x22, 0x40, 255];
            d.resize(n, 0xFF);
            let _ = find_avs2_descriptor(&d);
            d[0] = AVS3_TAG;
            let _ = find_avs3_descriptor(&d);
        }
        assert!(find_avs3_descriptor(&[AVS3_TAG, 9]).is_none());
    }

    #[test]
    fn timestamp() {
        let mut p = [0xFFu8; 16];
        p[0] = 0xFE;
        p[1] = 0xE0 | 1 << 2 | 1 << 1 | 1; // version 1, valid, reserved bit
        p[10..16].copy_from_slice(&[0x01, 0x8E, 0x00, 0x00, 0x03, 0xE8]);
        let t = parse_timestamp(&p).unwrap();
        assert_eq!((t.version, t.valid, t.utc_ms), (1, true, 0x018E_0000_03E8));
        p[0] = 0;
        assert_eq!(parse_timestamp(&p), None);
    }
}
