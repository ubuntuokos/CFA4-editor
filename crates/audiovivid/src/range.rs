// SPDX-License-Identifier: GPL-3.0-or-later
//! Range decoder over 16-bit cumulative frequency tables (total 65536, tables B.1 and B.9).
//!
//! **Unverified assumption.** GY/T 363-2023 gives the code tables but not the range coder itself
//! (initialisation, renormalisation, termination); it refers to the reference software. This is a
//! carry-propagating 32-bit range decoder in the style of the LZMA coder (one leading zero byte, four
//! code bytes, renormalisation below 2^24), generalised to 16-bit cumulative tables. It is tested only
//! against the matching test-only encoder in this file, not against a real Audio Vivid stream.

use crate::error::{Error, Result};

const TOP: u32 = 1 << 24;
/// Bytes read past the end of the data (as zeros) before the decoder reports truncation.
const MAX_OVERRUN: usize = 4;

/// Range decoder over a byte slice.
pub struct RangeDecoder<'a> {
    data: &'a [u8],
    pos: usize,
    overrun: usize,
    range: u32,
    code: u32,
}

impl<'a> RangeDecoder<'a> {
    /// Starts decoding `data`. Needs at least the five initialisation bytes.
    pub fn new(data: &'a [u8]) -> Result<Self> {
        if data.len() < 5 {
            return Err(Error::Truncated);
        }
        if data[0] != 0 {
            return Err(Error::Malformed("range coder stream does not start with a zero byte"));
        }
        let code = u32::from_be_bytes([data[1], data[2], data[3], data[4]]);
        Ok(RangeDecoder { data, pos: 5, overrun: 0, range: u32::MAX, code })
    }

    fn next_byte(&mut self) -> u8 {
        match self.data.get(self.pos) {
            Some(&b) => {
                self.pos += 1;
                b
            }
            None => {
                self.overrun += 1;
                0
            }
        }
    }

    /// Decodes one symbol (an index into `cdf`, which holds `symbols + 1` ascending boundaries from 0
    /// to 65536). Fails on a malformed table, on a value outside every interval or after the data is
    /// used up.
    pub fn decode(&mut self, cdf: &[u32]) -> Result<usize> {
        if cdf.len() < 2 || cdf.first() != Some(&0) || cdf.last() != Some(&65_536) {
            return Err(Error::Malformed("range coding table is not a cumulative table over 0..=65536"));
        }
        let r = self.range >> 16;
        if r == 0 {
            return Err(Error::Malformed("range coder state collapsed"));
        }
        let v = (self.code / r).min(65_535);
        // largest s with cdf[s] <= v
        let s = cdf.partition_point(|&c| c <= v).saturating_sub(1);
        if s + 1 >= cdf.len() {
            return Err(Error::Malformed("range coding table has no interval for the value"));
        }
        let (lo, hi) = (cdf[s], cdf[s + 1]);
        if hi <= lo {
            return Err(Error::Malformed("empty interval in range coding table"));
        }
        self.code -= lo * r;
        self.range = (hi - lo) * r;
        while self.range < TOP {
            self.range <<= 8;
            self.code = self.code << 8 | u32::from(self.next_byte());
        }
        if self.overrun > MAX_OVERRUN {
            return Err(Error::Truncated);
        }
        Ok(s)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Test-only encoder matching [`RangeDecoder`].
    pub(crate) struct Encoder {
        low: u64,
        range: u32,
        cache: u8,
        cache_size: u64,
        pub out: Vec<u8>,
    }

    impl Encoder {
        pub fn new() -> Self {
            Encoder { low: 0, range: u32::MAX, cache: 0, cache_size: 1, out: Vec::new() }
        }
        fn shift_low(&mut self) {
            if self.low < 0xFF00_0000 || self.low >= 1 << 32 {
                let carry = (self.low >> 32) as u8;
                let mut c = self.cache;
                loop {
                    self.out.push(c.wrapping_add(carry));
                    c = 0xFF;
                    self.cache_size -= 1;
                    if self.cache_size == 0 {
                        break;
                    }
                }
                self.cache = (self.low >> 24) as u8;
            }
            self.cache_size += 1;
            self.low = (self.low & 0x00FF_FFFF) << 8;
        }
        pub fn encode(&mut self, cdf: &[u32], s: usize) {
            let r = self.range >> 16;
            self.low += u64::from(cdf[s] * r);
            self.range = (cdf[s + 1] - cdf[s]) * r;
            while self.range < TOP {
                self.range <<= 8;
                self.shift_low();
            }
        }
        pub fn finish(mut self) -> Vec<u8> {
            for _ in 0..5 {
                self.shift_low();
            }
            self.out
        }
    }

    #[test]
    fn round_trip_over_the_real_tables() {
        let tables: Vec<&[u32]> = crate::nn_tables::BASE_CDFS.iter().chain(crate::nn_tables::CONTEXT_CDFS.iter()).copied().collect();
        let mut seq = Vec::new();
        let mut x = 12345u32;
        for i in 0..3000usize {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let t = (x >> 8) as usize % tables.len();
            let n = tables[t].len() - 1;
            seq.push((t, (x >> 4) as usize % n.min(1 + i % 7)));
        }
        let mut e = Encoder::new();
        for &(t, s) in &seq {
            e.encode(tables[t], s);
        }
        let bytes = e.finish();
        let mut d = RangeDecoder::new(&bytes).expect("start");
        for &(t, s) in &seq {
            assert_eq!(d.decode(tables[t]).expect("symbol"), s);
        }
    }

    #[test]
    fn hostile_input_is_an_error() {
        assert_eq!(RangeDecoder::new(&[0, 1]).err(), Some(Error::Truncated));
        assert!(RangeDecoder::new(&[1, 0, 0, 0, 0]).is_err());
        let mut d = RangeDecoder::new(&[0; 6]).expect("start");
        assert!(d.decode(&[0, 5]).is_err());
        let t = crate::nn_tables::BASE_CDFS[3];
        let mut n = 0;
        while d.decode(t).is_ok() {
            n += 1;
            assert!(n < 1000, "never reports the end of the data");
        }
    }
}
