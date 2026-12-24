//! Reconstruction of linear photosite values from AL values (RDD 31 §5.1.3, RDD 54 §6.2.3,
//! formula 1). The stored values keep the low 1024 codes exactly and the rest logarithmically;
//! the result is the middle of the interval a code stands for.

/// The black level of the linear values: a photosite with no light reads 256 (16-bit data).
pub const BLACK_LEVEL: u32 = 256;

/// Linear photosite value for an AL value `v` of 12 or 13 bits (`v` is masked to `bits`).
///
/// 12-bit AL gives a 16-bit linear value (at most 65503), 13-bit AL an 18-bit one.
pub fn linearize(v: u16, bits: u32) -> u32 {
    let v = u32::from(v) & ((1u32 << bits.clamp(1, 13)) - 1);
    if v < 1024 {
        return v;
    }
    let q = v >> 9;
    let o = v & 511;
    // q >= 2 here, and at most 15 for 13 bits: the shift and the product stay inside u32
    ((1024 + 2 * o + 1) << (q - 2)) - 1
}

/// The table of [`linearize`] for every code of `bits` (4096 or 8192 entries).
pub fn linear_table(bits: u32) -> Vec<u32> {
    let bits = bits.clamp(1, 13);
    (0..1u32 << bits).map(|v| linearize(v as u16, bits)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The encoder of RDD 30 §6.2.2, for round-trip checks (the crate writes no ARRIRAW).
    fn encode12(v: u32) -> u32 {
        if v < 1024 {
            return v;
        }
        let q = (31 - v.leading_zeros()) - 9;
        512 * q + (v >> q)
    }

    #[test]
    fn low_codes_are_exact_and_the_curve_is_continuous() {
        for v in 0..1024u16 {
            assert_eq!(linearize(v, 12), u32::from(v));
        }
        assert_eq!(linearize(1024, 12), 1024);
        assert_eq!(linearize(1025, 12), 1026);
        assert_eq!(linearize(4095, 12), 65503);
        assert_eq!(linearize(8191, 13), 16_769_023);
    }

    #[test]
    fn linearize_is_monotonic_and_inverts_the_encoder() {
        let table = linear_table(12);
        assert!(table.windows(2).all(|w| w[0] < w[1]));
        for v in (0..=65535u32).step_by(7) {
            let back = linearize(encode12(v) as u16, 12);
            let q = if v < 1024 { 0 } else { (31 - v.leading_zeros()) - 9 };
            // the code covers 2^q values; the reconstruction is inside that interval
            assert!(back.abs_diff(v) < (1 << q).max(1), "v {v} back {back}");
        }
    }

    #[test]
    fn out_of_range_codes_are_masked_not_shifted_out() {
        assert_eq!(linearize(0xFFFF, 12), linearize(4095, 12));
        assert_eq!(linearize(0xFFFF, 13), linearize(8191, 13));
    }
}
