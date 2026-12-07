//! Ancillary data packets (layer L0, CFA4-DECKLINK-001 F0.5).
//!
//! One implementation for the SDI area (DeckLink) and for ST 2110-40: the packet type here, and
//! later (F3.1) the ST 291 packing and checksum, ST 334 captions, ST 2016-3 AFD, ST 12-2 timecode
//! and ST 2038 streams. The ST 2110-40 RTP packaging (RFC 8331) stays in `cfa4-st2110`.
//!
//! This is the skeleton: the packet type with a checked constructor. No `unsafe`, no threads, no
//! allocation beyond the payload; every function returns a `Result`.

use serde::{Deserialize, Serialize};

/// Largest user-data-word count of an ST 291 packet (the data count is 8 bits).
pub const MAX_PAYLOAD: usize = 255;

/// Which ST 291 data stream carries the packet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AncStream {
    /// The luma (Y) or the only data stream.
    #[default]
    Luma,
    /// The chroma (C) data stream.
    Chroma,
}

/// Where a packet sits in the picture (`line` 0 means "not signalled").
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AncLocation {
    pub line: u16,
    pub horizontal_offset: u16,
    pub stream: AncStream,
}

/// One ancillary data packet: identification, location and the 8-bit user data words.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AncPacket {
    pub did: u8,
    pub sdid: u8,
    pub location: AncLocation,
    payload: Vec<u8>,
}

/// Why a packet could not be built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum AncError {
    /// The payload is longer than an ST 291 packet can carry.
    #[error("ancillary payload of {0} bytes is longer than {MAX_PAYLOAD}")]
    PayloadTooLong(usize),
}

impl AncPacket {
    /// Builds a packet; the payload must fit the 8-bit data count.
    pub fn new(did: u8, sdid: u8, location: AncLocation, payload: Vec<u8>) -> Result<Self, AncError> {
        if payload.len() > MAX_PAYLOAD {
            return Err(AncError::PayloadTooLong(payload.len()));
        }
        Ok(Self { did, sdid, location, payload })
    }

    /// The user data words.
    pub fn payload(&self) -> &[u8] {
        &self.payload
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_packet_keeps_its_payload() {
        let p = AncPacket::new(0x41, 0x05, AncLocation::default(), vec![1, 2, 3]).unwrap();
        assert_eq!((p.did, p.sdid, p.payload()), (0x41, 0x05, &[1u8, 2, 3][..]));
    }

    #[test]
    fn an_oversized_payload_is_an_error_not_a_panic() {
        assert_eq!(AncPacket::new(0, 0, AncLocation::default(), vec![0; MAX_PAYLOAD + 1]), Err(AncError::PayloadTooLong(MAX_PAYLOAD + 1)));
        assert!(AncPacket::new(0, 0, AncLocation::default(), vec![0; MAX_PAYLOAD]).is_ok());
    }

    #[test]
    fn a_packet_round_trips_through_json() {
        let p = AncPacket::new(0x61, 0x01, AncLocation { line: 9, horizontal_offset: 0, stream: AncStream::Chroma }, vec![7]).unwrap();
        let back: AncPacket = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
    }
}
