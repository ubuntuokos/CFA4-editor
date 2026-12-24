//! Mapping of ARRIRAW to MXF (RDD 54): the labels that identify the coding and the colour filter
//! array, and extraction of the photosites from a picture element value. The KLV container itself
//! is read by `cfa4-mxf`; the caller hands the element value and the descriptor values here.
//!
//! Universal labels are compared ignoring byte 8 (the registry version).

use crate::error::{Error, Result};
use crate::frame::{Cfa, Photosites, photosites_from_packed};
use crate::header::Rect;
use crate::unpack::Packing;

/// A 16-byte SMPTE universal label.
pub type Ul = [u8; 16];

/// Essence container label of ARRIRAW packed pictures.
pub const EC_PACKED: Ul = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x0d, 0x01, 0x03, 0x01, 0x02, 0x22, 0x01, 0x00];
/// Essence container label of ARRIRAW HDE pictures (not decoded here).
pub const EC_HDE: Ul = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x0d, 0x01, 0x03, 0x01, 0x02, 0x22, 0x02, 0x00];
/// Key of a picture element of the ARRIRAW essence container; bytes 13 to 16 (count, type, element
/// count, element number) vary.
pub const PICTURE_ELEMENT_PREFIX: [u8; 12] = [0x06, 0x0e, 0x2b, 0x34, 0x01, 0x02, 0x01, 0x01, 0x0d, 0x01, 0x03, 0x01];
/// Key of the CFA subdescriptor.
pub const CFA_SUBDESCRIPTOR_KEY: Ul = [0x06, 0x0e, 0x2b, 0x34, 0x02, 0x7f, 0x01, 0x01, 0x0e, 0x17, 0x01, 0x01, 0x01, 0x00, 0x00, 0x00];

const CODING_PREFIX: [u8; 12] = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x04, 0x01, 0x02, 0x01];
const CFA_PREFIX: [u8; 12] = [0x06, 0x0e, 0x2b, 0x34, 0x04, 0x01, 0x01, 0x0d, 0x0e, 0x17, 0x01, 0x01];

/// The coding of the stored photosite values (the picture coding label of the descriptor).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Coding {
    Packed12,
    ReversePacked12,
    Packed13,
    /// Reduced-size (HDE) coding: recognised but not decoded.
    Hde12,
    Hde13,
}

/// Compare two labels ignoring byte 8 (the registry version).
pub fn ul_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).enumerate().all(|(i, (x, y))| i == 7 || x == y)
}

/// Whether `key` is the key of an ARRIRAW picture element (item type 0x15, element type 0x1c).
pub fn is_picture_element_key(key: &[u8]) -> bool {
    key.len() == 16 && ul_eq(&key[..12], &PICTURE_ELEMENT_PREFIX) && key[12] == 0x15 && key[14] == 0x1c
}

/// The coding named by a picture coding label.
pub fn coding_from_label(ul: &[u8]) -> Result<Coding> {
    if ul.len() != 16 || !ul_eq(&ul[..12], &CODING_PREFIX) {
        return Err(Error::Invalid("picture coding label"));
    }
    match (ul[12], ul[13], ul[14], ul[15]) {
        (2, 1, 1, 1) => Ok(Coding::Packed12),
        (2, 1, 1, 2) => Ok(Coding::ReversePacked12),
        (2, 1, 1, 3) => Ok(Coding::Packed13),
        (2, 1, 2, 1) => Ok(Coding::Hde12),
        (2, 1, 2, 2) => Ok(Coding::Hde13),
        _ => Err(Error::Unsupported { what: "picture coding label", value: u64::from(u32::from_be_bytes([ul[12], ul[13], ul[14], ul[15]])) }),
    }
}

/// The colour filter array named by a CFA layout label.
pub fn cfa_from_label(ul: &[u8]) -> Result<Cfa> {
    if ul.len() != 16 || !ul_eq(&ul[..12], &CFA_PREFIX) {
        return Err(Error::Invalid("CFA layout label"));
    }
    match (ul[12], ul[13], ul[14], ul[15]) {
        (1, 1, 0, 0) => Ok(Cfa::Grbg),
        (1, 2, 0, 0) => Ok(Cfa::Gbrg),
        (1, 3, 0, 0) => Ok(Cfa::Bggr),
        (1, 4, 0, 0) => Ok(Cfa::Rggb),
        _ => Err(Error::Unsupported { what: "CFA layout label", value: u64::from(u32::from_be_bytes([ul[12], ul[13], ul[14], ul[15]])) }),
    }
}

/// Photosites of a picture element value: `image_start_offset` bytes of padding, then the packed
/// image. HDE codings are refused. The whole array is the active and the full area; the active
/// area of the file is metadata of RDD 55, outside this reader.
pub fn photosites_from_element(value: &[u8], image_start_offset: usize, width: u32, height: u32, cfa: Cfa, coding: Coding) -> Result<Photosites> {
    let packing = match coding {
        Coding::Packed12 => Packing::Packed12,
        Coding::ReversePacked12 => Packing::Reverse12,
        Coding::Packed13 => Packing::Packed13,
        Coding::Hde12 => return Err(Error::Unsupported { what: "HDE coding", value: 12 }),
        Coding::Hde13 => return Err(Error::Unsupported { what: "HDE coding", value: 13 }),
    };
    let Some(data) = value.get(image_start_offset..) else {
        return Err(Error::Truncated { what: "picture element", need: image_start_offset, have: value.len() });
    };
    let r = Rect { left: 0, top: 0, width, height };
    photosites_from_packed(data, width, height, cfa, packing, r, r)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unpack::tests::rdd30_pack;

    fn label(prefix: &[u8; 12], last: [u8; 4], version: u8) -> Vec<u8> {
        let mut v = prefix.to_vec();
        v.extend_from_slice(&last);
        v[7] = version;
        v
    }

    #[test]
    fn labels() {
        assert_eq!(coding_from_label(&label(&CODING_PREFIX, [2, 1, 1, 1], 0x0d)), Ok(Coding::Packed12));
        assert_eq!(coding_from_label(&label(&CODING_PREFIX, [2, 1, 1, 2], 0x0e)), Ok(Coding::ReversePacked12));
        assert_eq!(coding_from_label(&label(&CODING_PREFIX, [2, 1, 1, 3], 0x0d)), Ok(Coding::Packed13));
        assert_eq!(coding_from_label(&label(&CODING_PREFIX, [2, 1, 2, 2], 0x0d)), Ok(Coding::Hde13));
        assert!(coding_from_label(&label(&CODING_PREFIX, [2, 1, 9, 9], 0x0d)).is_err());
        assert!(coding_from_label(&[0; 16]).is_err());
        assert_eq!(cfa_from_label(&label(&CFA_PREFIX, [1, 1, 0, 0], 0x0d)), Ok(Cfa::Grbg));
        assert_eq!(cfa_from_label(&label(&CFA_PREFIX, [1, 4, 0, 0], 0x0d)), Ok(Cfa::Rggb));
        assert!(cfa_from_label(&label(&CFA_PREFIX, [1, 5, 0, 0], 0x0d)).is_err());
        assert!(cfa_from_label(&[1, 2, 3]).is_err());
        assert!(ul_eq(&EC_PACKED, &{
            let mut x = EC_PACKED;
            x[7] = 0x0e;
            x
        }));
        assert!(!ul_eq(&EC_PACKED, &EC_HDE));
        let mut key = PICTURE_ELEMENT_PREFIX.to_vec();
        key.extend_from_slice(&[0x15, 0x01, 0x1c, 0x01]);
        assert!(is_picture_element_key(&key));
        key[12] = 0x16;
        assert!(!is_picture_element_key(&key));
        assert!(!is_picture_element_key(&key[..8]));
    }

    #[test]
    fn element_value_with_start_offset() {
        let codes: Vec<u16> = (0..64).map(|i| (i * 61) as u16 & 0xFFF).collect();
        let mut value = vec![0xEE; 64];
        value.extend(rdd30_pack(&codes));
        let p = photosites_from_element(&value, 64, 8, 8, Cfa::Rggb, Coding::Packed12).unwrap();
        assert_eq!(p.samples[1], 61);
        assert_eq!((p.cfa, p.linear_bits), (Cfa::Rggb, 16));
        assert!(matches!(photosites_from_element(&value, 64, 16, 8, Cfa::Rggb, Coding::Packed12), Err(Error::Truncated { .. })));
        assert!(matches!(photosites_from_element(&value, 4096, 8, 8, Cfa::Rggb, Coding::Packed12), Err(Error::Truncated { .. })));
        assert!(matches!(photosites_from_element(&value, 64, 8, 8, Cfa::Rggb, Coding::Hde12), Err(Error::Unsupported { .. })));
    }
}
