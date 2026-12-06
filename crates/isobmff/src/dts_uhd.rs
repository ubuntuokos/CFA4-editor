//! DTS-UHD (`dtsx` / `dtsy`) sample entry configuration: the `udts` box of ETSI TS 103 491
//! V1.2.1 Annex B.2.2.3 (Table B-2). Only the box is read; the audio payload stays opaque.

use crate::error::{Result, invalid};

/// Fixed part of the box: 16 bits of codes, a 32-bit channel mask, 10 bits of stream flags.
const MIN_BITS: usize = 16 + 32 + 10;

/// Parsed `udts` box (DTSUHDSpecificBox).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct DtsUhdConfig {
    /// The box payload exactly as stored, written back unchanged.
    pub udts: Vec<u8>,
    /// Decoder profile (`DecoderProfileCode + 2`): 2 for `dtsx`, 3 for `dtsy`.
    pub decoder_profile: u8,
    /// Frame duration in samples at the base sampling frequency (512, 1024, 2048 or 4096).
    pub frame_duration: u32,
    /// Largest audio payload in bytes (Table B-4), 0 when the code is reserved.
    pub max_payload: u32,
    /// Number of audio presentations (1..=32).
    pub num_presentations: u8,
    /// Channel layout of the default presentation (Table B-5).
    pub channel_mask: u32,
    /// Base sampling frequency in Hz (44 100 or 48 000).
    pub base_sample_rate: u32,
    /// Multiplier of the base rate: 1, 2, 4 or 8.
    pub sample_rate_mod: u8,
    /// Representation type of the default presentation, 0..=7 (Table B-8).
    pub representation_type: u8,
    /// 0 for the main stream, 1..=7 for auxiliary streams.
    pub stream_index: u8,
    /// Per presentation, its 16-byte identifier when one is present.
    pub id_tags: Vec<Option<[u8; 16]>>,
    /// Whether private expansion boxes follow the fixed fields.
    pub expansion_box_present: bool,
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn read(&mut self, n: usize) -> Option<u32> {
        let mut v = 0u32;
        for _ in 0..n {
            let byte = *self.data.get(self.pos / 8)?;
            v = (v << 1) | u32::from((byte >> (7 - self.pos % 8)) & 1);
            self.pos += 1;
        }
        Some(v)
    }
}

impl DtsUhdConfig {
    /// Sampling frequency of the stored audio samples in Hz.
    pub fn sample_rate(&self) -> u32 {
        self.base_sample_rate * u32::from(self.sample_rate_mod)
    }

    /// Parse the payload of a `udts` box.
    pub fn parse(data: &[u8]) -> Result<Self> {
        if data.len() * 8 < MIN_BITS {
            return invalid("udts box shorter than its fixed fields");
        }
        let mut r = Bits { data, pos: 0 };
        let mut next = |n: usize| r.read(n).ok_or(crate::error::Error::Truncated("udts"));
        let profile_code = next(6)? as u8;
        let frame_code = next(2)?;
        let payload_code = next(3)?;
        let pres_code = next(5)? as u8;
        let channel_mask = next(32)?;
        let base_code = next(1)?;
        let rate_mod = next(2)? as u8;
        let representation_type = next(3)? as u8;
        let stream_index = next(3)? as u8;
        let expansion_box_present = next(1)? == 1;
        let num_presentations = pres_code + 1;
        let mut present = Vec::with_capacity(usize::from(num_presentations));
        for _ in 0..num_presentations {
            present.push(next(1)? == 1);
        }
        // ByteAlign, then one 16-byte tag per presentation that has one.
        let mut offset = r.pos.div_ceil(8);
        let mut id_tags = Vec::with_capacity(present.len());
        for p in present {
            if p {
                let tag = data.get(offset..offset + 16).ok_or(crate::error::Error::Truncated("udts PresentationIDTag"))?;
                let mut t = [0u8; 16];
                t.copy_from_slice(tag);
                id_tags.push(Some(t));
                offset += 16;
            } else {
                id_tags.push(None);
            }
        }
        let max_payload = match payload_code {
            0..=6 => 2048u32 << payload_code,
            _ => 0,
        };
        Ok(DtsUhdConfig {
            udts: data.to_vec(),
            decoder_profile: profile_code + 2,
            frame_duration: 512 << frame_code,
            max_payload,
            num_presentations,
            channel_mask,
            base_sample_rate: if base_code == 0 { 44_100 } else { 48_000 },
            sample_rate_mod: 1 << rate_mod,
            representation_type,
            stream_index,
            id_tags,
            expansion_box_present,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Profile 3 (`dtsy`), 2048-sample frames, 5.1.4 mask 0x0180A03F, one presentation, 48 kHz.
    fn profile3() -> Vec<u8> {
        // 000001 (profile code 1) 10 (2048) | 001 (4096 B) 00000 (1 presentation)
        let mut v = vec![0b0000_0110, 0b0010_0000];
        v.extend_from_slice(&0x0180_A03Fu32.to_be_bytes());
        // base 1, mod 0, representation 7, stream 0, expansion 0, then IDTagPresent[0] = 0
        // bits: 1 00 111 000 0 0 -> 1001 1100 | 0000 0000
        v.extend_from_slice(&[0b1001_1100, 0b0000_0000]);
        v
    }

    #[test]
    fn parses_profile3_box() {
        let c = DtsUhdConfig::parse(&profile3()).unwrap();
        assert_eq!(c.decoder_profile, 3);
        assert_eq!(c.frame_duration, 2048);
        assert_eq!(c.max_payload, 4096);
        assert_eq!(c.num_presentations, 1);
        assert_eq!(c.channel_mask, 0x0180_A03F);
        assert_eq!(c.sample_rate(), 48_000);
        assert_eq!(c.representation_type, 7);
        assert_eq!(c.stream_index, 0);
        assert_eq!(c.id_tags, vec![None]);
        assert!(!c.expansion_box_present);
        assert_eq!(c.udts, profile3());
    }

    #[test]
    fn reads_id_tags_after_alignment() {
        let mut v = profile3();
        // two presentations (code 1), both IDTagPresent bits set (bits 2 and 3 of the last byte)
        v[1] = 0b0010_0001;
        let n = v.len();
        v[n - 1] = 0b0011_0000;
        v.extend_from_slice(&[0xAA; 16]);
        v.extend_from_slice(&[0xBB; 16]);
        let c = DtsUhdConfig::parse(&v).unwrap();
        assert_eq!(c.num_presentations, 2);
        assert_eq!(c.id_tags, vec![Some([0xAA; 16]), Some([0xBB; 16])]);
    }

    #[test]
    fn truncated_is_an_error() {
        assert!(DtsUhdConfig::parse(&[0, 0, 0]).is_err());
        let mut v = profile3();
        let n = v.len();
        v[n - 1] = 0b0010_0000; // IDTagPresent[0] = 1 with no tag bytes following
        assert!(DtsUhdConfig::parse(&v).is_err());
    }
}
