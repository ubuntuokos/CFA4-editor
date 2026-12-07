//! Hostile input (VVC-TEST-017): truncated, mutated and random data must never panic or allocate
//! without bound in any parser of the crate.

use cfa4_vvc::{Sps, VvcConfig, annexb_access_units, detect_annexb, poc};

/// A small deterministic generator (no dependency).
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

fn everything(data: &[u8]) {
    let _ = detect_annexb(data);
    let aus = annexb_access_units(data);
    let _ = poc::picture_orders(&aus);
    let _ = poc::presentation_order(&aus);
    for au in &aus {
        let _ = (au.is_random_access(), au.is_disposable());
        for n in &au.nals {
            let _ = Sps::parse(n);
            let _ = VvcConfig::parse(n);
        }
    }
    let _ = cfa4_vvc::length_prefixed_to_annexb(data, 4, &[], false);
}

#[test]
fn random_and_mutated_data_never_panics() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    // pure noise, with and without start codes
    for len in [0usize, 1, 2, 3, 7, 64, 500, 4000] {
        for _ in 0..40 {
            let mut d: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
            everything(&d);
            for k in (0..len.saturating_sub(4)).step_by(37) {
                d[k..k + 4].copy_from_slice(&[0, 0, 0, 1]);
            }
            everything(&d);
        }
    }
    // a real stream, truncated and with flipped bytes
    let Ok(real) = std::fs::read(cfa4_testkit::workspace_root().join("target/fixtures/vvc/testsrc-330x202-24f-ip8.266")) else {
        eprintln!("SKIPPED: vvc fixture missing (scripts/dev/vvc-decoder.py fixtures)");
        return;
    };
    for cut in (0..real.len()).step_by(real.len() / 97 + 1) {
        everything(&real[..cut]);
    }
    for round in 0..120 {
        let mut d = real[..real.len().min(20_000)].to_vec();
        for _ in 0..1 + round % 12 {
            let i = (rng.next() as usize) % d.len();
            d[i] = rng.next() as u8;
        }
        everything(&d);
    }
}

#[test]
fn a_huge_declared_size_is_bounded() {
    // vvcC claims 65535 arrays of 65535 NAL units, but the data ends at once
    let mut rec = vec![0xFF, 0xFF];
    rec.extend(std::iter::repeat_n(0xFF, 200));
    assert!(VvcConfig::parse(&rec).is_err());
    // a picture of 2^20 x 2^20 is refused, not allocated
    let mut w = cfa4_bitstream::BitWriter::new();
    w.write_bits(0, 4);
    w.write_bits(0, 4);
    w.write_bits(0, 3);
    w.write_bits(1, 2);
    w.write_bits(0, 2);
    w.write_bit(false);
    w.write_bit(false);
    w.write_bit(false);
    w.write_ue(u32::MAX - 1);
    w.write_ue(u32::MAX - 1);
    assert!(Sps::parse_rbsp(&w.finish()).is_err());
}
