//! Unpacking of the packed approximately logarithmic (AL) photosite values into 16-bit words
//! (RDD 30 §6.2.3-6.2.4, RDD 31 §5.1, RDD 54 §6.2.1).
//!
//! The stored bytes are read as 32-bit little-endian words; the values are the consecutive
//! 12-bit (or 13-bit) fields of that bit stream starting at the most significant bit of the first
//! word. Three layouts exist:
//!
//! - [`Packing::Reverse12`] and [`Packing::Packed13`]: the fields in stream order are the
//!   photosites in sensor traversal order;
//! - [`Packing::Packed12`] (the `.ari` file layout): the same, then the two values of every pair
//!   are swapped.

use crate::error::{Error, Result};

/// Largest number of photosites a frame may hold (an allocation limit, about 134 million).
pub const MAX_PHOTOSITES: usize = 1 << 27;

/// How AL values are packed into 32-bit words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packing {
    /// 12-bit values, stream order then each pair swapped (RDD 30 files, RDD 54 "12-bit packed").
    Packed12,
    /// 12-bit values in stream order (RDD 54 "12-bit reverse packed").
    Reverse12,
    /// 13-bit values in stream order (RDD 54 "13-bit packed", 18-bit photosite data).
    Packed13,
}

impl Packing {
    /// Bits per stored value.
    pub fn bits(self) -> u32 {
        match self {
            Packing::Packed12 | Packing::Reverse12 => 12,
            Packing::Packed13 => 13,
        }
    }

    /// Bytes holding `photosites` values: whole 32-bit words, the last one possibly part padding.
    /// `None` when the size overflows.
    pub fn packed_len(self, photosites: usize) -> Option<usize> {
        let bits = photosites.checked_mul(self.bits() as usize)?;
        let words = bits.div_ceil(32);
        words.checked_mul(4)
    }
}

/// Unpack `photosites` AL values from `data` (exactly the image bytes, or more; extra bytes are
/// ignored). The values are in sensor traversal order, each in the low bits of a `u16`.
pub fn unpack(data: &[u8], photosites: usize, packing: Packing) -> Result<Vec<u16>> {
    if photosites > MAX_PHOTOSITES {
        return Err(Error::TooLarge { width: photosites as u64, height: 1 });
    }
    if packing == Packing::Packed12 && !photosites.is_multiple_of(2) {
        return Err(Error::Invalid("photosite count for 12-bit packed data (must be even)"));
    }
    let need = packing.packed_len(photosites).ok_or(Error::Invalid("packed size"))?;
    let have = data.len();
    let Some(data) = data.get(..need) else {
        return Err(Error::Truncated { what: "packed image data", need, have });
    };
    let bits = packing.bits();
    let mask = (1u64 << bits) - 1;
    let mut out = Vec::with_capacity(photosites);
    let mut acc = 0u64;
    let mut held = 0u32;
    'words: for word in data.chunks_exact(4) {
        let w = u32::from_le_bytes([word[0], word[1], word[2], word[3]]);
        acc = (acc << 32) | u64::from(w);
        held += 32;
        while held >= bits {
            if out.len() == photosites {
                break 'words;
            }
            held -= bits;
            out.push(((acc >> held) & mask) as u16);
        }
    }
    if packing == Packing::Packed12 {
        for pair in out.chunks_exact_mut(2) {
            pair.swap(0, 1);
        }
    }
    Ok(out)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Pack AL values: MSB-first bit stream into little-endian 32-bit words (test helper).
    fn pack_stream(values: &[u16], bits: u32) -> Vec<u8> {
        let mut words = Vec::new();
        let (mut acc, mut held) = (0u64, 0u32);
        for &v in values {
            acc = (acc << bits) | u64::from(v);
            held += bits;
            while held >= 32 {
                held -= 32;
                words.push(((acc >> held) & 0xFFFF_FFFF) as u32);
            }
        }
        if held > 0 {
            words.push(((acc << (32 - held)) & 0xFFFF_FFFF) as u32);
        }
        words.iter().flat_map(|w| w.to_le_bytes()).collect()
    }

    /// The 4-words-to-3-words routine of RDD 30 §6.2.3.1, with the sixth value (bits 11:0 of the third
    /// output word) completed: the layout is the only one that holds all eight values.
    pub(crate) fn rdd30_pack(values: &[u16]) -> Vec<u8> {
        let mut out = Vec::new();
        for block in values.chunks_exact(8) {
            let p: Vec<u32> = block.iter().map(|&v| u32::from(v)).collect();
            let w0 = (p[1] << 20) & 0xFFF0_0000 | (p[0] << 8) & 0x000F_FF00 | (p[3] >> 4) & 0xFF;
            let w1 = (p[3] << 28) & 0xF000_0000 | (p[2] << 16) & 0x0FFF_0000 | (p[5] << 4) & 0xFFF0 | (p[4] >> 8) & 0xF;
            let w2 = (p[4] << 24) & 0xFF00_0000 | (p[7] << 12) & 0x00FF_F000 | p[6] & 0xFFF;
            for w in [w0, w1, w2] {
                out.extend_from_slice(&w.to_le_bytes());
            }
        }
        out
    }

    fn sample(n: usize, bits: u32) -> Vec<u16> {
        let mask = (1u32 << bits) - 1;
        (0..n as u32).map(|i| ((i.wrapping_mul(2_654_435_761) >> 7) & mask) as u16).collect()
    }

    #[test]
    fn packed12_matches_the_document_routine() {
        let values = sample(8 * 50, 12);
        let bytes = rdd30_pack(&values);
        assert_eq!(unpack(&bytes, values.len(), Packing::Packed12).unwrap(), values);
    }

    #[test]
    fn reverse12_is_the_stream_order() {
        let values = sample(8 * 40, 12);
        let bytes = pack_stream(&values, 12);
        assert_eq!(unpack(&bytes, values.len(), Packing::Reverse12).unwrap(), values);
    }

    #[test]
    fn packed13_round_trips_with_a_padded_last_word() {
        let values = sample(101, 13);
        let bytes = pack_stream(&values, 13);
        assert_eq!(bytes.len(), Packing::Packed13.packed_len(101).unwrap());
        assert_eq!(unpack(&bytes, 101, Packing::Packed13).unwrap(), values);
    }

    #[test]
    fn short_data_and_odd_counts_are_errors() {
        assert!(matches!(unpack(&[0; 11], 8, Packing::Packed12), Err(Error::Truncated { .. })));
        assert!(unpack(&[0; 64], 7, Packing::Packed12).is_err());
        assert!(unpack(&[], usize::MAX, Packing::Packed13).is_err());
        assert_eq!(unpack(&[], 0, Packing::Packed13).unwrap(), Vec::<u16>::new());
    }
}
