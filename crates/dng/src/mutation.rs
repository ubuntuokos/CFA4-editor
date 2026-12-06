//! Deterministic mutations of a valid file for the parser tests (AGENTS.md: truncation, bit flips
//! and corrupt sizes under `catch_unwind`).

/// Calls `f` with every truncation of `good`, with one bit flipped at every byte, and with every
/// aligned 2- and 4-byte field set to 0, its maximum and a large value (counts, offsets, sizes).
pub(crate) fn each_mutation(good: &[u8], mut f: impl FnMut(&[u8])) {
    for n in 0..good.len() {
        f(&good[..n]);
    }
    for i in 0..good.len() {
        for bit in [0x01u8, 0x80] {
            let mut b = good.to_vec();
            b[i] ^= bit;
            f(&b);
        }
    }
    for i in (0..good.len()).step_by(2) {
        for v in [0u32, u32::MAX, 0x7FFF_FFFF, 0x0001_0000] {
            let mut b = good.to_vec();
            let bytes = v.to_le_bytes();
            for (k, x) in bytes.iter().enumerate().take(4) {
                if let Some(t) = b.get_mut(i + k) {
                    *t = *x;
                }
            }
            f(&b);
            let mut b = good.to_vec();
            for (k, x) in bytes.iter().enumerate().take(2) {
                if let Some(t) = b.get_mut(i + k) {
                    *t = *x;
                }
            }
            f(&b);
        }
    }
}
