//! Parsing a real VVenC stream (`target/fixtures/vvc/testsrc-330x202-24f-ip8.266`, made by
//! `scripts/dev/vvc-decoder.py fixtures`); SKIPPED when the fixture is missing.

use cfa4_vvc::{NalHeader, NalType, Sps, annexb_access_units, detect_annexb};

fn fixture() -> Option<Vec<u8>> {
    std::fs::read(cfa4_testkit::workspace_root().join("target/fixtures/vvc/testsrc-330x202-24f-ip8.266")).ok()
}

#[test]
fn real_stream_is_detected_and_split() {
    let Some(data) = fixture() else {
        eprintln!("SKIPPED: vvc fixture missing (scripts/dev/vvc-decoder.py fixtures)");
        return;
    };
    assert!(detect_annexb(&data));
    let aus = annexb_access_units(&data);
    assert_eq!(aus.len(), 24);
    let sps_nal = aus[0].nals.iter().find(|n| NalHeader::parse(n).is_ok_and(|h| h.nal_type == NalType::Sps)).expect("SPS in the first access unit");
    let sps = Sps::parse(sps_nal).unwrap();
    assert_eq!((sps.width, sps.height, sps.bit_depth), (336, 208, 10));
    assert_eq!(sps.cropped_size(), Some((330, 202)));
    // intra period 8: random access points every 8 pictures, the first is one
    let ras: Vec<usize> = aus.iter().enumerate().filter(|(_, a)| a.is_random_access()).map(|(i, _)| i).collect();
    assert_eq!(ras.first(), Some(&0));
    assert!(ras.len() >= 3, "{ras:?}");
}

#[test]
fn other_codecs_are_not_detected() {
    // an H.264 style start: SPS (0x67) then IDR (0x65)
    let avc = [0, 0, 0, 1, 0x67, 0x42, 0, 0x1e, 0xda, 0, 0, 0, 1, 0x65, 0x88, 0x84];
    assert!(!detect_annexb(&avc));
    // HEVC VPS/SPS/PPS/IDR headers
    let hevc = [0, 0, 0, 1, 0x40, 0x01, 0x0c, 0, 0, 0, 1, 0x42, 0x01, 0x01, 0, 0, 0, 1, 0x26, 0x01, 0xaf];
    assert!(!detect_annexb(&hevc));
    assert!(!detect_annexb(&[]));
}
