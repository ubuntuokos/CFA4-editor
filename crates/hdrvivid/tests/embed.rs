//! Carriage tests: SEI NAL units, AVS extension scanning, `cuvv`, descriptor strings.

use cfa4_hdrvivid::embed::*;
use cfa4_hdrvivid::*;

fn sample(oriented: u16) -> T35Payload {
    let body = Body {
        minimum_maxrgb_pq: 0,
        average_maxrgb_pq: 1000,
        variance_maxrgb_pq: 20,
        maximum_maxrgb_pq: 4095,
        tone_mapping: Some(vec![ToneParams {
            targeted_system_display_maximum_luminance_pq: 2080,
            base: Some(BaseParams { m_p: 0, m_m: 0, m_a: 0, m_b: 0, m_n: 0, k1: 0, k2: 0, k3: 1, delta_mode: 0, delta: 0 }),
            splines: None,
        }]),
        color_saturation_gains: Some(vec![128]),
    };
    T35Payload { terminal_provide_code: 4, terminal_provide_oriented_code: oriented, metadata: Dynamic { system_start_code: 1, body: Some(body) } }
}

#[test]
fn sei_nal_round_trip_in_every_codec() {
    for codec in [SeiCodec::H264, SeiCodec::Hevc, SeiCodec::Vvc] {
        let p = sample(0x0005);
        let nal = dynamic_sei_nal(codec, &p).unwrap();
        assert_eq!(dynamic_from_sei_nal(codec, &nal).unwrap(), vec![p]);
    }
}

#[test]
fn sei_nal_headers_are_the_prefix_sei_types() {
    let p = sample(5);
    assert_eq!(dynamic_sei_nal(SeiCodec::H264, &p).unwrap()[0], 0x06);
    assert_eq!(dynamic_sei_nal(SeiCodec::Hevc, &p).unwrap()[..2], [0x4E, 0x01]);
    assert_eq!(dynamic_sei_nal(SeiCodec::Vvc, &p).unwrap()[..2], [0x00, 0xB9]);
}

#[test]
fn sei_message_layout() {
    // payloadType 4, payloadSize, country 0x26, 0x0004, 0x0005, system_start_code ...
    let nal = dynamic_sei_nal(SeiCodec::Hevc, &sample(5)).unwrap();
    assert_eq!(nal[2], 4);
    assert_eq!(nal[4..9], [0x26, 0x00, 0x04, 0x00, 0x05]);
    assert_eq!(nal[9], 0x01);
    assert_eq!(*nal.last().unwrap(), 0x80);
}

#[test]
fn other_t35_providers_and_other_nals_are_left_alone() {
    // An HDR10+ style payload (country 0xB5) and a LCEVC-like one are not ours.
    let other = write_sei_rbsp(&[SeiMessage { payload_type: 4, payload: vec![0xB5, 0x00, 0x3C, 0x00, 0x01] }]);
    let mut nal = vec![0x4E, 0x01];
    nal.extend(other);
    assert!(dynamic_from_sei_nal(SeiCodec::Hevc, &nal).unwrap().is_empty());
    // wrong NAL type (HEVC slice 0x02 << 1)
    assert!(dynamic_from_sei_nal(SeiCodec::Hevc, &[0x02, 0x01, 1, 2, 3]).unwrap().is_empty());
    // truncated SEI message
    assert!(dynamic_from_sei_nal(SeiCodec::H264, &[0x06, 0x04, 0x20, 0x26]).is_err());
}

#[test]
fn several_versions_in_one_sei_nal() {
    let a = sample(5);
    let b = sample(8);
    let rbsp = write_sei_rbsp(&[
        SeiMessage { payload_type: 4, payload: t35_sei_payload(&a).unwrap() },
        SeiMessage { payload_type: 4, payload: t35_sei_payload(&b).unwrap() },
    ]);
    let mut nal = vec![0x06];
    nal.extend(cfa4_bitstream::escape_rbsp(&rbsp));
    let got = dynamic_from_sei_nal(SeiCodec::H264, &nal).unwrap();
    assert_eq!(got.iter().map(|p| p.version()).collect::<Vec<_>>(), vec![Some(1), Some(4)]);
}

#[test]
fn long_sei_sizes_use_ff_bytes() {
    let m = SeiMessage { payload_type: 300, payload: vec![7; 600] };
    let r = write_sei_rbsp(std::slice::from_ref(&m));
    assert_eq!(r[..4], [0xFF, 45, 0xFF, 0xFF]);
    assert_eq!(parse_sei_rbsp(&r).unwrap(), vec![m]);
}

#[test]
fn static_sei_round_trip() {
    let m = StaticMetadata {
        display_primaries: [[13250, 34500], [7500, 3000], [34000, 16000]],
        white_point: [15635, 16450],
        max_display_mastering_luminance: 1000,
        min_display_mastering_luminance: 50,
        max_content_light_level: 4000,
        max_picture_average_light_level: 400,
    };
    let (a, b) = static_to_sei(&m);
    assert_eq!((a.payload_type, a.payload.len(), b.payload_type, b.payload.len()), (137, 24, 144, 4));
    assert_eq!(a.payload[16..20], 10_000_000u32.to_be_bytes());
    assert_eq!(static_from_sei(&a.payload, &b.payload).unwrap(), m);
    assert!(static_from_sei(&a.payload[..23], &b.payload).is_err());
}

#[test]
fn avs_extension_scanning_skips_neighbours() {
    let e = AvsDynamicExtension { terminal_provide_code: 4, terminal_provide_oriented_code: 5, metadata: sample(5).metadata };
    let mut data = vec![0, 0, 1, 0xB5, 0x70, 1, 2, 3]; // picture display extension (id 0111) of a neighbour
    data.extend(avs_extension_bytes(&e).unwrap());
    data.extend([0, 0, 1, 0xB5, 0x40, 9, 9]); // copyright extension
    data.extend([0, 0, 1, 0xB5, 0x55, 0x26, 0, 4]); // truncated HDR Vivid extension: skipped
    data.extend([0, 0, 1, 0x00, 0xFF]); // slice start code
    assert_eq!(avs_find_dynamic_extensions(&data), vec![e]);
}

#[test]
fn cuvv_box_and_descriptors() {
    let b = cuvv_box(0x0009).unwrap();
    assert_eq!(b.len(), 30);
    assert_eq!(b[..8], [0, 0, 0, 30, b'c', b'u', b'v', b'v']);
    assert_eq!(b[8..14], [0x00, 0x09, 0x00, 0x04, 0x00, 0x08]); // versions 4 and 1: highest is 4 = 0x0008
    assert_eq!(parse_cuvv_box(&b).unwrap(), 9);
    assert_eq!(cuvv_box(0x0001).unwrap()[12..14], [0x00, 0x05]);
    assert!(cuvv_box(0).is_err() && cuvv_box(0x10).is_err());
    assert!(parse_cuvv_box(&b[..20]).is_err());
    assert_eq!(supplemental_codecs(0b1101).unwrap(), "cuvv.1101");
    assert_eq!(parse_supplemental_codecs("cuvv.1101").unwrap(), 0b1101);
    assert_eq!(version_map_bit(4), Some(8));
    for bad in ["cuvv.", "cuvv.0", "cuvv.12", "hvc1.1101", "cuvv.10101"] {
        assert!(parse_supplemental_codecs(bad).is_err(), "{bad}");
    }
}
