//! A decoded frame: linear photosite values with their geometry (RDD 30 files and RDD 54 elements).

use crate::error::{Error, Result};
use crate::header::{HEADER_LEN, Header, MAX_SIDE, Rect, parse_header};
use crate::linearize::linear_table;
use crate::unpack::{MAX_PHOTOSITES, Packing, unpack};

/// The colour filter array layout: the colours of the 2 x 2 block at the top-left photosite.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cfa {
    /// Row 0 green, red; row 1 blue, green. The layout of every `.ari` file (RDD 30 §6.2.1).
    Grbg,
    Gbrg,
    Bggr,
    Rggb,
}

impl Cfa {
    /// The colour indices (0 red, 1 green, 2 blue) of the 2 x 2 block, row by row.
    pub fn block(self) -> [u8; 4] {
        match self {
            Cfa::Grbg => [1, 0, 2, 1],
            Cfa::Gbrg => [1, 2, 0, 1],
            Cfa::Bggr => [2, 1, 1, 0],
            Cfa::Rggb => [0, 1, 1, 2],
        }
    }

    /// The colour (0 red, 1 green, 2 blue) of the photosite at column `x`, row `y`.
    pub fn color(self, x: usize, y: usize) -> u8 {
        let b = self.block();
        b.get((y & 1) * 2 + (x & 1)).copied().unwrap_or(1)
    }
}

/// Linear photosite values of one frame, in sensor order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Photosites {
    pub width: u32,
    pub height: u32,
    pub cfa: Cfa,
    /// The area handed on after reconstruction.
    pub active: Rect,
    /// The active area plus the photosites reconstruction needs around it.
    pub full: Rect,
    /// Bits of the linear values: 16 from 12-bit AL data, 18 from 13-bit AL data. The black level
    /// of 16-bit data is 256.
    pub linear_bits: u32,
    /// `width * height` linear values.
    pub samples: Vec<u32>,
}

/// Unpack and linearize `data` (the image bytes) into [`Photosites`].
pub fn photosites_from_packed(data: &[u8], width: u32, height: u32, cfa: Cfa, packing: Packing, active: Rect, full: Rect) -> Result<Photosites> {
    if width == 0 || height == 0 || width > MAX_SIDE || height > MAX_SIDE {
        return Err(Error::TooLarge { width: u64::from(width), height: u64::from(height) });
    }
    let n = (width as usize)
        .checked_mul(height as usize)
        .filter(|&n| n <= MAX_PHOTOSITES)
        .ok_or(Error::TooLarge { width: u64::from(width), height: u64::from(height) })?;
    let codes = unpack(data, n, packing)?;
    let bits = packing.bits();
    let table = linear_table(bits);
    let samples = codes.iter().map(|&c| table.get(usize::from(c)).copied().unwrap_or(0)).collect();
    Ok(Photosites { width, height, cfa, active, full, linear_bits: if bits == 13 { 18 } else { 16 }, samples })
}

/// Decode a whole `.ari` file: the header and the linear photosites.
pub fn decode_ari(file: &[u8]) -> Result<(Header, Photosites)> {
    let header = parse_header(file)?;
    let img = &header.image;
    let start = img.data_offset as usize;
    let end = start.checked_add(img.data_size as usize).ok_or(Error::Invalid("image data size"))?;
    if start < HEADER_LEN {
        return Err(Error::Invalid("image data offset"));
    }
    let Some(data) = file.get(start..end) else {
        return Err(Error::Truncated { what: "image data", need: end, have: file.len() });
    };
    let ph = photosites_from_packed(data, img.width, img.height, Cfa::Grbg, Packing::Packed12, img.active, img.full)?;
    Ok((header, ph))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::header::testing::{Spec, build};
    use crate::unpack::tests::rdd30_pack;

    /// A file of `w` x `h` photosites whose codes are `code(i)`.
    pub(crate) fn make_ari(spec: &Spec, code: impl Fn(usize) -> u16) -> Vec<u8> {
        let n = (spec.width * spec.height) as usize;
        let codes: Vec<u16> = (0..n).map(code).collect();
        let packed = rdd30_pack(&codes);
        let spec = Spec { data_size: packed.len() as u32, ..spec.clone() };
        let mut f = build(&spec);
        f.extend_from_slice(&packed);
        f
    }

    #[test]
    fn cfa_blocks() {
        assert_eq!([Cfa::Grbg.color(0, 0), Cfa::Grbg.color(1, 0), Cfa::Grbg.color(0, 1), Cfa::Grbg.color(1, 1)], [1, 0, 2, 1]);
        assert_eq!(Cfa::Rggb.color(2, 2), 0);
        assert_eq!(Cfa::Bggr.color(1, 1), 0);
    }

    #[test]
    fn decodes_a_synthetic_file() {
        let spec = Spec::default();
        let f = make_ari(&spec, |i| (i as u16 * 37) & 0xFFF);
        let (h, p) = decode_ari(&f).unwrap();
        assert_eq!((p.width, p.height, p.linear_bits), (16, 8, 16));
        assert_eq!(p.samples.len(), 128);
        assert_eq!(p.samples[0], 0);
        assert_eq!(p.samples[1], 37);
        assert_eq!(h.image.data_size as usize, f.len() - 4096);
    }

    #[test]
    fn truncated_data_is_an_error() {
        let f = make_ari(&Spec::default(), |i| i as u16);
        assert!(matches!(decode_ari(&f[..f.len() - 4]), Err(Error::Truncated { .. })));
        // a data size smaller than the packed image
        let mut f2 = f.clone();
        f2[16 + 56..16 + 60].copy_from_slice(&8u32.to_le_bytes());
        assert!(decode_ari(&f2).is_err());
    }
}
