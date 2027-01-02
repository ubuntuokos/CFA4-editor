//! The ST 2016-3 ancillary data packet of AFD and Bar Data (CFA4-DECKLINK-001 F3.4.1).
//!
//! The packet carries DID 41h, SDID 05h and a data count of 8. The first user data word is the
//! AFD information byte, the second and third are reserved, and the fourth to eighth are the five
//! Bar Data bytes (ST 2016-3 §4, Table 1). The ST 291 parity and checksum are the business of
//! `cfa4-anc`; this module maps the packet's 8-bit words to [`Afd`] and [`BarData`] and back.
//!
//! Writing is strict (the reserved words are 0). Reading is lenient about the reserved words
//! (a non-zero one is accepted and reported) and strict about the data count, the reserved bits
//! of the information byte and the Bar Data flags.

use cfa4_anc::{AncLocation, AncPacket};

use crate::{Afd, AfdError, BarData};

/// Data identification word of the packet.
pub const DID: u8 = 0x41;
/// Secondary data identification word of the packet.
pub const SDID: u8 = 0x05;
/// User data words of the packet.
pub const DATA_COUNT: usize = 8;

/// The content of one AFD packet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AfdPacket {
    pub afd: Afd,
    pub bars: BarData,
}

/// A packet read by [`from_packet`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Read {
    pub packet: AfdPacket,
    /// One of the reserved words was not 0 (accepted; the caller counts it).
    pub reserved_nonzero: bool,
}

/// The ancillary packet of `packet` at `location`.
pub fn to_packet(packet: AfdPacket, location: AncLocation) -> Result<AncPacket, AfdError> {
    let bars = packet.bars.to_bytes()?;
    let mut data = Vec::with_capacity(DATA_COUNT);
    data.push(packet.afd.to_byte());
    data.extend_from_slice(&[0, 0]);
    data.extend_from_slice(&bars);
    AncPacket::new(DID, SDID, location, data).map_err(|_| AfdError::DataCount(DATA_COUNT))
}

/// Reads an AFD packet. `Ok(None)` when the packet is not an AFD packet (another DID or SDID).
pub fn from_packet(p: &AncPacket) -> Result<Option<Read>, AfdError> {
    if p.did != DID || p.sdid != SDID {
        return Ok(None);
    }
    let [info, r1, r2, b0, b1, b2, b3, b4] = *p.payload() else {
        return Err(AfdError::DataCount(p.payload().len()));
    };
    Ok(Some(Read { packet: AfdPacket { afd: Afd::from_byte(info)?, bars: BarData::from_bytes(&[b0, b1, b2, b3, b4])? }, reserved_nonzero: r1 != 0 || r2 != 0 }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AfdCode;

    fn afd(code: u8, wide: bool) -> Afd {
        Afd::new(AfdCode::new(code).unwrap(), wide)
    }

    /// Built by hand from the layout: code 1010 with the wide bit is byte 0101_0100 = 0x54; the
    /// top/bottom pair has flags 0xC0 and two fields `11` + 14 bits: 0xC000 | 40 and 0xC000 | 1040.
    #[test]
    fn a_hand_built_packet_matches() {
        let p = to_packet(AfdPacket { afd: afd(0b1010, true), bars: BarData::TopBottom { top_end: 40, bottom_start: 1040 } }, AncLocation::default()).unwrap();
        assert_eq!((p.did, p.sdid), (0x41, 0x05));
        assert_eq!(p.payload(), [0x54, 0, 0, 0xC0, 0xC0, 0x28, 0xC4, 0x10]);
    }

    #[test]
    fn all_codes_aspects_and_bars_round_trip() {
        let bars = [
            BarData::None,
            BarData::TopBottom { top_end: 0, bottom_start: 0 },
            BarData::TopBottom { top_end: 135, bottom_start: 945 },
            BarData::LeftRight { left_end: 240, right_start: 1680 },
            BarData::LeftRight { left_end: 0x3fff, right_start: 0x3fff },
        ];
        for code in 0..=15 {
            for wide in [false, true] {
                for b in bars {
                    let original = AfdPacket { afd: afd(code, wide), bars: b };
                    let p = to_packet(original, AncLocation::default()).unwrap();
                    assert_eq!(p.payload().len(), DATA_COUNT);
                    assert_eq!(from_packet(&p).unwrap(), Some(Read { packet: original, reserved_nonzero: false }));
                }
            }
        }
    }

    #[test]
    fn another_packet_is_not_an_afd_packet() {
        let p = AncPacket::new(0x61, 0x01, AncLocation::default(), vec![0; 8]).unwrap();
        assert_eq!(from_packet(&p), Ok(None));
        let p = AncPacket::new(0x41, 0x06, AncLocation::default(), vec![0; 8]).unwrap();
        assert_eq!(from_packet(&p), Ok(None));
    }

    #[test]
    fn a_nonzero_reserved_word_is_accepted_and_reported() {
        let mut data = vec![0x54, 0, 0, 0, 0, 0, 0, 0];
        data[1] = 0x80;
        let p = AncPacket::new(DID, SDID, AncLocation::default(), data).unwrap();
        let r = from_packet(&p).unwrap().unwrap();
        assert!(r.reserved_nonzero);
        assert_eq!(r.packet.afd, afd(0b1010, true));
    }

    #[test]
    fn hostile_packets_are_errors_never_panics() {
        // every information byte: only the ones with the reserved bits clear are accepted
        for info in 0..=255u8 {
            let p = AncPacket::new(DID, SDID, AncLocation::default(), vec![info, 0, 0, 0, 0, 0, 0, 0]).unwrap();
            let r = from_packet(&p);
            assert_eq!(r.is_ok(), info & 0b1000_0011 == 0, "{info:#04x}");
        }
        // every flags byte with a fixed (valid or not) field
        for flags in 0..=255u8 {
            let p = AncPacket::new(DID, SDID, AncLocation::default(), vec![0, 0, 0, flags, 0xC0, 0x10, 0xC0, 0x20]).unwrap();
            let _ = from_packet(&p);
        }
        // every data count from 0 to 255
        for n in 0..=255usize {
            let p = AncPacket::new(DID, SDID, AncLocation::default(), vec![0; n]).unwrap();
            assert_eq!(from_packet(&p).is_ok(), n == DATA_COUNT, "{n}");
        }
        // bar value out of range or without markers
        let p = AncPacket::new(DID, SDID, AncLocation::default(), vec![0, 0, 0, 0xC0, 0x00, 0x10, 0xC0, 0x20]).unwrap();
        assert!(matches!(from_packet(&p), Err(AfdError::BarMarker(_))));
        let bad = AfdPacket { afd: afd(8, false), bars: BarData::TopBottom { top_end: 0x4000, bottom_start: 0 } };
        assert!(matches!(to_packet(bad, AncLocation::default()), Err(AfdError::BarValue(_))));
    }

    #[test]
    fn a_hundred_thousand_random_packets_do_not_panic() {
        let mut s = 0x9E37_79B9u32;
        for _ in 0..100_000 {
            s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let n = (s >> 24) as usize % 12;
            let data: Vec<u8> = (0..n)
                .map(|_| {
                    s = s.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                    (s >> 16) as u8
                })
                .collect();
            let (did, sdid) = if s & 1 == 0 { (DID, SDID) } else { (DID, (s >> 8) as u8) };
            let p = AncPacket::new(did, sdid, AncLocation::default(), data).unwrap();
            let r = std::panic::catch_unwind(|| from_packet(&p));
            assert!(r.is_ok());
        }
    }
}
