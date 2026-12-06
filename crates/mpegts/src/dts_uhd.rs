//! DTS-UHD audio descriptor (ETSI TS 103 491 V1.2.1 Annex C.2.2): a DVB extension descriptor
//! (`descriptor_tag` 0x7F, `descriptor_tag_extension` 0x21) in the PMT ES info of a private
//! stream (`stream_type` 0x06, PES `stream_id` 0xBD).

/// `descriptor_tag_extension` that marks the DTS-UHD descriptor (C.2.2.3).
pub const DESCRIPTOR_TAG_EXTENSION: u8 = 0x21;

/// The fixed fields of a DTS-UHD audio descriptor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DtsUhdDescriptor {
    /// Decoder profile (`DecoderProfileCode + 2`): 2 or 3 today.
    pub decoder_profile: u8,
    /// Frame duration in samples at the base rate: 512, 1024, 2048 or 4096.
    pub frame_duration: u32,
    /// Largest payload in bytes (2 KiB .. 128 KiB), 0 for the reserved code.
    pub max_payload: u32,
    /// 0 for the main stream, 1..=7 for auxiliary streams.
    pub stream_index: u8,
    /// The long form (channel mask, presentations) follows the fixed fields.
    pub long_descriptor: bool,
    /// Extended payload bytes follow.
    pub extended_descriptor: bool,
}

/// Find the DTS-UHD descriptor in a PMT ES descriptor loop and read its fixed fields.
pub fn find_descriptor(desc: &[u8]) -> Option<DtsUhdDescriptor> {
    let mut i = 0;
    while i + 2 <= desc.len() {
        let (tag, len) = (desc[i], desc[i + 1] as usize);
        let body = desc.get(i + 2..i + 2 + len)?;
        if tag == 0x7F && body.first() == Some(&DESCRIPTOR_TAG_EXTENSION) {
            return parse_body(body.get(1..)?);
        }
        i += 2 + len;
    }
    None
}

fn parse_body(b: &[u8]) -> Option<DtsUhdDescriptor> {
    let (b0, b1) = (*b.first()?, *b.get(1)?);
    let payload_code = u32::from(b1 >> 5);
    Some(DtsUhdDescriptor {
        decoder_profile: (b0 >> 2) + 2,
        frame_duration: 512 << (b0 & 3),
        max_payload: if payload_code <= 6 { 2048 << payload_code } else { 0 },
        extended_descriptor: (b1 >> 4) & 1 == 1,
        long_descriptor: (b1 >> 3) & 1 == 1,
        stream_index: b1 & 7,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_fixed_fields() {
        // profile code 1, 2048-sample frames (code 2), 4096-byte payload (code 1), long form,
        // stream index 0
        let d = [0x7F, 4, 0x21, 0b0000_0110, 0b0010_1000, 0xAA];
        let f = find_descriptor(&d).unwrap();
        assert_eq!((f.decoder_profile, f.frame_duration, f.max_payload, f.stream_index), (3, 2048, 4096, 0));
        assert!(f.long_descriptor && !f.extended_descriptor);
    }

    #[test]
    fn other_extension_descriptors_are_skipped() {
        let d = [0x7F, 3, 0x20, 0, 0, 0x05, 4, b'A', b'C', b'-', b'3'];
        assert_eq!(find_descriptor(&d), None);
        assert_eq!(find_descriptor(&[0x7F, 2, 0x21, 0]), None);
    }

    #[test]
    fn finds_it_after_other_descriptors() {
        let d = [0x05, 4, b'D', b'T', b'S', b'U', 0x7F, 3, 0x21, 0b0000_0100, 0b0000_0001];
        let f = find_descriptor(&d).unwrap();
        assert_eq!((f.decoder_profile, f.frame_duration, f.stream_index), (3, 512, 1));
    }

    #[test]
    fn a_private_stream_with_the_descriptor_is_dts_uhd() {
        use crate::Codec;
        let d = [0x7F, 3, 0x21, 0b0000_0100, 0b0000_0000];
        assert_eq!(crate::ts::codec_of(0x06, &d, false), Codec::DtsUhd);
        assert_eq!(crate::ts::codec_of(0x06, &[0x7F, 3, 0x20, 0, 0], false), Codec::Unknown(6));
    }
}
