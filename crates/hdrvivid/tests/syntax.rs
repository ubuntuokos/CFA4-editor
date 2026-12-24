//! Tests against bit strings derived by hand from the syntax tables of T/UWA 005.1-2022 (Tables 9, 10)
//! and T/UWA 005.2-1-2026 (Tables 3, 4, 5), plus hostile inputs and round trips.

use cfa4_hdrvivid::*;
use proptest::prelude::*;

/// Bytes of a bit string (spaces ignored), zero padded to a byte boundary.
fn bits(s: &str) -> Vec<u8> {
    let b: Vec<u8> = s.bytes().filter(|c| *c == b'0' || *c == b'1').map(|c| c - b'0').collect();
    b.chunks(8).map(|c| (0..8).fold(0u8, |a, i| (a << 1) | c.get(i).copied().unwrap_or(0))).collect()
}

fn bin(v: u32, n: u32) -> String {
    format!("{:0width$b}", v, width = n as usize)
}

#[test]
fn t35_statistical_mode_by_hand() {
    // system_start_code 0x01; min 0xABC, avg 0x123, var 0, max 0xFFF; tone_mapping flag 0; saturation flag 0; zero stuffing.
    let s = format!("00000001 {} {} {} {} 0 0", bin(0xABC, 12), bin(0x123, 12), bin(0, 12), bin(0xFFF, 12));
    let d = Dynamic::parse(&bits(&s), Framing::T35).unwrap();
    let b = d.body.as_ref().unwrap();
    assert_eq!((b.minimum_maxrgb_pq, b.average_maxrgb_pq, b.variance_maxrgb_pq, b.maximum_maxrgb_pq), (0xABC, 0x123, 0, 0xFFF));
    assert!(b.tone_mapping.is_none() && b.color_saturation_gains.is_none());
    assert_eq!(d.write(Framing::T35).unwrap(), bits(&s));
}

#[test]
fn t35_curve_mode_by_hand() {
    // tone mapping: 2 sets. Set 0: target 2080 (SDR), base flag 1 with all fields, 3Spline flag 1 with 1 interval of mode 0.
    // Set 1: target 0x500, no base, no spline. Saturation: 2 gains.
    let s = format!(
        "00000011 {a} {b} {c} {d} 1 1 \
         {t0} 1 {mp} {mm} {ma} {mb} {mn} 01 01 0010 110 {delta} \
         1 0 00 {mbyte} {th} {d1} {d2} {st} \
         {t1} 0 0 \
         1 010 {g0} {g1}",
        a = bin(1, 12),
        b = bin(2, 12),
        c = bin(3, 12),
        d = bin(4, 12),
        t0 = bin(2080, 12),
        mp = bin(16383, 14),
        mm = bin(63, 6),
        ma = bin(1023, 10),
        mb = bin(512, 10),
        mn = bin(10, 6),
        delta = bin(127, 7),
        mbyte = bin(0b1010_1011, 8),
        th = bin(4095, 12),
        d1 = bin(1023, 10),
        d2 = bin(0, 10),
        st = bin(255, 8),
        t1 = bin(0x500, 12),
        g0 = bin(128, 8),
        g1 = bin(7, 8),
    );
    let d = Dynamic::parse(&bits(&s), Framing::T35).unwrap();
    let b = d.body.as_ref().unwrap();
    let sets = b.tone_mapping.as_ref().unwrap();
    assert_eq!(sets.len(), 2);
    assert!(sets[0].is_sdr() && !sets[1].is_sdr());
    let q = sets[0].base.unwrap();
    assert_eq!((q.m_p, q.m_m, q.m_a, q.m_b, q.m_n, q.k1, q.k2, q.k3, q.delta_mode, q.delta), (16383, 63, 1023, 512, 10, 1, 1, 2, 6, 127));
    assert!((q.m_p_value() - 10.0).abs() < 1e-12 && (q.m_m_value() - 6.3).abs() < 1e-12);
    assert!((q.delta_value() + 1.0).abs() < 1e-12, "mode 6 negates the delta");
    let sp = sets[0].splines.as_ref().unwrap();
    assert_eq!(sp.len(), 1);
    assert_eq!((sp[0].th_mode, sp[0].th_mb, sp[0].th, sp[0].th_delta1, sp[0].th_delta2, sp[0].strength), (0, Some(0b1010_1011), 4095, 1023, 0, 255));
    let (mb, off) = sp[0].th_mb_and_offset().unwrap();
    assert!((mb - f64::from(0b101010u8) / 63.0).abs() < 1e-12 && (off - 3.0 * 0.1 / 3.0).abs() < 1e-12);
    assert!((sp[0].strength_value() - 1.0).abs() < 1e-12);
    assert!(sets[1].base.is_none() && sets[1].splines.is_none());
    assert_eq!(b.color_saturation_gains.as_deref(), Some(&[128u8, 7][..]));
    assert_eq!(d.write(Framing::T35).unwrap(), bits(&s));
}

#[test]
fn avs_statistical_mode_by_hand() {
    // 005.2-1 Table 5: header bytes, then marker bits after each 12-bit statistic, final stuffing one then zeros.
    let s = format!(
        "01010101 00100110 0000000000000100 0000000000000101 00000001 {} 1 {} 1 {} 1 {} 1 0 0 1",
        bin(0xABC, 12),
        bin(0x123, 12),
        bin(0, 12),
        bin(0xFFF, 12)
    );
    let e = AvsDynamicExtension::parse(&bits(&s)).unwrap();
    assert_eq!((e.terminal_provide_code, e.terminal_provide_oriented_code, e.version()), (4, 5, Some(1)));
    assert_eq!(e.metadata.body.as_ref().unwrap().maximum_maxrgb_pq, 0xFFF);
    assert_eq!(e.write().unwrap(), bits(&s));
}

#[test]
fn avs_marker_bit_zero_is_refused() {
    let s = format!("01010101 00100110 0000000000000100 0000000000000101 00000001 {} 0 {} 1 {} 1 {} 1 0 0 1", bin(1, 12), bin(1, 12), bin(1, 12), bin(1, 12));
    assert_eq!(AvsDynamicExtension::parse(&bits(&s)), Err(Error::Marker));
}

#[test]
fn static_metadata_by_hand() {
    // Table 9: id 1010, 12 x (u(16) + marker), 16 reserved zero bits = 28 bytes.
    let vals = [34000u32, 16000, 13250, 34500, 7500, 3000, 15635, 16450, 1000, 50, 4000, 400];
    let mut s = String::from("1010");
    for v in vals {
        s.push_str(&format!("{} 1 ", bin(v, 16)));
    }
    s.push_str(&"0".repeat(16));
    let m = StaticMetadata::parse_avs(&bits(&s)).unwrap();
    assert_eq!(m.display_primaries, [[34000, 16000], [13250, 34500], [7500, 3000]]);
    assert_eq!(m.white_point, [15635, 16450]);
    assert_eq!(
        (m.max_display_mastering_luminance, m.min_display_mastering_luminance, m.max_content_light_level, m.max_picture_average_light_level),
        (1000, 50, 4000, 400)
    );
    assert!(m.validate().is_empty());
    assert_eq!(m.write_avs(), bits(&s));
    assert_eq!(bits(&s).len(), 28);
}

#[test]
fn static_metadata_validation_reports_range_errors() {
    let m = StaticMetadata { display_primaries: [[50_001, 0]; 3], max_display_mastering_luminance: 999, ..Default::default() };
    assert!(m.validate().len() >= 4);
}

#[test]
fn unknown_system_start_code_has_no_body() {
    let d = Dynamic::parse(&[0x42, 0xFF, 0xFF], Framing::T35).unwrap();
    assert_eq!(d, Dynamic { system_start_code: 0x42, body: None });
    // 0x02 has a body in the T.35 framing but not in the AVS framing.
    assert!(Dynamic::parse(&[0x02, 0, 0, 0, 0, 0, 0, 0], Framing::T35).unwrap().body.is_some());
    assert!(Dynamic::parse(&[0x02, 0, 0, 0, 0, 0, 0, 0], Framing::Avs).unwrap().body.is_none());
}

#[test]
fn wrong_identifiers_and_truncation() {
    assert!(matches!(AvsDynamicExtension::parse(&[0x54, 0x26]), Err(Error::Identifier(_))));
    assert!(matches!(AvsDynamicExtension::parse(&[0x55, 0x27, 0, 4, 0, 5, 1]), Err(Error::Identifier(_))));
    assert_eq!(AvsDynamicExtension::parse(&[0x55, 0x26, 0, 4]), Err(Error::Eof));
    assert_eq!(T35Payload::parse(&[0, 4, 0]), Err(Error::Eof));
    assert_eq!(Dynamic::parse(&[], Framing::T35), Err(Error::Eof));
    assert_eq!(Dynamic::parse(&[1, 0, 0], Framing::T35), Err(Error::Eof));
    assert!(matches!(StaticMetadata::parse_avs(&[0xB0; 28]), Err(Error::Identifier(_))));
    assert_eq!(StaticMetadata::parse_avs(&[0xA0; 2]), Err(Error::Eof));
}

#[test]
fn writer_refuses_values_that_do_not_fit() {
    let d = Dynamic { system_start_code: 1, body: Some(Body { minimum_maxrgb_pq: 4096, ..Default::default() }) };
    assert!(matches!(d.write(Framing::T35), Err(Error::Width { .. })));
    let d = Dynamic { system_start_code: 9, body: Some(Body::default()) };
    assert!(matches!(d.write(Framing::Avs), Err(Error::Invalid(_))));
}

#[test]
fn zero_run_rule() {
    assert!(has_long_zero_run(&[0, 0, 0, 1]));
    assert!(has_long_zero_run(&[0, 0, 0x01 >> 1 << 1]));
    assert!(!has_long_zero_run(&[0, 0, 0x04]));
    assert!(!has_long_zero_run(&[0, 0, 0x08]));
}

prop_compose! {
    fn base()(m_p in 0u16..1<<14, m_m in 0u8..64, m_a in 0u16..1024, m_b in 0u16..1024, m_n in 0u8..64, k1 in 0u8..4, k2 in 0u8..4, k3 in 0u8..16, delta_mode in 0u8..8, delta in 0u8..128) -> BaseParams {
        BaseParams { m_p, m_m, m_a, m_b, m_n, k1, k2, k3, delta_mode, delta }
    }
}
prop_compose! {
    fn spline()(th_mode in 0u8..4, mb in any::<u8>(), th in 0u16..4096, th_delta1 in 0u16..1024, th_delta2 in 0u16..1024, strength in any::<u8>()) -> Spline {
        Spline { th_mode, th_mb: if th_mode == 0 || th_mode == 2 { Some(mb) } else { None }, th, th_delta1, th_delta2, strength }
    }
}
prop_compose! {
    fn tone()(t in 0u16..4096, b in proptest::option::of(base()), s in proptest::option::of(proptest::collection::vec(spline(), 1..=2))) -> ToneParams {
        ToneParams { targeted_system_display_maximum_luminance_pq: t, base: b, splines: s }
    }
}
prop_compose! {
    fn body()(a in 0u16..4096, b in 0u16..4096, c in 0u16..4096, d in 0u16..4096,
              tm in proptest::option::of(proptest::collection::vec(tone(), 1..=2)),
              sat in proptest::option::of(proptest::collection::vec(any::<u8>(), 0..=7))) -> Body {
        Body { minimum_maxrgb_pq: a, average_maxrgb_pq: b, variance_maxrgb_pq: c, maximum_maxrgb_pq: d, tone_mapping: tm, color_saturation_gains: sat }
    }
}

proptest! {
    #[test]
    fn t35_round_trip(code in 1u8..=7, b in body()) {
        let d = Dynamic { system_start_code: code, body: Some(b) };
        let bytes = d.write(Framing::T35).unwrap();
        prop_assert_eq!(Dynamic::parse(&bytes, Framing::T35).unwrap(), d);
    }

    #[test]
    fn avs_round_trip(b in body(), oriented in 5u16..=8) {
        let e = AvsDynamicExtension { terminal_provide_code: 4, terminal_provide_oriented_code: oriented, metadata: Dynamic { system_start_code: 1, body: Some(b) } };
        // The writer refuses only the (here impossible) long zero runs, never anything else.
        let bytes = e.write().unwrap();
        prop_assert!(!has_long_zero_run(&bytes));
        prop_assert_eq!(AvsDynamicExtension::parse(&bytes).unwrap(), e);
    }

    #[test]
    fn hostile_bytes_never_panic(data in proptest::collection::vec(any::<u8>(), 0..200)) {
        let _ = Dynamic::parse(&data, Framing::T35);
        let _ = Dynamic::parse(&data, Framing::Avs);
        let _ = T35Payload::parse(&data);
        let _ = AvsDynamicExtension::parse(&data);
        let _ = StaticMetadata::parse_avs(&data);
        let _ = has_long_zero_run(&data);
    }

    #[test]
    fn parse_then_write_is_stable(data in proptest::collection::vec(any::<u8>(), 0..64)) {
        // Whatever parses must write back to something that parses to the same value.
        if let Some(w) = Dynamic::parse(&data, Framing::T35).ok().and_then(|d| d.write(Framing::T35).ok().map(|w| (d, w))) {
            prop_assert_eq!(Dynamic::parse(&w.1, Framing::T35).unwrap(), w.0);
        }
    }
}
