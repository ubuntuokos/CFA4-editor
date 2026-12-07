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

#[test]
fn presentation_order_of_a_real_stream() {
    let Some(data) = fixture() else { return };
    let aus = annexb_access_units(&data);
    let order = cfa4_vvc::poc::presentation_order(&aus).expect("picture orders");
    assert_eq!(order.len(), 24);
    let mut sorted = order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, (0..24).collect::<Vec<_>>(), "a permutation");
    // VVenC codes hierarchical B pictures: the order differs from the decoding order
    assert_ne!(order, (0..24).collect::<Vec<_>>());
    // VVenC starts with an IDR at POC 7 whose seven RADL leading pictures (POC 0 to 6) are shown first
    let orders = cfa4_vvc::poc::picture_orders(&aus);
    assert!(orders.iter().all(Option::is_some));
    assert_eq!(orders[0].map(|o| (o.poc, o.starts_cvs)), Some((7, true)));
    assert_eq!(order.first(), Some(&3));
}
