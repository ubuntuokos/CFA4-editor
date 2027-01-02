//! v210 lines: the ancillary data of a vertical blanking line of a 10-bit 4:2:2 picture in the
//! v210 layout (CFA4-DECKLINK-001 F3.1). Three 10-bit samples sit in each little-endian 32-bit
//! word, in the order Cb0 Y0 Cr0, Y1 Cb1 Y2, Cr1 Y3 Cb2, Y4 Cr2 Y5; the stride is the width
//! rounded up to 48 pixels times 8/3 bytes (128 bytes per 48 pixels). Counting the samples of a
//! line from 0, the even ones are chroma and the odd ones luma, so pixel `i` has its chroma word
//! at `2i` and its luma word at `2i + 1`; the luma and the chroma data streams of ST 291 are read
//! from those two halves.

use crate::st291::{WordScan, packet_words, scan_words};
use crate::{AncError, AncPacket, AncStream};

/// Widest line accepted (16K), so a hostile width cannot ask for a huge allocation.
pub const MAX_WIDTH: usize = 16_384;

/// Luma blanking level (10-bit) and chroma blanking level used for the fill of a built line.
const BLANK_Y: u16 = 0x040;
const BLANK_C: u16 = 0x200;

/// Why a line could not be read or built.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum V210Error {
    #[error("line width {0} is zero or larger than {MAX_WIDTH}")]
    Width(usize),
    #[error("v210 line of {got} bytes is shorter than the {need} bytes its width needs")]
    Short { got: usize, need: usize },
    #[error("a packet does not fit the line (stream {0:?})")]
    DoesNotFit(AncStream),
    #[error(transparent)]
    Packet(#[from] AncError),
}

/// Bytes of one v210 line of `width` pixels.
pub fn stride(width: usize) -> usize {
    width.div_ceil(48) * 128
}

fn check_width(width: usize) -> Result<(), V210Error> {
    if width == 0 || width > MAX_WIDTH { Err(V210Error::Width(width)) } else { Ok(()) }
}

/// The luma and chroma sample streams (10-bit, one word per pixel each) of a v210 line.
pub fn unpack_line(line: &[u8], width: usize) -> Result<(Vec<u16>, Vec<u16>), V210Error> {
    check_width(width)?;
    let need = stride(width);
    let line = line.get(..need).ok_or(V210Error::Short { got: line.len(), need })?;
    let sample = |k: usize| -> u16 {
        let w = line.get(k / 3 * 4..k / 3 * 4 + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        ((w >> (10 * (k % 3))) & 0x3FF) as u16
    };
    let luma = (0..width).map(|i| sample(2 * i + 1)).collect();
    let chroma = (0..width).map(|i| sample(2 * i)).collect();
    Ok((luma, chroma))
}

/// A v210 line from its luma and chroma streams (each `width` words; shorter streams are
/// filled with blanking, longer ones are cut).
pub fn pack_line(width: usize, luma: &[u16], chroma: &[u16]) -> Result<Vec<u8>, V210Error> {
    check_width(width)?;
    let mut line = vec![0u8; stride(width)];
    let samples = line.len() / 4 * 3;
    for k in 0..samples {
        let i = k / 2;
        let v = if i >= width {
            if k % 2 == 0 { BLANK_C } else { BLANK_Y }
        } else if k % 2 == 0 {
            chroma.get(i).copied().unwrap_or(BLANK_C)
        } else {
            luma.get(i).copied().unwrap_or(BLANK_Y)
        } & 0x3FF;
        let at = k / 3 * 4;
        if let Some(b) = line.get_mut(at..at + 4) {
            let w = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) | (u32::from(v) << (10 * (k % 3)));
            b.copy_from_slice(&w.to_le_bytes());
        }
    }
    Ok(line)
}

/// The packets of one v210 line, from the luma stream then the chroma stream. `line_number` is
/// copied into each packet's location.
pub fn scan_line(line: &[u8], width: usize, line_number: u16) -> Result<WordScan, V210Error> {
    let (luma, chroma) = unpack_line(line, width)?;
    let mut out = scan_words(&luma, line_number, AncStream::Luma);
    let c = scan_words(&chroma, line_number, AncStream::Chroma);
    out.packets.extend(c.packets);
    out.faults.extend(c.faults);
    Ok(out)
}

/// A blanking line of `width` pixels carrying `packets`: each in its stream, at its
/// `horizontal_offset` or after the previous packet of the stream when that is later.
pub fn build_line(width: usize, packets: &[AncPacket]) -> Result<Vec<u8>, V210Error> {
    check_width(width)?;
    let mut luma = vec![BLANK_Y; width];
    let mut chroma = vec![BLANK_C; width];
    let (mut next_y, mut next_c) = (0usize, 0usize);
    for p in packets {
        let (stream, next) = match p.location.stream {
            AncStream::Luma => (&mut luma, &mut next_y),
            AncStream::Chroma => (&mut chroma, &mut next_c),
        };
        let words = packet_words(p);
        let at = (*next).max(usize::from(p.location.horizontal_offset));
        let dest = stream.get_mut(at..at + words.len()).ok_or(V210Error::DoesNotFit(p.location.stream))?;
        dest.copy_from_slice(&words);
        *next = at + words.len();
    }
    pack_line(width, &luma, &chroma)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::AncLocation;

    fn packet(did: u8, stream: AncStream, offset: u16, data: &[u8]) -> AncPacket {
        AncPacket::new(did, 0x01, AncLocation { line: 0, horizontal_offset: offset, stream }, data.to_vec()).unwrap()
    }

    #[test]
    fn the_stride_is_128_bytes_per_48_pixels() {
        assert_eq!((stride(1), stride(48), stride(49), stride(1920), stride(3840)), (128, 128, 256, 5120, 10240));
    }

    /// The first word is Cb0 | Y0 << 10 | Cr0 << 20; the second Y1 | Cb1 << 10 | Y2 << 20.
    #[test]
    fn samples_sit_where_the_layout_says() {
        let luma: Vec<u16> = (0..6).map(|i| 0x100 + i).collect();
        let chroma: Vec<u16> = (0..6).map(|i| 0x200 + i).collect();
        let line = pack_line(6, &luma, &chroma).unwrap();
        let w0 = u32::from_le_bytes([line[0], line[1], line[2], line[3]]);
        let w1 = u32::from_le_bytes([line[4], line[5], line[6], line[7]]);
        // pixel i has chroma at 2i (Cb for even i, Cr for odd) and luma at 2i + 1
        assert_eq!(w0, 0x200 | (0x100 << 10) | (0x201 << 20)); // chroma(0), luma(0), chroma(1)
        assert_eq!(w1, 0x101 | (0x202 << 10) | (0x102 << 20)); // luma(1), chroma(2), luma(2)
    }

    #[test]
    fn a_line_round_trips_through_pack_and_unpack() {
        let luma: Vec<u16> = (0..100u16).map(|i| (i * 7) & 0x3FF).collect();
        let chroma: Vec<u16> = (0..100u16).map(|i| (i * 13 + 1) & 0x3FF).collect();
        let line = pack_line(100, &luma, &chroma).unwrap();
        assert_eq!(unpack_line(&line, 100).unwrap(), (luma, chroma));
    }

    #[test]
    fn packets_round_trip_through_a_line_in_both_streams() {
        let a = packet(0x61, AncStream::Luma, 4, &[0x96, 0x69, 1]);
        let b = packet(0x41, AncStream::Chroma, 0, &[1, 2, 3, 4, 5, 6, 7, 8]);
        let c = packet(0x45, AncStream::Luma, 0, &[]); // placed after `a`
        let line = build_line(1920, &[a.clone(), b.clone(), c.clone()]).unwrap();
        let s = scan_line(&line, 1920, 9).unwrap();
        assert!(s.faults.is_empty());
        assert_eq!(s.packets.len(), 3);
        let by_did = |d: u8| s.packets.iter().find(|p| p.did == d).unwrap();
        assert_eq!(by_did(0x61).payload(), a.payload());
        assert_eq!(by_did(0x61).location, AncLocation { line: 9, horizontal_offset: 4, stream: AncStream::Luma });
        assert_eq!(by_did(0x41).location.stream, AncStream::Chroma);
        assert_eq!(by_did(0x45).location.horizontal_offset, 4 + 10);
    }

    #[test]
    fn an_empty_line_has_no_packets_and_bad_sizes_are_errors() {
        let line = build_line(1280, &[]).unwrap();
        assert!(scan_line(&line, 1280, 0).unwrap().packets.is_empty());
        assert_eq!(build_line(0, &[]), Err(V210Error::Width(0)));
        assert_eq!(scan_line(&[0; 10], MAX_WIDTH + 1, 0).unwrap_err(), V210Error::Width(MAX_WIDTH + 1));
        assert_eq!(scan_line(&[0; 10], 1920, 0).unwrap_err(), V210Error::Short { got: 10, need: 5120 });
        let big = packet(0x61, AncStream::Luma, 0, &[0; 200]);
        assert_eq!(build_line(100, &[big]), Err(V210Error::DoesNotFit(AncStream::Luma)));
    }
}
