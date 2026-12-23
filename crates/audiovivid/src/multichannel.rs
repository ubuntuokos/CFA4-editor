// SPDX-License-Identifier: GPL-3.0-or-later
//! Multi-channel side information, bit allocation and upmixing (7.6).
//!
//! From the text: `DecodeMcSideBits()` (table 21), the bit allocation steps a) to d) with formula (11) and the
//! pre-allocation of silent and LFE channels, and the upmixing (M/S of the dual-channel mode followed by the
//! inverse ILD with table B.24). Assumptions and gaps, each marked in the code:
//!
//! - `channelPairIndex` is "parsed to obtain ch1 and ch2" without a stated mapping: [`pair_channels`] enumerates
//!   the pairs `(0,1), (0,2), ..., (0,n-1), (1,2), ...` of the `coupleChNum` coupled channels (assumed).
//! - Step c) ("allocate the remaining bytes again by `chBitRatios`") is read as a second pass of formula (11)
//!   over the bytes left by the integer division; step d) gives what is still left to the channel with the most
//!   bytes (the first one on a tie). `channelBytes` includes the 8 safe bytes (assumed).
//! - Step e) (the upper limit per channel and the redistribution of the excess) is not specified: the limit is a
//!   caller parameter and exceeding it is `Unsupported`.
//! - The table the text calls B.26 (the ILD code table) is table B.24 of the annex; it has 30 entries
//!   (indices 30 and 31 of the 5-bit `mcIld` are not defined and are rejected).
use crate::error::{Error, Result};
use crate::stereo::ms_upmix;
use cfa4_bitstream::BitReader;

/// Table B.24, `mcIldCodebook` (values as printed in the standard).
#[allow(clippy::excessive_precision)]
pub const MC_ILD_CODEBOOK: [f32; 30] = [
    1.777777778,
    0.750000000,
    0.562500000,
    3.200000000,
    5.333333333,
    0.812500000,
    1.066666667,
    4.000000000,
    0.187500000,
    1.142857143,
    0.437500000,
    1.454545455,
    0.125000000,
    0.625000000,
    2.285714286,
    0.500000000,
    16.00000000,
    2.000000000,
    0.875000000,
    0.250000000,
    1.333333333,
    0.375000000,
    1.600000000,
    8.000000000,
    0.687500000,
    0.062500000,
    1.230769231,
    0.312500000,
    0.937500000,
    2.666666667,
];

/// Bytes pre-allocated to a silent channel and the safe bytes of every other channel.
pub const SAFE_BYTES: u32 = 8;
/// Upper bound on the number of coupled channels (the largest layout has far fewer).
const MAX_COUPLE_CH: u32 = 64;

/// One channel pair of `DecodeMcSideBits()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct McPair {
    /// `channelPairIndex`.
    pub pair_index: u32,
    /// `mcIld` of the first channel of the pair.
    pub ild1: u8,
    /// `mcIld` of the second channel of the pair.
    pub ild2: u8,
}

/// Parsed `DecodeMcSideBits()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McSide {
    /// `HasSilFlag`.
    pub has_sil_flag: bool,
    /// `silFlag[i]` of the coupled channels.
    pub sil_flag: Vec<bool>,
    /// The channel pairs (`pairCnt` entries).
    pub pairs: Vec<McPair>,
    /// `chBitRatios[i]` (0 for silent channels, which do not carry the element).
    pub ch_bit_ratios: Vec<u8>,
}

/// Number of bits of `channelPairIndex`: `floor(log2(n (n - 1) / 2 - 1)) + 1` (note of table 21).
pub fn pair_index_bits(couple_ch_num: u32) -> Result<u32> {
    if !(3..=MAX_COUPLE_CH).contains(&couple_ch_num) {
        return Err(Error::Malformed("multi-channel mode needs 3 to 64 coupled channels"));
    }
    let x = couple_ch_num * (couple_ch_num - 1) / 2 - 1; // >= 2
    Ok(x.ilog2() + 1)
}

/// Reads `DecodeMcSideBits()` for `couple_ch_num` coupled channels (all channels but the LFE).
pub fn parse_mc_side_bits(r: &mut BitReader<'_>, couple_ch_num: u32) -> Result<McSide> {
    let idx_bits = pair_index_bits(couple_ch_num)?;
    let n = couple_ch_num as usize;
    let has_sil_flag = r.read_bit()?;
    let mut sil_flag = vec![false; n];
    if has_sil_flag {
        for f in sil_flag.iter_mut() {
            *f = r.read_bit()?;
        }
    }
    let pair_cnt = r.read_bits(4)?;
    let mut pairs = Vec::with_capacity(pair_cnt as usize);
    for _ in 0..pair_cnt {
        let pair_index = r.read_bits(idx_bits)?;
        let ild1 = r.read_bits(5)? as u8;
        let ild2 = r.read_bits(5)? as u8;
        pairs.push(McPair { pair_index, ild1, ild2 });
    }
    let mut ch_bit_ratios = vec![0u8; n];
    for (ratio, &sil) in ch_bit_ratios.iter_mut().zip(&sil_flag) {
        if !sil {
            *ratio = r.read_bits(6)? as u8;
        }
    }
    Ok(McSide { has_sil_flag, sil_flag, pairs, ch_bit_ratios })
}

/// The channels `(ch1, ch2)` of a `channelPairIndex` (**assumed** enumeration, see the module documentation).
pub fn pair_channels(pair_index: u32, couple_ch_num: u32) -> Result<(usize, usize)> {
    let n = couple_ch_num;
    if !(2..=MAX_COUPLE_CH).contains(&n) {
        return Err(Error::Malformed("coupled channel count out of range"));
    }
    let mut idx = pair_index;
    for a in 0..n - 1 {
        let row = n - 1 - a;
        if idx < row {
            return Ok((a as usize, (a + 1 + idx) as usize));
        }
        idx -= row;
    }
    Err(Error::Malformed("channelPairIndex out of range"))
}

/// Bytes pre-allocated to the LFE channel from `cpeRate`, the bit rate of a channel pair in bit/s.
pub fn lfe_bytes(cpe_rate: u32) -> u32 {
    if cpe_rate < 64_000 {
        10
    } else if cpe_rate < 96_000 {
        15
    } else {
        20
    }
}

/// Result of [`mc_bit_allocation`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct McAllocation {
    /// `channelBytes` of the coupled channels (silent channels: 8).
    pub channel_bytes: Vec<u32>,
    /// Bytes of the LFE channel, 0 when there is none.
    pub lfe_bytes: u32,
}

/// `McBitsAllocation()` (7.6.3.2). `lfe_cpe_rate` is `Some(cpeRate)` when an LFE channel exists.
/// `max_channel_bytes` is the (unspecified) upper limit of a single channel; `None` disables step e).
pub fn mc_bit_allocation(available_bytes: u32, side: &McSide, lfe_cpe_rate: Option<u32>, max_channel_bytes: Option<u32>) -> Result<McAllocation> {
    let n = side.sil_flag.len();
    if side.ch_bit_ratios.len() != n {
        return Err(Error::Malformed("silFlag and chBitRatios differ in length"));
    }
    let lfe = lfe_cpe_rate.map_or(0, lfe_bytes);
    let silent = side.sil_flag.iter().filter(|&&s| s).count() as u32;
    let active: Vec<usize> = (0..n).filter(|&i| !side.sil_flag.get(i).copied().unwrap_or(true)).collect();
    let reserved =
        lfe.checked_add(silent * SAFE_BYTES).and_then(|v| v.checked_add(active.len() as u32 * SAFE_BYTES)).ok_or(Error::Malformed("byte count overflow"))?;
    let pool = available_bytes.checked_sub(reserved).ok_or(Error::Malformed("fewer bytes than the pre-allocations"))?;
    let mut bytes = vec![SAFE_BYTES; n];
    let ratio = |i: usize| u64::from(side.ch_bit_ratios.get(i).copied().unwrap_or(0));
    // b) formula (11)
    let mut extra = vec![0u32; n];
    for &i in &active {
        extra[i] = (u64::from(pool) * ratio(i) / (1 << 6)) as u32;
    }
    let mut left = pool - extra.iter().sum::<u32>().min(pool);
    // c) a second pass over what the integer division left
    for &i in &active {
        let add = ((u64::from(left) * ratio(i)) / (1 << 6)) as u32;
        extra[i] += add;
    }
    left = pool - extra.iter().sum::<u32>().min(pool);
    // d) the rest to the channel with the most bytes
    if left > 0 {
        let best = active.iter().copied().max_by_key(|&i| (extra[i], std::cmp::Reverse(i)));
        if let Some(i) = best {
            extra[i] += left;
        }
    }
    for (b, e) in bytes.iter_mut().zip(&extra) {
        *b += e;
    }
    // e) not specified
    if max_channel_bytes.is_some_and(|max| bytes.iter().any(|&b| b > max)) {
        return Err(Error::Unsupported("multi-channel bit allocation step e) (redistribution above the upper limit)"));
    }
    Ok(McAllocation { channel_bytes: bytes, lfe_bytes: lfe })
}

/// Upmixing of 7.6.3.3: for each pair, M/S upmixing of the two channels, then `mdctSpectrum[i] *= factor`
/// with `factor = mcIldCodebook[mcIld[i]]`. `spectra` has one MDCT spectrum per coupled channel.
pub fn mc_upmix(spectra: &mut [Vec<f32>], pairs: &[McPair]) -> Result<()> {
    let n = u32::try_from(spectra.len()).map_err(|_| Error::Malformed("too many channels"))?;
    for p in pairs {
        let (a, b) = pair_channels(p.pair_index, n)?;
        let f1 = *MC_ILD_CODEBOOK.get(usize::from(p.ild1)).ok_or(Error::Malformed("mcIld out of range"))?;
        let f2 = *MC_ILD_CODEBOOK.get(usize::from(p.ild2)).ok_or(Error::Malformed("mcIld out of range"))?;
        // a < b: split to borrow both channels
        let (lo, hi) = spectra.split_at_mut(b);
        let (x, y) = (lo.get_mut(a).ok_or(Error::Malformed("channel index"))?, hi.first_mut().ok_or(Error::Malformed("channel index"))?);
        ms_upmix(x, y)?;
        x.iter_mut().for_each(|v| *v *= f1);
        y.iter_mut().for_each(|v| *v *= f2);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_bitstream::BitWriter;

    #[test]
    fn pair_index_width_and_mapping() {
        // 3 channels: 3 pairs, x = 2 -> 2 bits; 6 channels (5.1 without LFE = 5): x = 9 -> 4 bits
        assert_eq!(pair_index_bits(3).expect("bits"), 2);
        assert_eq!(pair_index_bits(5).expect("bits"), 4);
        assert_eq!(pair_index_bits(6).expect("bits"), 4);
        assert!(pair_index_bits(2).is_err() && pair_index_bits(65).is_err());
        let all: Vec<_> = (0..10).map(|i| pair_channels(i, 5).expect("pair")).collect();
        assert_eq!(all[0], (0, 1));
        assert_eq!(all[3], (0, 4));
        assert_eq!(all[4], (1, 2));
        assert_eq!(all[9], (3, 4));
        assert!(pair_channels(10, 5).is_err());
    }

    #[test]
    fn side_bits_round_trip() {
        let mut w = BitWriter::new();
        w.write_bits(1, 1); // HasSilFlag
        for s in [0, 1, 0] {
            w.write_bits(s, 1);
        }
        w.write_bits(1, 4); // pairCnt
        w.write_bits(2, 2); // channelPairIndex (3 channels: 2 bits)
        w.write_bits(6, 5);
        w.write_bits(7, 5);
        w.write_bits(40, 6);
        w.write_bits(24, 6);
        let v = w.finish();
        let s = parse_mc_side_bits(&mut BitReader::new(&v), 3).expect("side");
        assert!(s.has_sil_flag);
        assert_eq!(s.sil_flag, vec![false, true, false]);
        assert_eq!(s.pairs, vec![McPair { pair_index: 2, ild1: 6, ild2: 7 }]);
        assert_eq!(s.ch_bit_ratios, vec![40, 0, 24]);
        assert!(parse_mc_side_bits(&mut BitReader::new(&v[..2]), 3).is_err());
    }

    #[test]
    fn allocation_conserves_the_available_bytes() {
        let side = McSide { has_sil_flag: true, sil_flag: vec![false, true, false, false], pairs: vec![], ch_bit_ratios: vec![32, 0, 20, 12] };
        let a = mc_bit_allocation(1000, &side, Some(70_000), None).expect("alloc");
        assert_eq!(a.lfe_bytes, 15);
        assert_eq!(a.channel_bytes[1], 8);
        assert_eq!(a.channel_bytes.iter().sum::<u32>() + a.lfe_bytes, 1000);
        assert!(a.channel_bytes[0] > a.channel_bytes[2] && a.channel_bytes[2] > a.channel_bytes[3]);
        // ratios that do not sum to 64 still allocate every byte
        let odd = McSide { ch_bit_ratios: vec![1, 0, 1, 1], ..side.clone() };
        let b = mc_bit_allocation(777, &odd, None, None).expect("alloc");
        assert_eq!(b.channel_bytes.iter().sum::<u32>(), 777);
        assert!(mc_bit_allocation(20, &side, Some(1), None).is_err());
        assert!(matches!(mc_bit_allocation(1000, &side, None, Some(100)), Err(Error::Unsupported(_))));
        assert!(mc_bit_allocation(1000, &McSide { ch_bit_ratios: vec![1], ..side }, None, None).is_err());
    }

    #[test]
    fn upmix_applies_ms_then_ild() {
        let mut ch = vec![vec![1.0f32, 2.0], vec![0.0; 2], vec![1.0, 0.0], vec![5.0; 2]];
        // pair (0, 2) is index 1 of 4 channels; ild index 15 = 0.5, 17 = 2.0
        mc_upmix(&mut ch, &[McPair { pair_index: 1, ild1: 15, ild2: 17 }]).expect("upmix");
        let k = std::f32::consts::FRAC_1_SQRT_2;
        assert!((ch[0][0] - 0.5 * k * 2.0).abs() < 1e-6 && (ch[2][0] - 2.0 * k * 0.0).abs() < 1e-6);
        assert!((ch[0][1] - 0.5 * k * 2.0).abs() < 1e-6 && (ch[2][1] - 2.0 * k * 2.0).abs() < 1e-6);
        assert_eq!(ch[3], vec![5.0, 5.0]);
        assert!(mc_upmix(&mut ch, &[McPair { pair_index: 1, ild1: 30, ild2: 0 }]).is_err());
        assert!(mc_upmix(&mut ch, &[McPair { pair_index: 9, ild1: 0, ild2: 0 }]).is_err());
    }
}
