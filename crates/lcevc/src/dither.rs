// SPDX-License-Identifier: BSD-3-Clause-Clear
// Copyright (c) V-Nova International Limited 2014-2026. All rights reserved.
// Ported to Rust for CFA4 from LCEVCdec 4.3.1 (https://github.com/v-novaltd/LCEVCdec, commit
// e295d843). As LCEVCdec requires, this file stays under the BSD-3-Clause-Clear licence and the
// additional licensing information in `crates/lcevc/LICENSE.LCEVCdec`: NO PATENT LICENCES ARE
// GRANTED by it.
//! Dithering (LCEVCdec `pixel_processing/src/dither.c`, `common/src/random.c`): a table of
//! 16384 pseudo-random 16-bit values, a per-frame strength and seed, and one random generator
//! per plane and upscale (or sharpen) pass that picks where in the table each row starts.

/// Entries in the global table (`kDitherBufferSize`).
pub(crate) const TABLE_SIZE: usize = 16384;

/// The seed a seed of 0 stands for. LCEVCdec turns 0 into the wall clock, which would make the
/// output differ from run to run; CFA4 wants it reproducible.
const DEFAULT_SEED: u64 = 0x4346_4134_4C43_4556;

fn splitmix64_next(value: &mut u64) -> u64 {
    *value = value.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut x = *value;
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// `LdcRandom`: xoshiro128+.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Random {
    state: [u32; 4],
}

impl Random {
    pub(crate) fn new(seed: u64) -> Self {
        let mut seed = if seed == 0 { DEFAULT_SEED } else { seed };
        let a = splitmix64_next(&mut seed);
        let b = splitmix64_next(&mut seed);
        Self { state: [a as u32, (a >> 32) as u32, b as u32, (b >> 32) as u32] }
    }

    pub(crate) fn next(&mut self) -> u32 {
        let s = &mut self.state;
        let result = s[0].wrapping_add(s[3]);
        let tmp = s[1] << 9;
        s[2] ^= s[0];
        s[3] ^= s[1];
        s[1] ^= s[2];
        s[0] ^= s[3];
        s[2] ^= tmp;
        s[3] = s[3].rotate_left(11);
        result
    }
}

/// `ldppDitherGlobalInitialize`: the table for a seed.
pub(crate) fn table(seed: u64) -> Vec<u16> {
    let mut random = Random::new(seed);
    (0..TABLE_SIZE).map(|_| (random.next() >> 16) as u16).collect()
}

/// What one pass (an upscale or a sharpen of one plane) needs: `LdppDitherSlice`.
pub(crate) struct Dither<'a> {
    table: &'a [u16],
    pub(crate) strength: i32,
    random: Random,
    /// Set when a read went past the end of the table. LCEVCdec reads the memory behind it
    /// there, which has no defined value, so the picture can then differ from LCEVCdec's.
    pub(crate) overrun: bool,
}

impl<'a> Dither<'a> {
    /// `ldppDitherSliceInitialise` for the single slice that starts at row 0.
    pub(crate) fn new(table: &'a [u16], frame_seed: u64, strength: u8, plane: usize) -> Self {
        let seed = frame_seed ^ ((plane as u64) << 32);
        Self { table, strength: i32::from(strength), random: Random::new(seed), overrun: false }
    }

    /// `ldppDitherGetBuffer`: where in the table the next row starts; `None` when the row
    /// needs more than the whole table.
    pub(crate) fn row_start(&mut self, length: usize) -> Option<usize> {
        let room = TABLE_SIZE.checked_sub(length).filter(|&r| r > 0)?;
        Some(self.random.next() as usize % room)
    }

    /// `ldppDitherApplyScalar` for the table entry `index`: `value` moved by the dither.
    pub(crate) fn apply(&mut self, value: i32, index: usize, shift: u32) -> i32 {
        let entry = match self.table.get(index) {
            Some(&e) => i32::from(e),
            None => {
                self.overrun = true;
                0
            }
        };
        let delta = self.strength - ((entry * (self.strength * 2 + 1)) >> 16);
        value.saturating_add(delta.saturating_mul(1 << shift))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_zero_is_the_fixed_default_and_the_table_is_reproducible() {
        let (a, b) = (table(0), table(DEFAULT_SEED));
        assert_eq!(a.len(), TABLE_SIZE);
        assert_eq!(a, b);
        assert_ne!(a, table(1));
    }

    #[test]
    fn rows_need_room_in_the_table() {
        let t = table(7);
        let mut d = Dither::new(&t, 5, 3, 0);
        assert_eq!(d.row_start(TABLE_SIZE), None);
        assert_eq!(d.row_start(TABLE_SIZE + 1), None);
        let start = d.row_start(100).unwrap_or(usize::MAX);
        assert!(start < TABLE_SIZE - 100);
    }

    #[test]
    fn reading_past_the_table_is_flagged_not_fatal() {
        let t = table(7);
        let mut d = Dither::new(&t, 5, 4, 1);
        assert!(!d.overrun);
        assert_eq!(d.apply(100, TABLE_SIZE, 0), 100 + 4);
        assert!(d.overrun);
    }

    #[test]
    fn strength_zero_changes_nothing() {
        let t = table(7);
        let mut d = Dither::new(&t, 5, 0, 0);
        for i in 0..64 {
            assert_eq!(d.apply(1000, i, 5), 1000);
        }
    }
}
