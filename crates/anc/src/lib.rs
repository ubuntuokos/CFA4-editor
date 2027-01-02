//! Ancillary data packets (layer L0, CFA4-DECKLINK-001 F0.5).
//!
//! One implementation for the SDI area (DeckLink) and for ST 2110-40: the packet type here, and
//! later (F3.1) the ST 291 packing and checksum, ST 334 captions, ST 2016-3 AFD, ST 12-2 timecode
//! and ST 2038 streams. The ST 2110-40 RTP packaging (RFC 8331) stays in `cfa4-st2110`.
//!
//! State: the packet type with a checked constructor, the frame block, the ST 291 word form
//! ([`st291`]) and v210 lines ([`v210`]). No `unsafe`, no threads, no
//! allocation beyond the payload; every function returns a `Result`.

use serde::{Deserialize, Serialize};

pub mod st291;
pub mod v210;

pub use st291::{Fault, FaultKind, WordScan, check_parity, checksum, packet_words, scan_words, with_parity};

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

/// Largest packet count of one [`encode_block`] block (a frame never carries more).
pub const MAX_BLOCK_PACKETS: usize = 512;

/// Why a block could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BlockError {
    #[error("ancillary block is cut short")]
    Truncated,
    #[error("ancillary block holds more than {MAX_BLOCK_PACKETS} packets")]
    TooMany,
    #[error("ancillary block has an unknown data stream")]
    UnknownStream,
}

/// Packs the packets of one frame into a byte block (the form the frame ring carries):
/// `count` u16 little-endian, then per packet `did`, `sdid`, `stream` (0 luma, 1 chroma),
/// `line` u16, `horizontal_offset` u16, `len` u8 and the payload. Packets beyond
/// [`MAX_BLOCK_PACKETS`] are left out.
pub fn encode_block(packets: &[AncPacket]) -> Vec<u8> {
    let packets = packets.get(..MAX_BLOCK_PACKETS).unwrap_or(packets);
    let mut out = Vec::with_capacity(2 + packets.iter().map(|p| 8 + p.payload.len()).sum::<usize>());
    out.extend_from_slice(&(packets.len() as u16).to_le_bytes());
    for p in packets {
        out.extend_from_slice(&[p.did, p.sdid, u8::from(p.location.stream == AncStream::Chroma)]);
        out.extend_from_slice(&p.location.line.to_le_bytes());
        out.extend_from_slice(&p.location.horizontal_offset.to_le_bytes());
        out.push(p.payload.len() as u8);
        out.extend_from_slice(&p.payload);
    }
    out
}

/// Reads a block made by [`encode_block`]. An empty block is no packets. Hostile input is an
/// error, never a panic or a large allocation.
pub fn decode_block(block: &[u8]) -> Result<Vec<AncPacket>, BlockError> {
    if block.is_empty() {
        return Ok(Vec::new());
    }
    let count = block.get(..2).map(|b| usize::from(u16::from_le_bytes([b[0], b[1]]))).ok_or(BlockError::Truncated)?;
    if count > MAX_BLOCK_PACKETS {
        return Err(BlockError::TooMany);
    }
    let mut at = 2usize;
    let mut out = Vec::with_capacity(count);
    for _ in 0..count {
        let head = block.get(at..at + 8).ok_or(BlockError::Truncated)?;
        let stream = match head[2] {
            0 => AncStream::Luma,
            1 => AncStream::Chroma,
            _ => return Err(BlockError::UnknownStream),
        };
        let line = u16::from_le_bytes([head[3], head[4]]);
        let horizontal_offset = u16::from_le_bytes([head[5], head[6]]);
        let len = usize::from(head[7]);
        let payload = block.get(at + 8..at + 8 + len).ok_or(BlockError::Truncated)?.to_vec();
        out.push(AncPacket { did: head[0], sdid: head[1], location: AncLocation { line, horizontal_offset, stream }, payload });
        at += 8 + len;
    }
    Ok(out)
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

    #[test]
    fn a_block_round_trips() {
        let a = AncPacket::new(0x61, 0x01, AncLocation { line: 9, horizontal_offset: 3, stream: AncStream::Chroma }, vec![7, 8]).unwrap();
        let b = AncPacket::new(0x41, 0x05, AncLocation::default(), vec![]).unwrap();
        let block = encode_block(&[a.clone(), b.clone()]);
        assert_eq!(decode_block(&block), Ok(vec![a, b]));
        assert_eq!(decode_block(&[]), Ok(Vec::new()));
    }

    #[test]
    fn hostile_blocks_are_errors() {
        let a = AncPacket::new(1, 2, AncLocation::default(), vec![1, 2, 3]).unwrap();
        let block = encode_block(&[a]);
        for cut in 1..block.len() {
            assert!(decode_block(&block[..cut]).is_err(), "cut at {cut}");
        }
        assert_eq!(decode_block(&[0xFF, 0xFF]), Err(BlockError::TooMany));
        let mut bad = block.clone();
        bad[4] = 9;
        assert_eq!(decode_block(&bad), Err(BlockError::UnknownStream));
    }
}
