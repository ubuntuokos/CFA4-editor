// SPDX-License-Identifier: GPL-3.0-or-later
//! HOA side information, bit allocation and upmixing (7.7) and the parts of HOA spatial decoding (7.13) the text
//! specifies completely.
//!
//! Implemented from the text: `DecodeHoaSideBits()` (table 22) for the group layouts of tables 23 to 25,
//! `HoaSplitBytesGroup()` (formulas (12), (13), integer division, the remainder is reported, not distributed:
//! the text gives no rule), `Avs3HoaInverseDMX()` for full-band M/S (`chIdx` is the row-major index into the
//! strictly upper triangle, formulas (14) and (15); formulas (16) and (17) are the M/S upmix of 7.5) followed by
//! the inverse ILD (table B.24), the real spherical harmonics of table 47 and the synthesis of formula (32).
//!
//! Not implemented (`Unsupported`):
//! - Sub-band M/S downmixing with a mixed `sfbMask` (`dmxMode == 1`): the 22 sub-band edges of
//!   `N_SFB_HOA_LBR` are not given. An all-ones mask is the full-band case and is accepted.
//! - The virtual speaker positions: table B.48 lists two indices per `basisIdx`, but the text names them
//!   (horizontal angle, pitch angle) while table 47 uses `theta` as the angle of `cos(theta)` (the polar angle)
//!   and `phi` as the azimuth, and the indices in B.48 (second value 768 to 128 on a 1024-point circle) read as
//!   an elevation; the mapping cannot be settled from the text, so `basisIdx` is not turned into coefficients.
//!   The caller supplies the coefficient matrix `A` (see [`hoa_coefficients`] for the table 47 expressions).
//! - Assumed: the inverse ILD of the group is applied to every channel of the group (`groupILD` has one entry
//!   per channel), the order of the HOA coefficient rows is the order of table 47 (`m = 0, 1, 2, 3`, within an
//!   order `n = 0, +1, -1, +2, -2, ...`), and the residual signal has one channel per coefficient.
use crate::error::{Error, Result};
use crate::multichannel::{MC_ILD_CODEBOOK, pair_channels, pair_index_bits};
use crate::stereo::ms_upmix;
use cfa4_bitstream::BitReader;

/// `N_SFB_HOA_LBR`.
pub const N_SFB_HOA_LBR: usize = 22;

/// Channel groups of tables 23 to 25 for the ambisonics order (1 = FOA, 2, 3) and the bit rate in kbit/s:
/// the `groupChans` of each of the `nTotalChanGroups` groups.
pub fn hoa_group_chans(order: u8, kbps: u32) -> Result<&'static [u8]> {
    Ok(match (order, kbps) {
        (1, 96 | 128 | 192 | 256) => &[4],
        (2, 192 | 256 | 320 | 384 | 480 | 512 | 640) => &[9],
        (3, 256) => &[2, 6],
        (3, 320) => &[2, 7],
        (3, 384) => &[2, 9],
        (3, 512) => &[2, 10],
        (3, 640) => &[2, 12],
        (3, 896) => &[16],
        _ => return Err(Error::Unsupported("HOA order and bit rate are not in tables 23 to 25")),
    })
}

/// One downmixed channel pair of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoaPair {
    /// `chIdx`.
    pub ch_idx: u32,
    /// `dmxMode`: false = full-band M/S, true = sub-band M/S.
    pub sub_band: bool,
    /// `sfbMask` (21 flags) when `sub_band`.
    pub sfb_mask: Vec<bool>,
}

/// One transport channel group of `DecodeHoaSideBits()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoaGroup {
    /// The channel pairs (`pairIdx` entries).
    pub pairs: Vec<HoaPair>,
    /// `groupILD[i]` (empty when `pairIdx == 0`).
    pub group_ild: Vec<u8>,
    /// `groupBitsRatio`.
    pub group_bits_ratio: u8,
    /// `bitsRatio[i]`.
    pub bits_ratio: Vec<u8>,
}

/// Parsed `DecodeHoaSideBits()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoaSide {
    /// `sceneType`.
    pub scene_type: u8,
    /// `spatialAnalysis`.
    pub spatial_analysis: bool,
    /// `basisIdx[numVL]`.
    pub basis_idx: Vec<u16>,
    /// The groups.
    pub groups: Vec<HoaGroup>,
}

/// Reads `DecodeHoaSideBits()` for the groups of `group_chans` (see [`hoa_group_chans`]).
pub fn parse_hoa_side_bits(r: &mut BitReader<'_>, group_chans: &[u8]) -> Result<HoaSide> {
    let scene_type = r.read_bits(4)? as u8;
    let spatial_analysis = r.read_bit()?;
    let mut basis_idx = Vec::new();
    if spatial_analysis {
        let num_vl = r.read_bits(4)?;
        for _ in 0..num_vl {
            basis_idx.push(r.read_bits(12)? as u16);
        }
    }
    let mut groups = Vec::with_capacity(group_chans.len());
    for &chans in group_chans {
        let n = u32::from(chans);
        let pair_idx = r.read_bits(4)?;
        let mut pairs = Vec::new();
        let mut group_ild = Vec::new();
        if pair_idx > 0 {
            // the note's bit count is undefined below 3 channels (log of 0)
            let bits = pair_index_bits(n).map_err(|_| Error::Unsupported("chIdx width for a group of fewer than 3 channels"))?;
            if pair_idx > n * (n - 1) / 2 {
                return Err(Error::Malformed("pairIdx exceeds the number of channel pairs"));
            }
            for _ in 0..pair_idx {
                let ch_idx = r.read_bits(bits)?;
                let sub_band = r.read_bit()?;
                let mut sfb_mask = Vec::new();
                if sub_band {
                    for _ in 0..N_SFB_HOA_LBR - 1 {
                        sfb_mask.push(r.read_bit()?);
                    }
                }
                pairs.push(HoaPair { ch_idx, sub_band, sfb_mask });
            }
            for _ in 0..chans {
                group_ild.push(r.read_bits(5)? as u8);
            }
        }
        let group_bits_ratio = r.read_bits(4)? as u8;
        let mut bits_ratio = Vec::with_capacity(usize::from(chans));
        for _ in 0..chans {
            bits_ratio.push(r.read_bits(4)? as u8);
        }
        groups.push(HoaGroup { pairs, group_ild, group_bits_ratio, bits_ratio });
    }
    Ok(HoaSide { scene_type, spatial_analysis, basis_idx, groups })
}

/// Result of [`hoa_split_bytes`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HoaAllocation {
    /// `groupBytes[groupIdx]`.
    pub group_bytes: Vec<u32>,
    /// `bytesChannels[groupIdx][i]`.
    pub channel_bytes: Vec<Vec<u32>>,
    /// Bytes left by the integer divisions (the text gives no rule for them).
    pub unallocated: u32,
}

/// `HoaSplitBytesGroup()`, formulas (12) and (13), on `available` (the text mixes "bits" and "bytes": the unit of
/// the caller is kept).
pub fn hoa_split_bytes(available: u32, side: &HoaSide) -> Result<HoaAllocation> {
    let total: u64 = side.groups.iter().map(|g| u64::from(g.group_bits_ratio)).sum();
    if total == 0 {
        return Err(Error::Malformed("all groupBitsRatio are zero"));
    }
    let mut group_bytes = Vec::new();
    let mut channel_bytes = Vec::new();
    let mut used = 0u64;
    for g in &side.groups {
        let gb = u64::from(available) * u64::from(g.group_bits_ratio) / total;
        let sum: u64 = g.bits_ratio.iter().map(|&r| u64::from(r)).sum();
        if sum == 0 {
            return Err(Error::Malformed("all bitsRatio of a group are zero"));
        }
        let ch: Vec<u32> = g.bits_ratio.iter().map(|&r| (gb * u64::from(r) / sum) as u32).collect();
        used += ch.iter().map(|&c| u64::from(c)).sum::<u64>();
        group_bytes.push(gb as u32);
        channel_bytes.push(ch);
    }
    Ok(HoaAllocation { group_bytes, channel_bytes, unallocated: u32::try_from(u64::from(available).saturating_sub(used)).unwrap_or(0) })
}

/// `Avs3HoaInverseDMX()` for one group: full-band M/S upmix of each pair, then the inverse ILD of every channel.
/// `spectra` has one MDCT spectrum per channel of the group.
pub fn hoa_inverse_dmx(spectra: &mut [Vec<f32>], group: &HoaGroup) -> Result<()> {
    let n = u32::try_from(spectra.len()).map_err(|_| Error::Malformed("too many channels"))?;
    for p in &group.pairs {
        if p.sub_band && !p.sfb_mask.iter().all(|&m| m) {
            return Err(Error::Unsupported("sub-band M/S downmixing of HOA channels (sub-band edges not given)"));
        }
        let (a, b) = pair_channels(p.ch_idx, n)?;
        let (lo, hi) = spectra.split_at_mut(b);
        let x = lo.get_mut(a).ok_or(Error::Malformed("channel index"))?;
        let y = hi.first_mut().ok_or(Error::Malformed("channel index"))?;
        ms_upmix(x, y)?;
    }
    if !group.group_ild.is_empty() {
        if group.group_ild.len() != spectra.len() {
            return Err(Error::Malformed("groupILD count differs from the channel count"));
        }
        for (s, &i) in spectra.iter_mut().zip(&group.group_ild) {
            let f = *MC_ILD_CODEBOOK.get(usize::from(i)).ok_or(Error::Malformed("groupILD out of range"))?;
            s.iter_mut().for_each(|v| *v *= f);
        }
    }
    Ok(())
}

/// The real spherical harmonics of table 47 up to `order` (1 to 3) for the polar angle `theta` and the azimuth
/// `phi` in radians, in the order of the table (`(0,0)`, `(1,0), (1,+1), (1,-1)`, `(2,0), (2,+1), ...`).
pub fn hoa_coefficients(order: u8, theta: f64, phi: f64) -> Result<Vec<f32>> {
    if order > 3 {
        return Err(Error::Unsupported("HOA order above 3"));
    }
    use std::f64::consts::PI;
    let (c, s) = (theta.cos(), theta.sin());
    let mut v = vec![0.5 / PI.sqrt()];
    if order >= 1 {
        let k = 0.5 * (3.0 / PI).sqrt();
        v.extend([k * c, k * s * phi.cos(), k * s * phi.sin()]);
    }
    if order >= 2 {
        let k = 0.25 * (5.0 / PI).sqrt() * (3.0 * c * c - 1.0);
        let k1 = 0.5 * (15.0 / PI).sqrt() * s * c;
        let k2 = 0.25 * (15.0 / PI).sqrt() * s * s;
        v.extend([k, k1 * phi.cos(), k1 * phi.sin(), k2 * (2.0 * phi).cos(), k2 * (2.0 * phi).sin()]);
    }
    if order >= 3 {
        let k0 = 0.25 * (7.0 / PI).sqrt() * (5.0 * c * c * c - 3.0 * c);
        let k1 = 0.25 * (21.0 / (2.0 * PI)).sqrt() * (5.0 * c * c - 1.0) * s;
        let k2 = 0.25 * (105.0 / PI).sqrt() * c * s * s;
        let k3 = 0.25 * (35.0 / (2.0 * PI)).sqrt() * s * s * s;
        v.extend([k0, k1 * phi.cos(), k1 * phi.sin(), k2 * (2.0 * phi).cos(), k2 * (2.0 * phi).sin(), k3 * (3.0 * phi).cos(), k3 * (3.0 * phi).sin()]);
    }
    Ok(v.into_iter().map(|x| x as f32).collect())
}

/// `HoaCoreDec()` synthesis, formula (32): `recovery = A w`, then the residual signal is added. `a` is the
/// `M x C` coefficient matrix (rows of `C` values), `w` the `C` virtual speaker signals, `residual` the `M`
/// residual signals; all signals have the same length.
pub fn hoa_synthesize(a: &[Vec<f32>], w: &[Vec<f32>], residual: &[Vec<f32>]) -> Result<Vec<Vec<f32>>> {
    let len = w.first().map_or(0, Vec::len);
    if w.iter().any(|s| s.len() != len) || residual.len() != a.len() || residual.iter().any(|s| s.len() != len) {
        return Err(Error::Malformed("HOA synthesis inputs differ in shape"));
    }
    if a.iter().any(|row| row.len() != w.len()) {
        return Err(Error::Malformed("coefficient matrix does not match the virtual speaker count"));
    }
    Ok(a.iter()
        .zip(residual)
        .map(|(row, res)| {
            let mut out = res.clone();
            for (coef, sig) in row.iter().zip(w) {
                out.iter_mut().zip(sig).for_each(|(o, x)| *o += coef * x);
            }
            out
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_bitstream::BitWriter;

    #[test]
    fn group_tables() {
        assert_eq!(hoa_group_chans(3, 512).expect("g"), &[2, 10]);
        assert_eq!(hoa_group_chans(1, 96).expect("g"), &[4]);
        assert!(hoa_group_chans(2, 100).is_err() && hoa_group_chans(4, 256).is_err());
    }

    #[test]
    fn side_bits_and_allocation() {
        let mut w = BitWriter::new();
        w.write_bits(5, 4); // sceneType
        w.write_bits(1, 1); // spatialAnalysis
        w.write_bits(2, 4); // numVL
        w.write_bits(100, 12);
        w.write_bits(4000, 12);
        // group 0: two channels, no pairs
        w.write_bits(0, 4);
        w.write_bits(8, 4); // groupBitsRatio
        w.write_bits(3, 4);
        w.write_bits(1, 4);
        // group 1: six channels, one pair (chIdx 4 bits: 6*5/2-1=14 -> 4), full band, ILDs
        w.write_bits(1, 4);
        w.write_bits(7, 4);
        w.write_bits(0, 1);
        for i in 0..6 {
            w.write_bits(15 + i, 5);
        }
        w.write_bits(8, 4);
        for _ in 0..6 {
            w.write_bits(2, 4);
        }
        let v = w.finish();
        let s = parse_hoa_side_bits(&mut BitReader::new(&v), &[2, 6]).expect("side");
        assert_eq!((s.scene_type, s.spatial_analysis), (5, true));
        assert_eq!(s.basis_idx, vec![100, 4000]);
        assert_eq!(s.groups[1].pairs, vec![HoaPair { ch_idx: 7, sub_band: false, sfb_mask: vec![] }]);
        assert_eq!(s.groups[1].group_ild, vec![15, 16, 17, 18, 19, 20]);
        let a = hoa_split_bytes(1000, &s).expect("alloc");
        assert_eq!(a.group_bytes, vec![500, 500]);
        assert_eq!(a.channel_bytes[0], vec![375, 125]);
        assert_eq!(a.channel_bytes[1], vec![83; 6]);
        assert_eq!(a.unallocated, 2);
        assert!(parse_hoa_side_bits(&mut BitReader::new(&v[..4]), &[2, 6]).is_err());
        let zero = HoaSide { groups: vec![HoaGroup { group_bits_ratio: 0, ..s.groups[0].clone() }], ..s.clone() };
        assert!(hoa_split_bytes(10, &zero).is_err());
    }

    #[test]
    fn inverse_dmx() {
        let group = HoaGroup {
            pairs: vec![HoaPair { ch_idx: 0, sub_band: false, sfb_mask: vec![] }],
            group_ild: vec![15, 17, 15, 15],
            group_bits_ratio: 1,
            bits_ratio: vec![1; 4],
        };
        let mut ch = vec![vec![2.0f32], vec![0.0], vec![1.0], vec![1.0]];
        hoa_inverse_dmx(&mut ch, &group).expect("dmx");
        let k = std::f32::consts::FRAC_1_SQRT_2;
        assert!((ch[0][0] - 0.5 * 2.0 * k).abs() < 1e-6 && (ch[1][0] - 2.0 * 2.0 * k).abs() < 1e-6);
        assert_eq!((ch[2][0], ch[3][0]), (0.5, 0.5));
        let masked = HoaGroup { pairs: vec![HoaPair { ch_idx: 0, sub_band: true, sfb_mask: vec![true, false] }], ..group.clone() };
        assert!(matches!(hoa_inverse_dmx(&mut ch, &masked), Err(Error::Unsupported(_))));
        let all = HoaGroup { pairs: vec![HoaPair { ch_idx: 5, sub_band: true, sfb_mask: vec![true; 21] }], ..group.clone() };
        hoa_inverse_dmx(&mut ch, &all).expect("an all-ones mask is the full-band case"); // 4 channels: pairs 0..=5
        let bad = HoaGroup { pairs: vec![HoaPair { ch_idx: 6, sub_band: false, sfb_mask: vec![] }], ..group };
        assert!(hoa_inverse_dmx(&mut ch, &bad).is_err());
    }

    #[test]
    fn spherical_harmonics_are_orthonormal() {
        // numerical integration over the sphere of Y_i Y_j = delta_ij (table 47 is the N3D basis)
        let (nt, np) = (180usize, 360usize);
        let mut gram = vec![vec![0f64; 16]; 16];
        for it in 0..nt {
            let theta = (it as f64 + 0.5) * std::f64::consts::PI / nt as f64;
            for ip in 0..np {
                let phi = (ip as f64 + 0.5) * 2.0 * std::f64::consts::PI / np as f64;
                let y = hoa_coefficients(3, theta, phi).expect("sh");
                let w = theta.sin() * (std::f64::consts::PI / nt as f64) * (2.0 * std::f64::consts::PI / np as f64);
                for i in 0..16 {
                    for j in 0..16 {
                        gram[i][j] += f64::from(y[i]) * f64::from(y[j]) * w;
                    }
                }
            }
        }
        for i in 0..16 {
            for j in 0..16 {
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((gram[i][j] - want).abs() < 2e-3, "{i} {j} {}", gram[i][j]);
            }
        }
        assert_eq!(hoa_coefficients(1, 0.3, 0.2).expect("sh").len(), 4);
        assert!(hoa_coefficients(4, 0.0, 0.0).is_err());
    }

    #[test]
    fn synthesis() {
        let a = vec![vec![1.0f32, 2.0], vec![0.0, 1.0]];
        let w = vec![vec![1.0f32, 1.0], vec![0.5, 0.0]];
        let res = vec![vec![0.0f32, 1.0], vec![1.0, 1.0]];
        let out = hoa_synthesize(&a, &w, &res).expect("synth");
        assert_eq!(out, vec![vec![2.0, 2.0], vec![1.5, 1.0]]);
        assert!(hoa_synthesize(&a, &w, &res[..1]).is_err());
        assert!(hoa_synthesize(&[vec![1.0]], &w, &res[..1]).is_err());
    }
}
