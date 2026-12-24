// SPDX-License-Identifier: GPL-3.0-or-later
//! Bandwidth extension decoding (7.9): `DecodeBweSideBits()` (table 27), the configuration tables 28 to 43, spectrum
//! preparation (replication of source tiles), whitening and envelope adjustment (formulas (18) to (23)).
//!
//! Gaps and assumptions (all marked in the code):
//! - Formula (23) is read as `targetEner = 2^(sfbEnvQIdx / 4.24966 - 4.0)` (the text layer of T/UWA 009.1 prints the
//!   `-4.0` on the exponent line after the fraction; GY/T 363 prints the formula as an image).
//! - Formula (18) (medium whitening) is applied literally: `whitened[i] = sqrt(mean of bwe[j]^2, j in
//!   [i - AvgSize, i + AvgSize])`. `AvgSize` is not given and is a caller parameter; the window is clipped at
//!   the ends of the replicated band (assumed). High whitening needs noise "of a certain amplitude" (neither
//!   amplitude nor generator is given): it is `Unsupported`.
//! - The tables with a bit rate column are indexed by the bit rate in bit/s: the row bounds are `(lo, hi]` in
//!   kbit/s as printed; the mono rows "44, 56", "64, 72", "80, 96" are read as the ranges `(32, 56]`, `(56, 72]`,
//!   `(72, 96]` matching tables 28 to 31. The multi-channel tables take the bit rate converted to channel pairs.
//! - The HOA tables (31, 35, 39, 43) list order and rate pairs in merged cells; they are read as four groups
//!   (see [`hoa_config`]); rates that are not listed are `Unsupported`.
use crate::error::{Error, Result};
use cfa4_bitstream::BitReader;

/// Length of the MDCT spectrum.
const FRAME_LEN: usize = 1024;

/// Whitening level of a frequency area.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Whitening {
    /// `BWE_WHITENING_OFF`.
    Off,
    /// `BWE_WHITENING_MID`.
    Mid,
    /// `BWE_WHITENING_HIGH`.
    High,
}

/// Parsed `DecodeBweSideBits()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BweSide {
    /// `sfbEnvQIdx[numSfb]` (7 bits each).
    pub env_q_idx: Vec<u8>,
    /// `whiteningLevel[numTiles]`.
    pub whitening: Vec<Whitening>,
}

/// Reads `DecodeBweSideBits()`.
pub fn parse_bwe_side_bits(r: &mut BitReader<'_>, num_sfb: usize, num_tiles: usize) -> Result<BweSide> {
    if num_sfb > 16 || num_tiles > 8 {
        return Err(Error::Malformed("implausible BWE configuration"));
    }
    let mut env_q_idx = Vec::with_capacity(num_sfb);
    for _ in 0..num_sfb {
        env_q_idx.push(r.read_bits(7)? as u8);
    }
    let mut whitening = Vec::with_capacity(num_tiles);
    for _ in 0..num_tiles {
        let level = if !r.read_bit()? {
            Whitening::Off
        } else if !r.read_bit()? {
            Whitening::Mid
        } else {
            Whitening::High
        };
        whitening.push(level);
    }
    Ok(BweSide { env_q_idx, whitening })
}

/// One row of tables 28 to 43: the SFB edges (`sfbStart 1..`), the target tile edges, the source tile starts and
/// the SFB index at which each target tile starts (`tT_SFB`, with the end).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BweConfig {
    /// SFB boundaries: `numSfb + 1` values.
    pub sfb: &'static [u16],
    /// Target tile boundaries: `numTiles + 1` values.
    pub target: &'static [u16],
    /// Source tile starts: `numTiles` values.
    pub src: &'static [u16],
    /// `tT_SFB`: the SFB index of each target tile start, then the SFB count.
    pub tt_sfb: &'static [u8],
}

impl BweConfig {
    /// `numSfb`.
    pub fn num_sfb(&self) -> usize {
        self.sfb.len() - 1
    }
    /// `numTiles`.
    pub fn num_tiles(&self) -> usize {
        self.target.len() - 1
    }
}

const fn cfg(sfb: &'static [u16], target: &'static [u16], src: &'static [u16], tt_sfb: &'static [u8]) -> BweConfig {
    BweConfig { sfb, target, src, tt_sfb }
}

const MONO: [(u32, BweConfig); 4] = [
    (32, cfg(&[352, 416, 480, 544, 608, 672, 768], &[352, 480, 608, 768], &[64, 96, 144], &[0, 2, 4, 6])),
    (56, cfg(&[448, 496, 544, 608, 672, 736, 832], &[448, 544, 672, 832], &[96, 144, 192], &[0, 2, 4, 6])),
    (72, cfg(&[544, 608, 672, 736, 832], &[544, 672, 832], &[144, 192], &[0, 2, 4])),
    (96, cfg(&[672, 736, 832], &[672, 832], &[192], &[0, 2])),
];
const STEREO: [(u32, BweConfig); 4] = [
    (48, cfg(&[352, 416, 480, 544, 608, 672, 768], &[352, 480, 608, 768], &[64, 96, 144], &[0, 2, 4, 6])),
    (64, cfg(&[352, 416, 480, 544, 608, 672, 768], &[352, 480, 608, 768], &[64, 96, 144], &[0, 2, 4, 6])),
    (96, cfg(&[544, 608, 672, 736, 832], &[544, 672, 832], &[144, 192], &[0, 2, 4])),
    (128, cfg(&[672, 736, 832], &[672, 832], &[192], &[0, 2])),
];
const MULTI: [(u32, BweConfig); 4] = [
    (56, cfg(&[352, 400, 448, 512, 576, 672, 768], &[352, 448, 576, 768], &[64, 96, 144], &[0, 2, 4, 6])),
    (75, cfg(&[400, 448, 512, 576, 672, 768], &[400, 512, 672, 768], &[64, 96, 144], &[0, 2, 4, 5])),
    (108, cfg(&[544, 608, 672, 736, 832], &[544, 672, 832], &[144, 192], &[0, 2, 4])),
    (128, cfg(&[672, 736, 832], &[672, 832], &[192], &[0, 2])),
];
const HOA_A: BweConfig = cfg(&[352, 416, 480, 544, 736], &[352, 480, 736], &[64, 96], &[0, 2, 4]);
const HOA_B: BweConfig = cfg(&[384, 448, 512, 576, 672, 736, 832], &[384, 512, 672, 832], &[96, 144, 192], &[0, 2, 4, 6]);
const HOA_C: BweConfig = cfg(&[544, 608, 672, 736, 832], &[544, 672, 832], &[144, 192], &[0, 2, 4]);
const HOA_D: BweConfig = cfg(&[672, 736, 832], &[672, 832], &[192], &[0, 2]);

fn by_rate(table: &[(u32, BweConfig)], bit_rate: u32) -> Result<BweConfig> {
    table
        .iter()
        .find(|(hi_kbps, _)| bit_rate <= hi_kbps.saturating_mul(1000))
        .map(|&(_, c)| c)
        .ok_or(Error::Unsupported("bandwidth extension is not used at this bit rate (7.9.3.5)"))
}

/// Mono configuration (tables 28, 32, 36, 40), `bit_rate` in bit/s, at most 96 kbit/s.
pub fn mono_config(bit_rate: u32) -> Result<BweConfig> {
    by_rate(&MONO, bit_rate)
}

/// Dual-channel stereo configuration (tables 29, 33, 37, 41), at most 128 kbit/s.
pub fn stereo_config(bit_rate: u32) -> Result<BweConfig> {
    by_rate(&STEREO, bit_rate)
}

/// Multi-channel configuration (tables 30, 34, 38, 42); `pair_bit_rate` is the rate converted to channel pairs
/// (at most 128 kbit/s).
pub fn multi_config(pair_bit_rate: u32) -> Result<BweConfig> {
    by_rate(&MULTI, pair_bit_rate)
}

/// HOA configuration (tables 31, 35, 39, 43) for the ambisonics order (1 = FOA, 2, 3) and the bit rate in kbit/s.
/// The merged cells are read as: group A `192 (HOA2)`; group B `<= 128 (FOA)`, `256 (HOA2)`, `[256, 384] (HOA3)`;
/// group C `192 (FOA)`, `320 (HOA2)`, `512 (HOA3)`; group D `256 (FOA)`, `[384, 480] (HOA2)`, `[640, 896] (HOA3)`.
pub fn hoa_config(order: u8, kbps: u32) -> Result<BweConfig> {
    let c = match (order, kbps) {
        (1, 0..=128) => HOA_B,
        (1, 192) => HOA_C,
        (1, 256) => HOA_D,
        (2, 192) => HOA_A,
        (2, 256) => HOA_B,
        (2, 320) => HOA_C,
        (2, 384..=480) => HOA_D,
        (3, 256..=384) => HOA_B,
        (3, 512) => HOA_C,
        (3, 640..=896) => HOA_D,
        _ => return Err(Error::Unsupported("HOA bandwidth extension configuration not listed in tables 31 to 43")),
    };
    Ok(c)
}

/// Whether bandwidth extension is enabled (7.9.3.5), mono and stereo. Rates in bit/s.
pub fn bwe_enabled_mono(bit_rate: u32) -> bool {
    bit_rate <= 96_000
}

/// Dual-channel stereo: at most 128 kbit/s.
pub fn bwe_enabled_stereo(bit_rate: u32) -> bool {
    bit_rate <= 128_000
}

/// Multi-channel: the average rate per channel (LFE excluded) times 2 is at most 128 kbit/s.
pub fn bwe_enabled_multi(bit_rate: u32, coupled_channels: u32) -> bool {
    coupled_channels > 0 && u64::from(bit_rate) * 2 / u64::from(coupled_channels) <= 128_000
}

/// `targetEner` of formula (23), read as `2^(sfbEnvQIdx / 4.24966 - 4.0)` (assumed layout).
pub fn target_energy(env_q_idx: u8) -> f32 {
    (f64::from(env_q_idx) / 4.24966 - 4.0).exp2() as f32
}

/// Decodes the extension band of `spectrum` (1024 coefficients; the core band below `cfg.target[0]` is the
/// source). `avg_size` is the neighbourhood of formula (18) for medium whitening (not given by the standard).
pub fn bwe_decode(spectrum: &mut [f32], cfg: &BweConfig, side: &BweSide, avg_size: usize) -> Result<()> {
    if spectrum.len() != FRAME_LEN {
        return Err(Error::Malformed("spectrum is not 1024 coefficients"));
    }
    if side.env_q_idx.len() != cfg.num_sfb() || side.whitening.len() != cfg.num_tiles() {
        return Err(Error::Malformed("BWE side information does not match the configuration"));
    }
    let core = spectrum.to_vec();
    // 7.9.3.2 spectrum preparation, then 7.9.3.3 whitening per tile
    for t in 0..cfg.num_tiles() {
        let (lo, hi) = (usize::from(cfg.target[t]), usize::from(cfg.target[t + 1]));
        let src = usize::from(*cfg.src.get(t).ok_or(Error::Malformed("source tile missing"))?);
        if hi > FRAME_LEN || lo >= hi || src + (hi - lo) > lo {
            return Err(Error::Malformed("BWE tile outside the spectrum"));
        }
        let bwe: Vec<f32> = core[src..src + (hi - lo)].to_vec();
        let out = &mut spectrum[lo..hi];
        match side.whitening[t] {
            Whitening::Off => out.copy_from_slice(&bwe),
            Whitening::Mid => {
                for (i, o) in out.iter_mut().enumerate() {
                    let a = i.saturating_sub(avg_size);
                    let b = (i + avg_size + 1).min(bwe.len());
                    let sum: f32 = bwe[a..b].iter().map(|v| v * v).sum();
                    *o = (sum / (2 * avg_size + 1) as f32).sqrt();
                }
            }
            Whitening::High => return Err(Error::Unsupported("BWE_WHITENING_HIGH (noise amplitude and generator not given)")),
        }
    }
    // 7.9.3.4 envelope adjustment
    for (s, &q) in side.env_q_idx.iter().enumerate() {
        let (a, b) = (usize::from(cfg.sfb[s]), usize::from(cfg.sfb[s + 1]));
        let band = spectrum.get_mut(a..b).ok_or(Error::Malformed("SFB outside the spectrum"))?;
        let width = (b - a) as f32;
        let curr = band.iter().map(|v| v * v).sum::<f32>() / width;
        let gain = if curr != 0.0 { (target_energy(q) / curr).sqrt() } else { 1.0 };
        band.iter_mut().for_each(|v| *v *= gain);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_bitstream::BitWriter;

    fn all_configs() -> Vec<BweConfig> {
        let mut v: Vec<BweConfig> = MONO.iter().chain(&STEREO).chain(&MULTI).map(|&(_, c)| c).collect();
        v.extend([HOA_A, HOA_B, HOA_C, HOA_D]);
        v
    }

    #[test]
    fn the_tables_are_self_consistent() {
        for c in all_configs() {
            assert_eq!(c.tt_sfb.len(), c.num_tiles() + 1);
            assert_eq!(usize::from(*c.tt_sfb.last().unwrap_or(&0)), c.num_sfb());
            assert_eq!(c.src.len(), c.num_tiles());
            for t in 0..c.num_tiles() {
                assert_eq!(c.target[t], c.sfb[usize::from(c.tt_sfb[t])]);
                let width = c.target[t + 1] - c.target[t];
                assert!(c.src[t] + width <= c.target[0], "{c:?}");
            }
            assert_eq!(c.target[c.num_tiles()], c.sfb[c.num_sfb()]);
        }
    }

    #[test]
    fn selection_by_rate() {
        assert_eq!(mono_config(24_000).expect("c").sfb[0], 352);
        assert_eq!(mono_config(48_000).expect("c").sfb[0], 448);
        assert_eq!(mono_config(96_000).expect("c").sfb[0], 672);
        assert!(mono_config(97_000).is_err());
        assert_eq!(stereo_config(128_000).expect("c").num_sfb(), 2);
        assert_eq!(multi_config(70_000).expect("c").num_sfb(), 5);
        assert_eq!(hoa_config(3, 512).expect("c"), HOA_C);
        assert!(hoa_config(3, 100).is_err());
        assert!(bwe_enabled_mono(96_000) && !bwe_enabled_mono(96_001));
        assert!(bwe_enabled_multi(320_000, 5) && !bwe_enabled_multi(400_000, 5) && !bwe_enabled_multi(1, 0));
    }

    #[test]
    fn side_bits() {
        let mut w = BitWriter::new();
        for q in [1u32, 2, 127] {
            w.write_bits(q, 7);
        }
        for (a, b) in [(0u32, 0u32), (1, 0), (1, 1)] {
            w.write_bits(a, 1);
            if a == 1 {
                w.write_bits(b, 1);
            }
        }
        let v = w.finish();
        let s = parse_bwe_side_bits(&mut BitReader::new(&v), 3, 3).expect("side");
        assert_eq!(s.env_q_idx, vec![1, 2, 127]);
        assert_eq!(s.whitening, vec![Whitening::Off, Whitening::Mid, Whitening::High]);
        assert!(parse_bwe_side_bits(&mut BitReader::new(&v[..2]), 3, 3).is_err());
        assert!(parse_bwe_side_bits(&mut BitReader::new(&v), 99, 3).is_err());
    }

    #[test]
    fn replication_and_envelope() {
        let cfg = mono_config(96_000).expect("c"); // SFB 672..736, 736..832; one tile 672..832 from 192
        let mut spec = vec![0f32; 1024];
        for (i, v) in spec.iter_mut().enumerate().take(672) {
            *v = (i % 7) as f32 - 3.0;
        }
        let side = BweSide { env_q_idx: vec![40, 40], whitening: vec![Whitening::Off] };
        let core = spec.clone();
        bwe_decode(&mut spec, &cfg, &side, 2).expect("bwe");
        assert_eq!(&spec[..672], &core[..672]);
        // every SFB's mean energy equals targetEner
        for (a, b) in [(672usize, 736usize), (736, 832)] {
            let e = spec[a..b].iter().map(|v| v * v).sum::<f32>() / (b - a) as f32;
            assert!((e / target_energy(40) - 1.0).abs() < 1e-3, "{e}");
        }
        // the shape inside an SFB is the replicated one
        let r = spec[674] / spec[673];
        assert!((r - core[194] / core[193]).abs() < 1e-4);
        // an empty band keeps gain 1
        let mut zero = vec![0f32; 1024];
        bwe_decode(&mut zero, &cfg, &side, 2).expect("bwe");
        assert!(zero.iter().all(|&v| v == 0.0));
        // medium whitening gives a non-negative smoothed envelope
        let mid = BweSide { env_q_idx: vec![40, 40], whitening: vec![Whitening::Mid] };
        let mut s2 = core.clone();
        bwe_decode(&mut s2, &cfg, &mid, 2).expect("bwe");
        assert!(s2[672..832].iter().all(|v| *v >= 0.0 && v.is_finite()));
        // high whitening and mismatches
        let high = BweSide { env_q_idx: vec![0, 0], whitening: vec![Whitening::High] };
        assert!(matches!(bwe_decode(&mut core.clone(), &cfg, &high, 2), Err(Error::Unsupported(_))));
        assert!(bwe_decode(&mut core.clone(), &cfg, &BweSide { env_q_idx: vec![0], whitening: vec![Whitening::Off] }, 2).is_err());
        assert!(bwe_decode(&mut [0.0; 8], &cfg, &side, 2).is_err());
    }
}
