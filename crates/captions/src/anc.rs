//! Closed captions from ancillary data packets (CFA4-DECKLINK-001 F3.3): the SMPTE ST 334-2
//! caption distribution packets (DID 61h, SDID 01h) of a capture become a [`Document`] (the
//! caption track of the project) and an MCC side file. The packet's ST 291 word form is the
//! business of `cfa4-anc`; here the 8-bit user data words are the CDP.

use cfa4_anc::AncPacket;
use cfa4_time::{FrameRate, frames_to_fields};

use crate::Document;
use crate::mcc::{cc_triplets, compress, decode_cdps};

/// DID of an ST 334 caption distribution packet (ST 334-1 Table 1, type 2, SDID 01h).
pub const DID: u8 = 0x61;
/// SDID of a caption distribution packet.
pub const SDID: u8 = 0x01;

/// The CDP of an ancillary packet, when it is a caption distribution packet (DID 61h, SDID 01h,
/// user data that starts with the CDP identifier 96h 69h).
pub fn cdp(p: &AncPacket) -> Option<&[u8]> {
    (p.did == DID && p.sdid == SDID && p.payload().starts_with(&[0x96, 0x69])).then(|| p.payload())
}

/// The caption document of a run of packets: `frames` gives each packet's frame of `rate`.
/// Packets that are not CDPs are ignored; CDPs that do not parse are counted in a warning.
pub fn document<'a>(frames: impl IntoIterator<Item = (i64, &'a AncPacket)>, rate: FrameRate) -> Document {
    decode_cdps(frames.into_iter().filter_map(|(f, p)| cdp(p).map(|c| (f, c.to_vec()))), rate)
}

/// The MCC text of a run of packets (one line per frame that carries a CDP, in the order given):
/// the CDPs are written as they are, so the side file keeps what the source sent (608 and 708,
/// time code and service information included). `None` when `rate` has no MCC `Time Code Rate`
/// (MCC files are 24, 25, 29.97, 50 and 59.94 Hz) or no packet is a CDP.
pub fn mcc<'a>(frames: impl IntoIterator<Item = (i64, &'a AncPacket)>, rate: FrameRate, drop_frame: bool) -> Option<String> {
    let label = match rate {
        FrameRate::FPS_29_97 => {
            if drop_frame {
                "30DF"
            } else {
                "30"
            }
        }
        FrameRate::FPS_59_94 => {
            if drop_frame {
                "60DF"
            } else {
                "60"
            }
        }
        FrameRate::FPS_24 => "24",
        FrameRate::FPS_25 => "25",
        FrameRate::FPS_50 => "50",
        _ => return None,
    };
    let drop_frame = drop_frame && matches!(rate, FrameRate::FPS_29_97 | FrameRate::FPS_59_94);
    let mut lines = String::new();
    for (frame, p) in frames {
        let Some(c) = cdp(p) else { continue };
        if cc_triplets(c).is_none() {
            continue;
        }
        let mut line = vec![p.did, p.sdid, u8::try_from(c.len()).ok()?];
        line.extend_from_slice(c);
        // the ST 291 checksum byte, as the MCC files of MacCaption carry it
        let sum: u32 = line.iter().map(|&b| u32::from(b)).sum();
        line.push((sum & 0xff) as u8);
        let (_, h, m, s, f) = frames_to_fields(frame, rate, drop_frame);
        let sep = if drop_frame { ';' } else { ':' };
        lines.push_str(&format!("{h:02}:{m:02}:{s:02}{sep}{f:02}\t{}\n", compress(&line)));
    }
    if lines.is_empty() {
        return None;
    }
    Some(format!(
        "File Format=MacCaption_MCC V1.0\n\n// Closed captions recorded by CFA4: SMPTE ST 334-2 caption distribution packets as received\n\nCreation Program=CFA4\nTime Code Rate={label}\n\n{lines}"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcc::{FrameData, RATE, build_cdp_at};
    use cfa4_anc::AncLocation;

    fn packet(bytes: &[u8]) -> AncPacket {
        AncPacket::new(DID, SDID, AncLocation { line: 9, ..Default::default() }, bytes.to_vec()).unwrap()
    }

    /// A caption as the CDPs of the MCC writer send it (pop-on 608 and 708), as ancillary packets.
    fn packets_of(doc: &Document) -> Vec<(i64, AncPacket)> {
        let text = crate::mcc::write(doc, false);
        text.lines()
            .filter(|l| !l.starts_with("//") && !l.contains('=') && l.contains('\t'))
            .map(|l| {
                let (tc, data) = l.split_once('\t').unwrap();
                let p: Vec<i64> = tc.split([':', ';']).map(|x| x.parse().unwrap()).collect();
                let frame = ((p[0] * 60 + p[1]) * 60 + p[2]) * 30 + p[3];
                let bytes = crate::mcc::expand(data).unwrap();
                // 61 01 count cdp checksum → the user data words are the CDP
                (frame, packet(&bytes[3..bytes.len() - 1]))
            })
            .collect()
    }

    fn doc() -> Document {
        use cfa4_time::{TICKS_PER_SECOND, Tick};
        Document {
            cues: vec![
                crate::Cue { start: Tick(TICKS_PER_SECOND), end: Tick(3 * TICKS_PER_SECOND), text: "Hello ANC".into(), ..Default::default() },
                crate::Cue { start: Tick(4 * TICKS_PER_SECOND), end: Tick(6 * TICKS_PER_SECOND), text: "Second line".into(), ..Default::default() },
            ],
            ..Default::default()
        }
    }

    #[test]
    fn packets_become_the_same_captions_as_the_mcc_file() {
        let original = doc();
        let packets = packets_of(&original);
        assert!(packets.len() > 5);
        let got = document(packets.iter().map(|(f, p)| (*f, p)), RATE);
        let want = crate::mcc::parse(&crate::mcc::write(&original, false)).unwrap();
        assert_eq!(got.cues.len(), want.cues.len());
        for (g, w) in got.cues.iter().zip(&want.cues) {
            assert_eq!((&g.text, g.start, g.end), (&w.text, w.start, w.end));
        }
        assert_eq!(got.cues[0].text, "Hello ANC");
    }

    #[test]
    fn the_mcc_side_file_reads_back_as_the_same_captions() {
        let packets = packets_of(&doc());
        let text = mcc(packets.iter().map(|(f, p)| (*f, p)), RATE, false).unwrap();
        let back = crate::mcc::parse(&text).unwrap();
        let direct = document(packets.iter().map(|(f, p)| (*f, p)), RATE);
        assert_eq!(back.cues.len(), direct.cues.len());
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
        for (b, d) in back.cues.iter().zip(&direct.cues) {
            assert_eq!((&b.text, b.start, b.end), (&d.text, d.start, d.end));
        }
        // CDPs are kept byte for byte
        let first = text.lines().find(|l| l.contains('\t')).unwrap().split_once('\t').unwrap().1;
        assert_eq!(crate::mcc::expand(first).unwrap()[3..packets[0].1.payload().len() + 3], *packets[0].1.payload());
    }

    #[test]
    fn other_packets_and_unsupported_rates_give_nothing() {
        let other = AncPacket::new(0x41, 0x05, AncLocation::default(), vec![0x96, 0x69, 1]).unwrap();
        assert!(document([(0, &other)], RATE).cues.is_empty());
        assert_eq!(mcc([(0, &other)], RATE, false), None);
        let cdp = build_cdp_at(RATE, 0, &[(0x14, 0x2c)], &[]).unwrap();
        let p = packet(&cdp[3..cdp.len() - 1]);
        assert!(mcc([(0, &p)], RATE, true).unwrap().contains("Time Code Rate=30DF"));
        assert_eq!(mcc([(0, &p)], FrameRate::FPS_23_976, false), None);
        let _ = FrameData::default();
    }

    #[test]
    fn hostile_payloads_are_ignored_not_panics() {
        for n in 0..=255usize {
            let mut data = vec![0x96, 0x69];
            data.resize(n.max(2), 0xFF);
            let p = packet(&data);
            let _ = document([(0, &p)], RATE);
            let _ = mcc([(0, &p)], RATE, false);
        }
        let cut = packet(&[0x96, 0x69, 200, 0x4f, 0x43]);
        assert!(document([(0, &cut)], RATE).cues.is_empty());
    }
}
