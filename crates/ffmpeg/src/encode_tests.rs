use super::*;

// The parameter sets a hardware encoder (NVENC) wrote for a 1280x720 HEVC Main stream: the coded
// size is 1280x736 and a conformance window crops it to 1280x720.
const VPS: &str = "40010c01ffff01600000030090000003000003005d9940c0000003004000000614";
const SPS: &str = "42010101600000030090000003000003005da00280802e1f1396654a421191bff0c05a8080808a0000030002000003003010";
const PPS: &str = "4401c1937c0cc9";

fn unhex(h: &str) -> Vec<u8> {
    (0..h.len()).step_by(2).filter_map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect()
}

fn annex_b(units: &[&[u8]]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, u) in units.iter().enumerate() {
        // both start code lengths, as encoders write them
        out.extend_from_slice(if i % 2 == 0 { &[0, 0, 0, 1] } else { &[0, 0, 1] });
        out.extend_from_slice(u);
    }
    out
}

#[test]
fn annex_b_splits_on_both_start_codes_and_drops_trailing_zeros() {
    let data = [0, 0, 0, 1, 0x67, 1, 2, 0, 0, 1, 0x68, 3, 0, 0, 0, 0, 1, 0x65, 9, 9, 0, 0];
    assert_eq!(annex_b_units(&data), vec![&[0x67, 1, 2][..], &[0x68, 3][..], &[0x65, 9, 9][..]]);
    assert!(annex_b_units(&[]).is_empty());
    assert!(annex_b_units(&[0, 0, 1]).is_empty());
    // no start code: nothing (an encoder never writes that)
    assert!(annex_b_units(&[0x65, 1, 2]).is_empty());
}

#[test]
fn h264_samples_are_length_prefixed_without_parameter_sets() {
    let sps = [0x67, 0x64, 0x00, 0x1f, 0xac];
    let pps = [0x68, 0xee, 0x3c, 0x80];
    let aud = [0x09, 0xf0];
    let sei = [0x06, 0x05, 0x01, 0x80];
    let idr = [0x65, 0x88, 0x84, 0x80];
    let packet = annex_b(&[&aud, &sps, &pps, &sei, &idr]);
    let sample = to_sample(Bitstream::H264, &packet).unwrap();
    let mut want = vec![0, 0, 0, 4];
    want.extend_from_slice(&sei);
    want.extend_from_slice(&[0, 0, 0, 4]);
    want.extend_from_slice(&idr);
    assert_eq!(sample, want);

    let mut p = ParameterSets::default();
    p.collect(Bitstream::H264, &packet);
    p.collect(Bitstream::H264, &packet);
    assert_eq!((p.sps.len(), p.pps.len()), (1, 1), "each parameter set once");
    let entry = p.sample_entry(Bitstream::H264, 640, 360).unwrap();
    let cfa4_isobmff::CodecConfig::Avc(c) = &entry.codec else { panic!("{entry:?}") };
    assert_eq!((c.profile, c.level, c.length_size), (0x64, 0x1f, 4));
    // the record reads back as written
    assert_eq!(AvcConfig::parse(&c.to_bytes()).unwrap().sps, vec![sps.to_vec()]);
}

#[test]
fn extradata_in_annex_b_or_as_a_record_gives_the_same_sets() {
    let sps = [0x67, 0x4d, 0x00, 0x28, 0xab];
    let pps = [0x68, 0xce, 0x38, 0x80];
    let from_annex_b = ParameterSets::from_extradata(Bitstream::H264, &annex_b(&[&sps, &pps])).unwrap();
    let record = AvcConfig::new(vec![sps.to_vec()], vec![pps.to_vec()], 4).to_bytes();
    let from_record = ParameterSets::from_extradata(Bitstream::H264, &record).unwrap();
    assert_eq!(from_annex_b, from_record);
    assert!(from_record.complete(Bitstream::H264));
    // no extradata: the sets come from the first keyframe
    let none = ParameterSets::from_extradata(Bitstream::H264, &[]).unwrap();
    assert!(!none.complete(Bitstream::H264));
    assert!(none.sample_entry(Bitstream::H264, 64, 48).is_err());
}

#[test]
fn the_hevc_record_is_the_sps_it_came_from() {
    let (vps, sps, pps) = (unhex(VPS), unhex(SPS), unhex(PPS));
    let packet = annex_b(&[&vps, &sps, &pps, &[0x26, 0x01, 0xaf, 0x80], &[0x46, 0x01, 0x50]]);
    let mut p = ParameterSets::default();
    p.collect(Bitstream::Hevc, &packet);
    assert!(p.complete(Bitstream::Hevc));
    let entry = p.sample_entry(Bitstream::Hevc, 1280, 720).unwrap();
    let cfa4_isobmff::CodecConfig::Hevc(c) = &entry.codec else { panic!("{entry:?}") };
    let rbsp = cfa4_bitstream::unescape_rbsp(&sps[2..]);
    // profile / tier / compatibility / constraint flags / level are the SPS's own bytes
    assert_eq!(&c.to_bytes()[1..13], &rbsp[1..13]);
    assert_eq!(HevcConfig::parse(&c.to_bytes()).unwrap(), *c);
    assert_eq!(c.arrays.iter().map(|a| a.nal_type).collect::<Vec<_>>(), vec![32, 33, 34]);
    // the sample keeps the slice and drops the parameter sets and the AUD (type 35)
    let sample = to_sample(Bitstream::Hevc, &packet).unwrap();
    assert_eq!(sample, [&[0, 0, 0, 4][..], &[0x26, 0x01, 0xaf, 0x80]].concat());
    // the size must match the export
    let e = p.sample_entry(Bitstream::Hevc, 1920, 1080).unwrap_err();
    assert!(e.contains("1280x720"), "{e}");
}

#[test]
fn av1_records_equal_the_own_encoders_and_samples_drop_temporal_delimiters() {
    let enc = cfa4_av1::encode::Encoder::new(cfa4_av1::encode::EncoderConfig::new(64, 48, 24, 1)).unwrap();
    let seq = enc.sequence_header_obu();
    let cfg = av1_config(&seq).unwrap();
    assert_eq!(cfg.to_bytes(), enc.av1c(), "the av1C CFA4's own AV1 encoder writes");
    let mut p = ParameterSets::default();
    let td = [0x12, 0x00];
    let packet = [&td[..], &seq].concat();
    p.collect(Bitstream::Av1, &packet);
    assert_eq!(p.sequence_header.as_deref(), Some(&seq[..]));
    assert_eq!(to_sample(Bitstream::Av1, &packet).unwrap(), seq);
    // from an av1C record or bare OBUs alike
    assert_eq!(ParameterSets::from_extradata(Bitstream::Av1, &enc.av1c()).unwrap(), p);
    assert_eq!(ParameterSets::from_extradata(Bitstream::Av1, &seq).unwrap(), p);
    assert!(p.sample_entry(Bitstream::Av1, 64, 48).is_ok());
    // a damaged packet is an error, not a panic
    assert!(to_sample(Bitstream::Av1, &[0x32, 0x7f, 1]).is_err());
}

#[test]
fn obus_without_size_fields_get_one() {
    let enc = cfa4_av1::encode::Encoder::new(cfa4_av1::encode::EncoderConfig::new(64, 48, 24, 1)).unwrap();
    let seq = enc.sequence_header_obu();
    let o = obus(&seq)[0];
    let bare = [&[o.bytes[0] & !0x02][..], o.payload].concat();
    assert_eq!(to_sample(Bitstream::Av1, &bare).unwrap(), seq);
    assert_eq!(av1_config(&bare).unwrap().config_obus, seq);
}

#[test]
fn hostile_packets_never_panic() {
    let mut seed = 0x1234_5678u32;
    for len in 0..300 {
        let data: Vec<u8> = (0..len)
            .map(|_| {
                seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (seed >> 16) as u8
            })
            .collect();
        for b in [Bitstream::H264, Bitstream::Hevc, Bitstream::Av1] {
            let _ = to_sample(b, &data);
            let mut p = ParameterSets::default();
            p.collect(b, &data);
            let _ = p.sample_entry(b, 64, 48);
            let _ = ParameterSets::from_extradata(b, &data);
        }
    }
}

#[test]
fn judges_in_order_and_names_the_runtime() {
    let s = judge(Vec::new(), Some("Radeon".into()), || Ok(()));
    assert!(s.problem.as_deref().unwrap_or_default().contains("--enable-amf"), "{s:?}");
    let s = judge(vec!["h264_amf"], None, || panic!("not tried without a GPU"));
    assert_eq!(s.problem.as_deref(), Some("no AMD GPU was found"));
    let s = judge(vec!["h264_amf"], Some("Radeon".into()), || Err("Unknown error occurred".into()));
    let why = s.problem.clone().unwrap_or_default();
    assert!(why.contains(crate::amf::RUNTIME) && why.contains("Unknown error occurred"), "{why}");
    let s = judge(vec!["h264_amf", "av1_amf"], Some("Radeon RX 7600".into()), || Ok(()));
    assert_eq!(s.summary(), "AMD AMF hardware encoding: ready on Radeon RX 7600 (h264_amf, av1_amf)");
}

#[test]
fn what_amf_declines_goes_to_the_software_encoder() {
    let ok = ExportSettings { format: Format::H264, hardware_encoding: HardwareEncoding::Auto, ..Default::default() };
    let rate = FrameRate::FPS_24;
    let c = config(Format::H264, 1280, 720, rate, &ok).unwrap();
    assert_eq!((c.bitstream, c.fps, c.keyint, c.bitrate_kbps), (Bitstream::H264, (24, 1), 48, ok.bitrate_kbps.max(100)));
    assert_eq!(config(Format::Av1, 1280, 720, rate, &ok).unwrap().bitstream, Bitstream::Av1);
    let declined = |s: &ExportSettings, w, h| config(Format::H264, w, h, rate, s).unwrap_err();
    assert!(config(Format::ProRes, 1280, 720, rate, &ok).is_err());
    assert!(declined(&ok, 641, 360).contains("even"));
    assert!(declined(&ok, 0, 360).contains("even"));
    assert!(declined(&ExportSettings { bitrate_mode: BitrateMode::Crf, ..ok.clone() }, 640, 360).contains("CRF"));
    assert!(declined(&ExportSettings { h264_pass: H264Pass::First, ..ok.clone() }, 640, 360).contains("two-pass"));
    assert!(declined(&ExportSettings { field_order: FieldOrder::UpperFirst, ..ok.clone() }, 640, 360).contains("interlaced"));
    assert!(declined(&ExportSettings { pixel_aspect: Some((4, 3)), ..ok.clone() }, 640, 360).contains("non-square"));
    // what only an FFmpeg option could set
    assert!(declined(&ExportSettings { bitrate_mode: BitrateMode::Cbr, ..ok.clone() }, 640, 360).contains("constant bitrate"));
    assert!(declined(&ExportSettings { h264_level: Some(41), ..ok.clone() }, 640, 360).contains("level"));
    assert!(declined(&ExportSettings { h264_profile: H264Profile::Baseline, ..ok.clone() }, 640, 360).contains("Baseline"));
    assert!(declined(&ExportSettings { h264_profile: H264Profile::Main, ..ok.clone() }, 640, 360).contains("Main"));
    assert!(declined(&ExportSettings { max_bitrate_kbps: Some(20_000), ..ok.clone() }, 640, 360).contains("maximum bitrate"));
    assert!(config(Format::Hevc, 640, 360, rate, &ExportSettings { max_bitrate_kbps: Some(20_000), ..ok.clone() }).is_err());
    // H.265 and AV1 have no H.264 level or profile
    assert!(config(Format::Hevc, 640, 360, rate, &ExportSettings { h264_level: Some(41), ..ok.clone() }).is_ok());
}

#[test]
fn hardware_encoding_off_never_opens_an_encoder() {
    let s = ExportSettings { format: Format::H264, ..Default::default() };
    assert_eq!(s.hardware_encoding, HardwareEncoding::Off, "E1: off by default");
    let before = cfa4_export::hw_encode_stats();
    assert!(factory(Format::H264, 640, 360, FrameRate::FPS_24, &s).is_none());
    assert_eq!(cfa4_export::hw_encode_stats(), before);
}

#[test]
fn the_summary_names_the_encoder_that_would_run_or_why_none() {
    use cfa4_export::{HwEncoderReport, hw_encoder_summary};
    let amf = |problem: Option<&str>| HwEncoderReport { name: "AMF".into(), formats: vec!["H.264".into(), "AV1".into()], problem: problem.map(Into::into) };
    let nvenc = HwEncoderReport { name: "NVENC".into(), formats: Vec::new(), problem: Some("no NVIDIA GPU".into()) };
    let s = hw_encoder_summary(&[nvenc.clone(), amf(None)]);
    assert!(s.contains("AMF (H.264, AV1)") && !s.contains("NVENC"), "{s}");
    let s = hw_encoder_summary(&[nvenc, amf(Some("no AMD GPU was found"))]);
    assert!(s.contains("NVENC: no NVIDIA GPU") && s.contains("AMF: no AMD GPU was found"), "{s}");
    assert!(hw_encoder_summary(&[]).contains("No hardware encoder"));
}

#[test]
fn the_routing_order_decides_whether_amf_may_encode() {
    let ids = |names: &[&str]| names.iter().map(|n| cfa4_route::BackendId::new(*n).unwrap()).collect::<Vec<_>>();
    assert!(amf_ahead_of_software(&ids(&["nvenc", "vaapi", "ffmpeg-amf", "software", "ffmpeg"])), "the shipped order");
    assert!(!amf_ahead_of_software(&ids(&["nvenc", "software", "ffmpeg-amf"])), "software first");
    assert!(!amf_ahead_of_software(&ids(&["nvenc", "software"])), "AMF left out");
    assert!(amf_ahead_of_software(&ids(&["ffmpeg-amf"])), "AMF alone");
    assert!(!amf_ahead_of_software(&[]));
    // the shipped table puts AMF ahead of software for all three export tasks
    let table = cfa4_route::Table::builtin().unwrap();
    for b in [Bitstream::H264, Bitstream::Hevc, Bitstream::Av1] {
        let task = cfa4_route::TaskId::new(route_task(b)).unwrap();
        assert!(amf_ahead_of_software(table.order(&task, cfa4_route::Family::CodecEncode)), "{b:?}");
    }
    // a user table that puts software first keeps AMF closed
    let user = cfa4_route::Table::parse("[compute.default]\ncodec_encode = [\"nvenc\", \"software\", \"ffmpeg-amf\"]\n").unwrap();
    let merged = table.merged(user);
    let task = cfa4_route::TaskId::new(route_task(Bitstream::H264)).unwrap();
    assert!(!amf_ahead_of_software(merged.order(&task, cfa4_route::Family::CodecEncode)));
    assert_eq!(ROUTE_ID, "ffmpeg-amf", "the id routing.toml names");
}
