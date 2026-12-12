//! Regression tests for inputs the nightly fuzzer (CFA4-SECURITY-001 B2) found: no panic, and the
//! out-of-range value is rejected, not wrapped around.

use cfa4_hevc::Decoder;
use cfa4_hevc::params::Pps;

/// Removes the emulation-prevention bytes (`00 00 03` -> `00 00`) of a NAL payload.
fn unescape(nal: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(nal.len());
    let mut zeros = 0;
    for &b in nal {
        if zeros >= 2 && b == 3 {
            zeros = 0;
            continue;
        }
        zeros = if b == 0 { zeros + 1 } else { 0 };
        out.push(b);
    }
    out
}

/// PPS (NAL type 34) whose `pps_range_extension` carries `log2_max_transform_skip_block_size_minus2`
/// = 2^32 - 2 (ue(v) `0000 0000 0000 0000 0000 0000 0000 0001 1111 1111 1111 1111 1111 1111 1111 1111`
/// would be the maximum): the sum with 2 used to overflow.
#[test]
fn pps_range_extension_huge_ue_is_rejected() {
    // The libFuzzer finding of 2026-12-12 (41 bytes), PPS NAL after the first start code.
    let crash: [u8; 41] = [
        0x04, 0xff, 0x7e, 0x00, 0x7e, 0x81, 0x81, 0x00, 0x82, 0x21, 0x00, 0x00, 0x00, 0x01, 0x44, 0x04, 0xff, 0xff, 0xff, 0x7e, 0x7e, 0x28, 0x00, 0x00, 0x00,
        0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x25, 0x00, 0x7e, 0x00, 0x00, 0x7e, 0x7e, 0x7e, 0x7e,
    ];
    let mut dec = Decoder::with_threads(1);
    let _ = dec.decode(&crash, 0);
    let _ = dec.flush();
    // The PPS itself: after the 4-byte start code and the 2-byte NAL header.
    let start = crash.windows(4).position(|w| w == [0, 0, 0, 1]).map(|p| p + 6).unwrap_or(crash.len());
    let rbsp = unescape(&crash[start..]);
    assert!(Pps::parse(&rbsp).is_err());
}

/// SPS with huge `log2_diff_max_min_luma_coding_block_size` / transform-block ue(v): the sums with
/// `log2_min_cb` / `log2_min_tb` overflowed (libFuzzer finding of 2026-12-12, 67 bytes).
#[test]
fn sps_huge_block_size_ue_does_not_overflow() {
    let crash: [u8; 67] = [
        0x00, 0x00, 0x01, 0x42, 0x01, 0x42, 0x01, 0x08, 0x00, 0x8b, 0x00, 0xa3, 0xa3, 0xa3, 0x01, 0x08, 0x00, 0x8b, 0x00, 0xa3, 0xa3, 0xa3, 0xa3, 0xa3, 0x00,
        0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x03, 0x01, 0x44, 0x01, 0x08, 0xbc, 0x8b, 0x8b, 0x8b, 0x8b, 0x42, 0x01, 0x08, 0x00, 0x8b,
        0x8b, 0x8b, 0x8b, 0x8b, 0x8b, 0x8b, 0x8b, 0x3a, 0x8b, 0x8b, 0x8b, 0x8b, 0x00, 0x00, 0x00, 0x30, 0x8b,
    ];
    let mut dec = Decoder::with_threads(1);
    let _ = dec.decode(&crash, 0);
    let _ = dec.flush();
}
