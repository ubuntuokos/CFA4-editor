//! DVD-Audio LPCM (`.aob`, private stream 1 sub-stream 0xA0): the channel assignment tables and
//! the unpacking of the two channel groups.
//!
//! The channel assignment tables and the group unpacking are re-expressed in Rust from VLC 3.0.21
//! `modules/codec/lpcm.c` (`p_aob_group1`, `p_aob_group2`, `AobHeader`, `AobExtract`):
//!
//! Copyright (C) 1999-2008 VLC authors and VideoLAN
//! Authors: Samuel Hocevar, Henri Fallon, Christophe Massiot, Gildas Bazin, Laurent Aimar,
//! Steinar H. Gunderson
//!
//! This code is free software; you can redistribute it and/or modify it under the terms of the
//! GNU Lesser General Public License as published by the Free Software Foundation; either version
//! 2.1 of the License, or (at your option) any later version (`crates/codecs/COPYING.LGPL-2.1`).
//! CFA4 changes are GPL-3.0-or-later. Registered in `docs/licensing.md` §5.
//!
//! Layout (checked sample for sample against FFmpeg's `pcm_dvda` decoder): the audio is a run of
//! units of two sample frames; each unit holds group 2's samples, then group 1's. Within a group,
//! 16-bit samples are big-endian and interleaved (frame, then channel); 24-bit samples store the
//! upper 16 bits of both frames that way, then one low byte per sample in the same order (the
//! DVD-Video LPCM group layout, [`crate::audio::decode_dvd_lpcm`]).

use cfa4_mpegts::AobFormat;

/// Loudspeakers of DVD-Audio, in the output (WAVE channel mask) order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Speaker {
    Left,
    Right,
    Center,
    Lfe,
    RearLeft,
    RearRight,
    RearCenter,
}

impl Speaker {
    /// The loudspeaker's short name, as the media info lists it (`"L"`, `"LFE"`, `"Ls"` …).
    pub fn name(self) -> &'static str {
        match self {
            Speaker::Left => "L",
            Speaker::Right => "R",
            Speaker::Center => "C",
            Speaker::Lfe => "LFE",
            Speaker::RearLeft => "Ls",
            Speaker::RearRight => "Rs",
            Speaker::RearCenter => "Cs",
        }
    }
}

use Speaker::{Center as C, Left as L, Lfe as LFE, RearCenter as RC, RearLeft as RL, RearRight as RR, Right as R};

/// Group 1 loudspeakers by channel assignment (VLC `p_aob_group1`).
const GROUP1: [&[Speaker]; 21] = [
    &[C],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R],
    &[L, R, C],
    &[L, R, C],
    &[L, R, C],
    &[L, R, C],
    &[L, R, C],
    &[L, R, RL, RR],
    &[L, R, RL, RR],
    &[L, R, RL, RR],
];

/// Group 2 loudspeakers by channel assignment (VLC `p_aob_group2`).
const GROUP2: [&[Speaker]; 21] = [
    &[],
    &[],
    &[RC],
    &[RL, RR],
    &[LFE],
    &[LFE, RC],
    &[LFE, RL, RR],
    &[C],
    &[C, RC],
    &[C, RL, RR],
    &[C, LFE],
    &[C, LFE, RC],
    &[C, LFE, RL, RR],
    &[RC],
    &[RL, RR],
    &[LFE],
    &[LFE, RC],
    &[LFE, RL, RR],
    &[LFE],
    &[C],
    &[C, LFE],
];

/// Loudspeakers of each group (group 2 empty when unused).
pub fn groups(f: &AobFormat) -> (&'static [Speaker], &'static [Speaker]) {
    let a = (f.assignment as usize).min(20);
    (GROUP1[a], if f.bits[1] == 0 { &[] } else { GROUP2[a] })
}

/// The output loudspeakers in order.
pub fn speakers(f: &AobFormat) -> Vec<Speaker> {
    let (g1, g2) = groups(f);
    let mut s: Vec<Speaker> = g1.iter().chain(g2).copied().collect();
    s.sort();
    s
}

/// Why CFA4 cannot decode `f` yet, if it cannot: the FFmpeg release CFA4 tests against (the oracle) decodes neither 20-bit
/// groups nor groups of different sample rates, and no public description gives their layout.
pub fn unsupported(f: &AobFormat) -> Option<String> {
    if f.bits.contains(&20) {
        return Some("DVD-Audio LPCM: 20-bit samples are not supported yet".into());
    }
    if f.bits[1] != 0 && f.sample_rate[0] != f.sample_rate[1] {
        return Some(format!(
            "DVD-Audio LPCM: channel groups at different sample rates ({} and {} Hz) are not supported yet",
            f.sample_rate[0], f.sample_rate[1]
        ));
    }
    None
}

/// Bytes per unit (two sample frames of both groups).
pub fn unit_bytes(f: &AobFormat) -> usize {
    let (g1, g2) = groups(f);
    crate::audio::dvd_lpcm_group_bytes(g1.len(), f.bits[0]) + if g2.is_empty() { 0 } else { crate::audio::dvd_lpcm_group_bytes(g2.len(), f.bits[1]) }
}

/// Decode whole units of `data` to planar samples in [`speakers`] order. Trailing bytes short of a
/// unit are ignored.
pub fn decode(data: &[u8], f: &AobFormat) -> Vec<Vec<f32>> {
    let (g1, g2) = groups(f);
    let b1 = crate::audio::dvd_lpcm_group_bytes(g1.len(), f.bits[0]);
    let b2 = if g2.is_empty() { 0 } else { crate::audio::dvd_lpcm_group_bytes(g2.len(), f.bits[1]) };
    let unit = b1 + b2;
    let units = data.len() / unit.max(1);
    let (mut d1, mut d2) = (Vec::with_capacity(units * b1), Vec::with_capacity(units * b2));
    for u in data.chunks_exact(unit.max(1)).take(units) {
        d2.extend_from_slice(&u[..b2]);
        d1.extend_from_slice(&u[b2..]);
    }
    let order = speakers(f);
    let mut out = vec![Vec::new(); order.len()];
    let planes = crate::audio::decode_dvd_lpcm(&d1, g1.len(), f.bits[0]).into_iter().zip(g1);
    let planes2 = if g2.is_empty() { Vec::new() } else { crate::audio::decode_dvd_lpcm(&d2, g2.len(), f.bits[1]) };
    for (p, s) in planes.chain(planes2.into_iter().zip(g2)) {
        if let Some(i) = order.iter().position(|o| o == s) {
            out[i] = p;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fmt(bits: [u32; 2], assignment: u8) -> AobFormat {
        AobFormat { bits, sample_rate: [48_000, if bits[1] == 0 { 0 } else { 48_000 }], assignment }
    }

    #[test]
    fn groups_never_share_a_loudspeaker() {
        for a in 0..21u8 {
            let s = speakers(&fmt([16, 16], a));
            let mut d = s.clone();
            d.dedup();
            assert_eq!(s, d, "assignment {a}");
            assert!(!s.is_empty());
        }
        assert_eq!(speakers(&fmt([16, 16], 20)), [L, R, C, LFE, RL, RR]);
        assert_eq!(speakers(&fmt([16, 0], 20)), [L, R, RL, RR]);
    }

    #[test]
    fn group_2_comes_first_in_each_unit() {
        // assignment 4: group 1 L R (16 bit), group 2 LFE (24 bit)
        let f = fmt([16, 24], 4);
        assert_eq!(unit_bytes(&f), 8 + 6);
        let unit = [0x10, 0x00, 0x20, 0x00, 0x01, 0x02, 0x40, 0x00, 0xC0, 0x00, 0x20, 0x00, 0xE0, 0x00];
        let p = decode(&unit, &f);
        assert_eq!(p.len(), 3);
        assert_eq!(p[0], [0.5, 0.25]);
        assert_eq!(p[1], [-0.5, -0.25]);
        assert_eq!(p[2], [((0x1000 << 8) | 1) as f32 / 8_388_608.0, ((0x2000 << 8) | 2) as f32 / 8_388_608.0]);
        assert!(decode(&unit[..13], &f).iter().all(Vec::is_empty));
    }

    #[test]
    fn twenty_bit_and_mixed_rates_are_refused() {
        assert!(unsupported(&fmt([20, 0], 1)).is_some());
        assert!(unsupported(&fmt([24, 20], 3)).is_some());
        assert!(unsupported(&AobFormat { bits: [24, 24], sample_rate: [96_000, 48_000], assignment: 3 }).is_some());
        assert!(unsupported(&fmt([24, 16], 3)).is_none());
    }
}
