//! AFD and Bar Data: every code round trips, the Annex B examples, the geometry, hostile input.

use cfa4_afd::{Afd, AfdCode, AfdError, BarData, Rect, VideoFormat, active_image};

fn afd(code: u8, wide: bool) -> Afd {
    Afd::new(AfdCode::new(code).expect("4-bit code"), wide)
}

#[test]
fn every_code_and_aspect_bit_round_trips() {
    for code in 0..16u8 {
        for wide in [false, true] {
            let a = afd(code, wide);
            assert_eq!(Afd::from_byte(a.to_byte()), Ok(a));
        }
    }
    assert_eq!(afd(0b1000, true).to_byte(), 0b0100_0100);
    assert_eq!(afd(0b0100, false).to_byte(), 0b0010_0000);
}

#[test]
fn reserved_information_bits_and_codes() {
    for byte in 0..=255u8 {
        let r = Afd::from_byte(byte);
        assert_eq!(r.is_err(), byte & 0b1000_0011 != 0, "byte {byte:#04x}");
    }
    assert!(AfdCode::new(16).is_err());
    let reserved: Vec<u8> = (0..16).filter(|c| AfdCode::new(*c).is_ok_and(AfdCode::is_reserved)).collect();
    assert_eq!(reserved, [1, 5, 6, 7, 12]);
    for c in &reserved {
        assert!(afd(*c, true).format().is_none() && afd(*c, false).format().is_none());
    }
    for c in (0..16u8).filter(|c| !reserved.contains(c)) {
        assert!(afd(c, true).format().is_some() && afd(c, false).format().is_some(), "code {c}");
    }
}

#[test]
fn duplicate_codes_have_one_preferred_form_with_the_same_picture() {
    for (from, to, wide) in [(0b0010, 0b1000, true), (0b0011, 0b1011, true), (0b1001, 0b1000, false)] {
        let a = afd(from, wide);
        assert_eq!(a.preferred(), afd(to, wide));
        assert_eq!(a.format(), a.preferred().format());
    }
    assert_eq!(afd(0b0010, false).preferred(), afd(0b0010, false));
}

#[test]
fn annex_b_progressive_example() {
    // 2.4:1 image in 1280 x 720p: bars of 93 and 94 lines, lines 118 and 652.
    let bars = VideoFormat::P720.letterbox_bars(93, 94).expect("bars");
    assert_eq!(bars, BarData::TopBottom { top_end: 118, bottom_start: 652 });
    assert_eq!(bars.to_bytes(), Ok([0xc0, 0xc0, 0x76, 0xc2, 0x8c]));
    let img = active_image(afd(0b0100, true), bars, VideoFormat::P720).expect("image");
    assert_eq!(img.rect, Rect { x0: 0, y0: 93, x1: 1280, y1: 720 - 94 });
    assert_eq!(img.rect.height(), 533);
    assert!(img.exact);
}

#[test]
fn annex_b_interlaced_example_and_table_b2() {
    let bars = VideoFormat::I1080.letterbox_bars(140, 140).expect("bars");
    assert_eq!(bars, BarData::TopBottom { top_end: 653, bottom_start: 491 });
    assert_eq!(bars.to_bytes(), Ok([0xc0, 0xc2, 0x8d, 0xc1, 0xeb]));
    // Table B.2: bar height -> line number, for the top bar end and the bottom bar start.
    for (h, line) in [(0, 583), (1, 21), (2, 584), (3, 22), (137, 89), (138, 652), (140, 653), (142, 654), (143, 92)] {
        let Ok(BarData::TopBottom { top_end, .. }) = VideoFormat::I1080.letterbox_bars(h, 0) else { panic!("top {h}") };
        assert_eq!(i64::from(top_end), line, "top bar height {h}");
    }
    for (h, line) in [(0, 561), (1, 1123), (2, 560), (3, 1122), (5, 1121), (6, 558), (140, 491), (142, 490), (143, 1052)] {
        let Ok(BarData::TopBottom { bottom_start, .. }) = VideoFormat::I1080.letterbox_bars(0, h) else { panic!("bottom {h}") };
        assert_eq!(i64::from(bottom_start), line, "bottom bar height {h}");
    }
    let img = active_image(afd(0b0100, true), bars, VideoFormat::I1080).expect("image");
    assert_eq!((img.rect.y0, img.rect.y1), (140, 940));
}

#[test]
fn bars_round_trip_through_the_lines_of_every_format() {
    use VideoFormat::*;
    for v in [I480, P480, I576, P576, P720, I1080, P1080] {
        for (t, b) in [(0, 0), (1, 0), (0, 1), (7, 9), (60, 61), (100, 101)] {
            let bars = v.letterbox_bars(t, b).expect("bars");
            let img = active_image(afd(0b0100, true), bars, v).expect("image");
            assert_eq!((img.rect.y0, v.height() - img.rect.y1), (t, b), "{v:?} {t} {b}");
        }
    }
}

#[test]
fn pillarbox_bars_describe_a_narrow_image_with_code_0000() {
    let bars = VideoFormat::P1080.pillarbox_bars(240, 240).expect("bars");
    let img = active_image(afd(0, true), bars, VideoFormat::P1080).expect("image");
    assert_eq!(img.rect, Rect { x0: 240, y0: 0, x1: 1680, y1: 1080 });
    assert!(img.exact);
}

#[test]
fn bar_data_bytes_round_trip_and_reject_bad_flags() {
    for b in [BarData::None, BarData::TopBottom { top_end: 0, bottom_start: 0x3fff }, BarData::LeftRight { left_end: 719, right_start: 1 }] {
        assert_eq!(BarData::from_bytes(&b.to_bytes().expect("bytes")), Ok(b));
    }
    assert_eq!(BarData::TopBottom { top_end: 0x4000, bottom_start: 0 }.to_bytes(), Err(AfdError::BarValue(0x4000)));
    // Flag nibbles other than none, top+bottom, left+right.
    for flags in [0b1000, 0b0100, 0b1010, 0b0101, 0b1111, 0b1110, 0b0001, 0b0010, 0b1001, 0b0110, 0b0111, 0b1011, 0b1101] {
        assert!(BarData::from_bytes(&[flags << 4, 0xc0, 1, 0xc0, 2]).is_err(), "flags {flags:04b}");
    }
    // No marker bits.
    assert_eq!(BarData::from_bytes(&[0xc0, 0x00, 1, 0xc0, 2]), Err(AfdError::BarMarker(1)));
    // ATSC A/53 sets the low nibble of the flags byte; no flags ignore the values.
    assert_eq!(BarData::from_bytes(&[0x0f, 0xff, 0xff, 0x12, 0x34]), Ok(BarData::None));
    assert_eq!(BarData::from_bytes(&[0xcf, 0xc0, 5, 0xc0, 9]), Ok(BarData::TopBottom { top_end: 5, bottom_start: 9 }));
    assert!(BarData::from_bytes(&[0xc3, 0xc0, 5, 0xc0, 9]).is_err());
}

#[test]
fn placements_in_both_coded_frames() {
    let p = VideoFormat::P1080;
    let img = |c, wide| active_image(afd(c, wide), BarData::None, p).expect("image");
    // 4:3 pillarbox in a 16:9 frame: 1440 wide, centred.
    assert_eq!(img(0b1001, true).rect, Rect { x0: 240, y0: 0, x1: 1680, y1: 1080 });
    // 14:9 pillarbox: 1680 wide.
    assert_eq!(img(0b1011, true).rect, Rect { x0: 120, y0: 0, x1: 1800, y1: 1080 });
    // Full frame.
    assert_eq!(img(0b1000, true).rect, Rect { x0: 0, y0: 0, x1: 1920, y1: 1080 });
    // 16:9 letterbox in a 4:3 frame (720 x 576): 405 lines, at the top and centred.
    let sd = |c| active_image(afd(c, false), BarData::None, VideoFormat::P576).expect("image").rect;
    assert_eq!(sd(0b0010), Rect { x0: 0, y0: 0, x1: 720, y1: 405 });
    assert_eq!(sd(0b1010), Rect { x0: 0, y0: 85, x1: 720, y1: 490 });
    // Alternative 14:9 centre of a 16:9 image in a 16:9 frame: 1680 wide, centred.
    let alt = active_image(afd(0b1110, true), BarData::None, p).expect("image");
    assert_eq!(alt.alt_centre, Some(Rect { x0: 120, y0: 0, x1: 1800, y1: 1080 }));
    // Protected.
    assert!(img(0b1010, true).all_protected);
}

#[test]
fn unknown_extent_gives_the_whole_frame_and_says_so() {
    for (code, wide) in [(0b0000, true), (0b0100, false), (0b0001, true), (0b1100, false)] {
        let i = active_image(afd(code, wide), BarData::None, VideoFormat::I576).expect("image");
        assert!(!i.exact);
        assert_eq!(i.rect, Rect { x0: 0, y0: 0, x1: 720, y1: 576 });
    }
}

#[test]
fn hostile_bars_are_errors_not_panics() {
    let v = VideoFormat::I1080;
    for (t, b) in [(1000, 1000), (1080, 0), (0, 1080), (u32::MAX, 1), (1, u32::MAX)] {
        assert!(v.letterbox_bars(t, b).is_err(), "{t} {b}");
    }
    assert!(v.pillarbox_bars(u32::MAX, 1).is_err());
    assert!(v.pillarbox_bars(0, 100).is_err());
    assert!(v.pillarbox_bars(1000, 920).is_err());
    let f = afd(0b0100, true);
    for bars in [
        BarData::TopBottom { top_end: 0, bottom_start: 0 },
        BarData::TopBottom { top_end: 0x3fff, bottom_start: 0x3fff },
        BarData::TopBottom { top_end: 700, bottom_start: 600 },
        BarData::TopBottom { top_end: 561, bottom_start: 21 },
        BarData::LeftRight { left_end: 0x3fff, right_start: 0 },
        BarData::LeftRight { left_end: 1000, right_start: 900 },
    ] {
        assert!(active_image(f, bars, v).is_err(), "{bars:?}");
    }
    // Every byte pattern of the flags byte and of the first value decodes to a result.
    for flags in 0..=255u8 {
        for hi in [0u8, 0x3f, 0x40, 0xc0, 0xff] {
            let _ = BarData::from_bytes(&[flags, hi, 0xff, hi, 0x00]);
        }
    }
}
