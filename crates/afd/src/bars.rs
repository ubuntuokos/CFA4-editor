//! Bar Data (ST 2016-1 §6, Table 3) and its five-byte coding (§9.2, Tables 5 and 6).

use crate::AfdError;

const MAX_VALUE: u32 = 0x3fff;

/// Bar Data of one frame: no bars, a top and bottom pair, or a left and right pair (never both
/// pairs, §6). The numbers are line and pixel numbers of the production format (Table 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BarData {
    /// No bar data; the four value bytes of the coding are ignored.
    None,
    /// Last line of the top bar and first line of the bottom bar.
    TopBottom {
        /// Line number of the last line of the top bar.
        top_end: u16,
        /// Line number of the first line of the bottom bar.
        bottom_start: u16,
    },
    /// Last pixel of the left bar and first pixel of the right bar.
    LeftRight {
        /// Pixel number of the last pixel of the left bar.
        left_end: u16,
        /// Pixel number of the first pixel of the right bar.
        right_start: u16,
    },
}

fn field(v: u16) -> Result<[u8; 2], AfdError> {
    if u32::from(v) > MAX_VALUE {
        return Err(AfdError::BarValue(u32::from(v)));
    }
    Ok((0xc000 | v).to_be_bytes())
}

fn value(hi: u8, lo: u8) -> Result<u16, AfdError> {
    let w = u16::from_be_bytes([hi, lo]);
    if w & 0xc000 != 0xc000 {
        return Err(AfdError::BarMarker(w));
    }
    Ok(w & 0x3fff)
}

impl BarData {
    /// The five bytes: the flags byte, then two 16-bit values with `11` marker bits. A value
    /// above 14 bits is an error. The unused value fields are all zero (§9.2.2).
    pub fn to_bytes(self) -> Result<[u8; 5], AfdError> {
        let (flags, a, b) = match self {
            BarData::None => (0u8, [0, 0], [0, 0]),
            BarData::TopBottom { top_end, bottom_start } => (0b1100_0000, field(top_end)?, field(bottom_start)?),
            BarData::LeftRight { left_end, right_start } => (0b0011_0000, field(left_end)?, field(right_start)?),
        };
        Ok([flags, a[0], a[1], b[0], b[1]])
    }

    /// Reads the five bytes. The flags must be none, top and bottom, or left and right; the low
    /// nibble of the flags byte is `0000` or the ATSC A/53 practice `1111`; flagged values need
    /// their marker bits. With no flags the value bytes are ignored (§9.2.1).
    pub fn from_bytes(b: &[u8; 5]) -> Result<BarData, AfdError> {
        if !matches!(b[0] & 0x0f, 0x0 | 0xf) {
            return Err(AfdError::ReservedBits("bar data flags"));
        }
        match b[0] >> 4 {
            0b0000 => Ok(BarData::None),
            0b1100 => Ok(BarData::TopBottom { top_end: value(b[1], b[2])?, bottom_start: value(b[3], b[4])? }),
            0b0011 => Ok(BarData::LeftRight { left_end: value(b[1], b[2])?, right_start: value(b[3], b[4])? }),
            f => Err(AfdError::BarFlags(f)),
        }
    }
}
