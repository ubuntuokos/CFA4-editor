//! Field pictures (interlaced video coded as separate fields; ADR 0013, VVC-02).
//!
//! A field-coded sequence (`sps_field_seq_flag` = 1) codes each field as a picture of half the
//! frame height; the frame-field information SEI message (payload type 168, H.274 § 8.19) names
//! the parity of each. A player shows the two fields of a frame woven together (the first
//! field's rows are the even rows when it is the top field). This module reads the SEI message
//! from the NAL units of one access unit; pairing and weaving are the decoder adapter's job.

use cfa4_bitstream::{BitReader, unescape_rbsp};

use crate::nal::{NalHeader, NalType};

/// The payload type of the frame-field information SEI message.
const FRAME_FIELD_INFO: u32 = 168;
/// The most SEI bytes read per NAL unit: the message is a few bytes, and a hostile unit is
/// not scanned further.
const MAX_SEI_BYTES: usize = 256;

/// Which field of a frame a picture is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parity {
    Top,
    Bottom,
}

/// The parity of the field picture an access unit holds: `Some` when its frame-field information
/// SEI message says `ffi_field_pic_flag` is 1, `None` for a frame (or no such message).
pub fn field_parity(nals: &[&[u8]]) -> Option<Parity> {
    for nal in nals {
        let Ok(h) = NalHeader::parse(nal) else { continue };
        if h.nal_type != NalType::PrefixSei {
            continue;
        }
        let rbsp = unescape_rbsp(nal.get(2..nal.len().min(2 + MAX_SEI_BYTES)).unwrap_or(&[]));
        if let Some(p) = parity_in_sei(&rbsp) {
            return p;
        }
    }
    None
}

/// Walks the SEI messages of one SEI RBSP (§ 7.3.5): `Some(parity)` once the frame-field message
/// is found (the parity itself is `None` for a frame), `None` when the RBSP has none.
fn parity_in_sei(rbsp: &[u8]) -> Option<Option<Parity>> {
    let mut pos = 0usize;
    // the last byte holds the trailing bits
    while pos + 2 <= rbsp.len().saturating_sub(1) {
        let (ty, next) = read_ff_coded(rbsp, pos)?;
        let (size, body) = read_ff_coded(rbsp, next)?;
        let size = usize::try_from(size).ok()?;
        let payload = rbsp.get(body..body.checked_add(size)?)?;
        if ty == FRAME_FIELD_INFO {
            let mut r = BitReader::new(payload);
            let field_pic = r.read_bit().ok()?;
            if !field_pic {
                return Some(None);
            }
            let bottom = r.read_bit().ok()?;
            return Some(Some(if bottom { Parity::Bottom } else { Parity::Top }));
        }
        pos = body + size;
    }
    None
}

/// An SEI payload type or size: bytes of 0xFF add 255 each, the first other byte ends it.
fn read_ff_coded(data: &[u8], mut pos: usize) -> Option<(u32, usize)> {
    let mut value = 0u32;
    loop {
        let b = *data.get(pos)?;
        pos += 1;
        value = value.checked_add(u32::from(b))?;
        if b != 0xFF {
            return Some((value, pos));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A prefix SEI NAL unit (type 23) carrying one message.
    fn sei(ty: u8, payload: &[u8]) -> Vec<u8> {
        let mut v = vec![0x00, 23 << 3 | 1, ty, payload.len() as u8];
        v.extend_from_slice(payload);
        v.push(0x80);
        v
    }

    #[test]
    fn the_conformance_stream_messages() {
        // bytes seen in the JVET FIELD_A_4 stream: top field, bottom field
        assert_eq!(field_parity(&[&sei(168, &[0x82])]), Some(Parity::Top));
        assert_eq!(field_parity(&[&sei(168, &[0xC2])]), Some(Parity::Bottom));
    }

    #[test]
    fn a_frame_and_other_messages_are_not_fields() {
        assert_eq!(field_parity(&[&sei(168, &[0x00])]), None);
        assert_eq!(field_parity(&[&sei(5, &[0xC2])]), None);
        assert_eq!(field_parity(&[]), None);
    }

    #[test]
    fn hostile_units_are_not_fields_and_do_not_panic() {
        for len in 0..12usize {
            for fill in [0x00u8, 0xFF, 0x80, 0xA8] {
                let mut nal = vec![0x00, 23 << 3 | 1];
                nal.extend(std::iter::repeat_n(fill, len));
                let _ = field_parity(&[&nal]);
            }
        }
        // a size that runs past the end
        let mut nal = vec![0x00, 23 << 3 | 1, 168, 0xFF, 0xFF, 0xFF];
        nal.push(0x82);
        assert_eq!(field_parity(&[&nal]), None);
    }
}
