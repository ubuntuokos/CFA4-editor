//! SMPTE ST 291-1 packing: the 10-bit word form of an ancillary data packet (CFA4-DECKLINK-001
//! F3.1). Written from the public document's section and table numbers; no text of the standard
//! is reproduced.
//!
//! A packet on the wire is the ancillary data flag (`000h 3FFh 3FFh`), the DID word, the SDID (or
//! data block number) word, the data count word, that many user data words and the checksum word.
//! Every word except the flag and the checksum carries 8 bits in b0..b7, an even parity bit in b8
//! and the inverse of b8 in b9. The checksum is the 9-bit sum of b0..b8 of the DID through the
//! last user data word, with b9 the inverse of b8.
//!
//! Every input is hostile: a damaged packet (wrong parity, wrong checksum, cut short) is reported
//! in [`WordScan::faults`] and never panics; the scan always terminates.

use serde::{Deserialize, Serialize};

use crate::{AncLocation, AncPacket, AncStream};

/// The ancillary data flag of 10-bit ancillary data (ST 291-1 §5).
pub const ADF: [u16; 3] = [0x000, 0x3FF, 0x3FF];

/// Words of a packet around its user data: flag (3), DID, SDID, data count, checksum.
pub const OVERHEAD_WORDS: usize = 7;

/// The 10-bit word of an 8-bit value: even parity in b8, its inverse in b9.
pub fn with_parity(b: u8) -> u16 {
    let p = u16::from(b.count_ones() & 1 == 1);
    u16::from(b) | (p << 8) | ((p ^ 1) << 9)
}

/// The 8 bits of a 10-bit word if its two parity bits are right.
pub fn check_parity(w: u16) -> Option<u8> {
    let b = (w & 0xFF) as u8;
    (w & 0x3FF == with_parity(b)).then_some(b)
}

/// The checksum word over the DID, SDID, data count and user data words (as 10-bit words).
pub fn checksum(body: &[u16]) -> u16 {
    let sum = body.iter().fold(0u16, |a, &w| a.wrapping_add(w & 0x1FF)) & 0x1FF;
    sum | (((sum >> 8) & 1) ^ 1) << 9
}

/// What was wrong with a packet found by a scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FaultKind {
    /// A word of the DID, SDID or data count has a wrong parity bit.
    HeaderParity,
    /// A user data word has a wrong parity bit.
    DataParity,
    /// The checksum word does not match.
    Checksum,
    /// The data count runs past the end of the words.
    Truncated,
}

/// A damaged packet: its kind and the position of its first flag word in the stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Fault {
    pub position: usize,
    pub kind: FaultKind,
}

/// The result of scanning one stream of words: the valid packets and the damaged ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WordScan {
    pub packets: Vec<AncPacket>,
    pub faults: Vec<Fault>,
}



/// The words of one packet: flag, DID, SDID, data count, user data, checksum.
pub fn packet_words(p: &AncPacket) -> Vec<u16> {
    let mut w = Vec::with_capacity(OVERHEAD_WORDS + p.payload().len());
    w.extend_from_slice(&ADF);
    w.push(with_parity(p.did));
    w.push(with_parity(p.sdid));
    w.push(with_parity(u8::try_from(p.payload().len()).unwrap_or(u8::MAX)));
    w.extend(p.payload().iter().map(|&b| with_parity(b)));
    let cs = checksum(&w[3..]);
    w.push(cs);
    w
}

/// Finds the packets in a stream of 10-bit words (a luma or a chroma stream of one line).
/// `line` and `stream` are copied into each packet's location; `horizontal_offset` is the index
/// of the packet's first flag word (saturating at `u16::MAX`). Bits above b9 are ignored.
/// Damaged packets are listed in `faults` and skipped past their flag only, so a damaged data
/// count cannot hide the packets behind it.
pub fn scan_words(words: &[u16], line: u16, stream: AncStream) -> WordScan {
    let mut out = WordScan::default();
    let mut i = 0usize;
    while let Some(head) = words.get(i..i + 6) {
        if head[0] & 0x3FF != ADF[0] || head[1] & 0x3FF != ADF[1] || head[2] & 0x3FF != ADF[2] {
            i += 1;
            continue;
        }
        let (Some(did), Some(sdid), Some(dc)) = (check_parity(head[3]), check_parity(head[4]), check_parity(head[5])) else {
            out.faults.push(Fault { position: i, kind: FaultKind::HeaderParity });
            i += 3;
            continue;
        };
        let dc = usize::from(dc);
        let Some(body) = words.get(i + 3..i + 6 + dc) else {
            out.faults.push(Fault { position: i, kind: FaultKind::Truncated });
            i += 3;
            continue;
        };
        let Some(&cs) = words.get(i + 6 + dc) else {
            out.faults.push(Fault { position: i, kind: FaultKind::Truncated });
            i += 3;
            continue;
        };
        let masked: Vec<u16> = body.iter().map(|&w| w & 0x3FF).collect();
        if checksum(&masked) != cs & 0x3FF {
            out.faults.push(Fault { position: i, kind: FaultKind::Checksum });
            i += 3;
            continue;
        }
        let data: Option<Vec<u8>> = masked.get(3..).unwrap_or(&[]).iter().map(|&w| check_parity(w)).collect();
        let Some(data) = data else {
            out.faults.push(Fault { position: i, kind: FaultKind::DataParity });
            i += 3;
            continue;
        };
        let location = AncLocation { line, horizontal_offset: u16::try_from(i).unwrap_or(u16::MAX), stream };
        if let Ok(p) = AncPacket::new(did, sdid, location, data) {
            out.packets.push(p);
        }
        i += 7 + dc;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn packet(did: u8, sdid: u8, data: &[u8]) -> AncPacket {
        AncPacket::new(did, sdid, AncLocation::default(), data.to_vec()).unwrap()
    }

    #[test]
    fn parity_words_are_even_and_inverted() {
        assert_eq!(with_parity(0x00), 0x200);
        assert_eq!(with_parity(0x01), 0x101);
        assert_eq!(with_parity(0x03), 0x203);
        assert_eq!(with_parity(0xFF), 0x2FF);
        for b in 0..=255u8 {
            assert_eq!(check_parity(with_parity(b)), Some(b));
            assert_eq!(check_parity(with_parity(b) ^ 0x100), None, "b8 flipped for {b}");
            assert_eq!(check_parity(with_parity(b) ^ 0x200), None, "b9 flipped for {b}");
        }
    }

    /// Built by hand: DID 61h (odd, 0x161), SDID 01h (0x101), DC 2 (0x102), UDW 96h 69h (0x296,
    /// 0x269); the low 9 bits sum to 0x863, 9 bits = 0x063, b8 = 0 so b9 = 1: checksum 0x263.
    #[test]
    fn a_hand_built_packet_matches() {
        let p = packet(0x61, 0x01, &[0x96, 0x69]);
        assert_eq!(packet_words(&p), [0x000, 0x3FF, 0x3FF, 0x161, 0x101, 0x102, 0x296, 0x269, 0x263]);
    }

    /// An empty packet: DID 41h (0x241: two bits... 0x41 has 2 ones, even, b9 set), SDID 05h
    /// (0x205), DC 0 (0x200); the sum 0x241 + 0x205 + 0x200 = 0x646 → 0x046, b8 = 0 → 0x246.
    #[test]
    fn an_empty_packet_matches() {
        assert_eq!(packet_words(&packet(0x41, 0x05, &[])), [0x000, 0x3FF, 0x3FF, 0x241, 0x205, 0x200, 0x246]);
    }

    #[test]
    fn a_scan_finds_packets_and_offsets() {
        let a = packet(0x61, 0x01, &[1, 2, 3]);
        let b = packet(0x41, 0x05, &[9; 8]);
        let mut words = vec![0x040u16; 5];
        words.extend(packet_words(&a));
        words.extend([0x040; 2]);
        words.extend(packet_words(&b));
        let s = scan_words(&words, 9, AncStream::Luma);
        assert!(s.faults.is_empty());
        assert_eq!(s.packets.len(), 2);
        assert_eq!((s.packets[0].did, s.packets[0].payload()), (0x61, &[1u8, 2, 3][..]));
        assert_eq!(s.packets[0].location, AncLocation { line: 9, horizontal_offset: 5, stream: AncStream::Luma });
        assert_eq!(s.packets[1].location.horizontal_offset, 5 + 10 + 2);
    }

    #[test]
    fn damage_is_reported_and_does_not_hide_later_packets() {
        let good = packet(0x41, 0x05, &[7; 8]);
        let bad = packet(0x61, 0x01, &[1, 2, 3]);
        let base = packet_words(&bad);
        let mut wrong_sum = base.clone();
        *wrong_sum.last_mut().unwrap() ^= 0x001;
        let mut wrong_header = base.clone();
        wrong_header[3] ^= 0x100;
        let mut wrong_data = base.clone();
        wrong_data[6] ^= 0x200;
        // the checksum covers the parity bits, so a flipped data parity bit is a checksum fault
        // unless the checksum is recomputed
        let fixed = checksum(&wrong_data[3..wrong_data.len() - 1]);
        *wrong_data.last_mut().unwrap() = fixed;
        let mut cut = base.clone();
        cut.truncate(cut.len() - 2);
        for (words, kind) in [
            (wrong_sum, FaultKind::Checksum),
            (wrong_header, FaultKind::HeaderParity),
            (wrong_data, FaultKind::DataParity),
            (cut, FaultKind::Truncated),
        ] {
            let mut line = words.clone();
            if kind != FaultKind::Truncated {
                // (a cut packet is the end of the line: a packet behind it would be its data)
                line.extend(packet_words(&good));
            }
            let s = scan_words(&line, 0, AncStream::Chroma);
            assert_eq!(s.faults.first().map(|f| f.kind), Some(kind));
            if kind != FaultKind::Truncated {
                assert_eq!(s.packets.len(), 1, "{kind:?}");
            }
        }
    }

    #[test]
    fn hostile_words_never_panic() {
        let mut seed = 0x1234_5678u32;
        for _ in 0..2000 {
            let n = (seed % 64) as usize;
            let mut words = Vec::new();
            for _ in 0..n {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                words.push(match seed >> 28 {
                    0..=3 => 0x000,
                    4..=8 => 0x3FF,
                    _ => (seed >> 8) as u16,
                });
            }
            let _ = scan_words(&words, 0, AncStream::Luma);
        }
        assert!(scan_words(&[], 0, AncStream::Luma).packets.is_empty());
    }
}
