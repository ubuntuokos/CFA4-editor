//! Tests of the MPEG-TS export profile (CFA4-SCE-001 P2a.1).

use crate::mpegts_profile::{MpegTsProfile, PROFILE_VERSION, ProfileError, TsMuxMode, TsOutput, TsSystem, TsTimestamps};
use cfa4_mpegts::{ServiceType, SiError, TsParams};

#[test]
fn json_round_trips() {
    let p = MpegTsProfile {
        output: TsOutput::M2ts192,
        mux: TsMuxMode::Cbr { mux_rate: 20_000_000 },
        system: TsSystem::SystemB,
        service_name: "Műsor".into(),
        service_id: 7,
        pcr_pid: Some(0x1FF),
        timestamps: TsTimestamps::Preserve,
        tables_version: 3,
        ..MpegTsProfile::default()
    };
    let json = p.to_json().unwrap();
    assert!(json.contains(r#""mux":{"mode":"cbr","muxRate":20000000}"#), "{json}");
    assert!(json.contains(r#""output":"m2ts192""#), "{json}");
    assert_eq!(MpegTsProfile::from_json(&json).unwrap(), p);
}

#[test]
fn old_and_new_profiles_load() {
    // an empty or version-less profile takes every default
    assert_eq!(MpegTsProfile::from_json("{}").unwrap(), MpegTsProfile::default());
    let partial = MpegTsProfile::from_json(r#"{"serviceName":"News","psiPeriodMs":200}"#).unwrap();
    assert_eq!(partial, MpegTsProfile { service_name: "News".into(), psi_period_ms: 200, ..MpegTsProfile::default() });
    // a field a later CFA4 adds is ignored
    let newer = MpegTsProfile::from_json(r#"{"version":1,"futureOption":true}"#).unwrap();
    assert_eq!(newer, MpegTsProfile::default());
    // a newer format version is refused by validation, not misread
    let v2 = MpegTsProfile::from_json(r#"{"version":2}"#).unwrap();
    assert_eq!(v2.validate(1), Err(ProfileError::UnknownVersion(2)));
    assert_eq!(MpegTsProfile { version: 0, ..MpegTsProfile::default() }.effective().version, PROFILE_VERSION);
}

#[test]
fn defaults_give_todays_muxer_parameters_with_an_sdt() {
    let p = MpegTsProfile::default();
    assert_eq!(p.validate(2), Ok(()));
    let params = p.to_params(2, true).unwrap();
    assert_eq!(params, TsParams { sdt: true, ..TsParams::default() });
    assert_eq!(p.to_params(1, false).unwrap().service_type, ServiceType::DigitalRadio);
    let atsc = MpegTsProfile { system: TsSystem::SystemB, ..MpegTsProfile::default() };
    assert!(!atsc.to_params(1, true).unwrap().sdt);
}

#[test]
fn ids_and_pids_reach_the_muxer_parameters() {
    let p = MpegTsProfile {
        service_id: 0x22,
        transport_stream_id: 0x33,
        original_network_id: 0x44,
        pmt_pid: 0x0500,
        first_es_pid: 0x0600,
        pcr_pid: Some(0x0700),
        service_provider: "Prov".into(),
        tables_version: 9,
        ..MpegTsProfile::default()
    };
    let t = p.to_params(3, true).unwrap();
    assert_eq!((t.program_number, t.transport_stream_id, t.original_network_id), (0x22, 0x33, 0x44));
    assert_eq!((t.pmt_pid, t.first_es_pid, t.pcr_pid), (0x0500, 0x0600, Some(0x0700)));
    assert_eq!((t.service_provider.as_str(), t.tables_version), ("Prov", 9));
}

#[test]
fn out_of_range_values_are_refused() {
    let d = MpegTsProfile::default;
    let field = |p: MpegTsProfile| match p.validate(1) {
        Err(ProfileError::OutOfRange { field, .. }) => field,
        other => panic!("{other:?}"),
    };
    assert_eq!(field(MpegTsProfile { pcr_period_ms: 19, ..d() }), "pcrPeriodMs");
    assert_eq!(field(MpegTsProfile { pcr_period_ms: 101, ..d() }), "pcrPeriodMs");
    assert_eq!(field(MpegTsProfile { psi_period_ms: 501, ..d() }), "psiPeriodMs");
    assert_eq!(field(MpegTsProfile { sdt_period_ms: 2001, ..d() }), "sdtPeriodMs");
    assert_eq!(field(MpegTsProfile { mux: TsMuxMode::Cbr { mux_rate: 999_999 }, ..d() }), "muxRate");
    assert_eq!(field(MpegTsProfile { mux: TsMuxMode::Cbr { mux_rate: 200_000_001 }, ..d() }), "muxRate");
    assert_eq!(MpegTsProfile { mux: TsMuxMode::Cbr { mux_rate: 200_000_000 }, ..d() }.validate(1), Ok(()));
    assert_eq!(MpegTsProfile { service_id: 0, ..d() }.validate(1), Err(ProfileError::Params(SiError::ProgramNumberZero)));
    assert!(matches!(MpegTsProfile { pmt_pid: 0x11, ..d() }.validate(1), Err(ProfileError::Params(SiError::PidOutOfRange { .. }))));
    assert!(matches!(MpegTsProfile { pmt_pid: 0x100, ..d() }.validate(1), Err(ProfileError::Params(SiError::PidCollision { .. }))));
    // the message names the field and the range
    let msg = MpegTsProfile { pcr_period_ms: 5, ..d() }.validate(1).unwrap_err().to_string();
    assert_eq!(msg, "pcrPeriodMs is 5; allowed: 20-100");
}

/// 30 pictures of 8 KB (Annex B, access unit delimiter first) at 25 fps from `first` (90 kHz).
fn write_h264(m: &mut cfa4_mpegts::Muxer<Vec<u8>>, first: i64) -> cfa4_mpegts::MuxResult<()> {
    for k in 0..30i64 {
        let mut au = vec![0, 0, 0, 1, 0x09, 0xF0, 0, 0, 1, if k % 10 == 0 { 0x65 } else { 0x41 }];
        au.extend((0..8000).map(|i| (i % 200) as u8 + 1));
        m.write(0, &au, first + k * 3600, None, k % 10 == 0)?;
    }
    Ok(())
}

fn packets_of(data: &[u8], size: usize) -> Vec<(u16, bool)> {
    data.chunks(size).map(|c| (u16::from(c[size - 187] & 0x1F) << 8 | u16::from(c[size - 186]), c[size - 187] & 0x40 != 0)).collect()
}

#[test]
fn the_profile_reaches_the_muxer() {
    let h264 = [cfa4_mpegts::MuxCodec::H264];
    // default: DVB with an SDT, 188-byte packets, no null packets
    let mut m = MpegTsProfile::default().muxer(Vec::new(), &h264, 8_000_000).unwrap();
    write_h264(&mut m, 0).unwrap();
    let data = m.finish().unwrap();
    let p = packets_of(&data, 188);
    assert!(p.iter().any(|&(pid, _)| pid == 0x11) && !p.iter().any(|&(pid, _)| pid == 0x1FFF));
    // ATSC: no SDT; M2TS packets; the PMT PID of the profile
    let atsc = MpegTsProfile { system: TsSystem::SystemB, output: TsOutput::M2ts192, pmt_pid: 0x0200, ..MpegTsProfile::default() };
    let mut m = atsc.muxer(Vec::new(), &h264, 8_000_000).unwrap();
    write_h264(&mut m, 0).unwrap();
    let data = m.finish().unwrap();
    let p = packets_of(&data, 192);
    assert!(!p.iter().any(|&(pid, _)| pid == 0x11) && p.iter().any(|&(pid, _)| pid == 0x200));
    // CBR: null packets, the rate by the arrival times (the profile's, not the peak rate)
    let cbr = MpegTsProfile { mux: TsMuxMode::Cbr { mux_rate: 12_000_000 }, output: TsOutput::M2ts192, ..MpegTsProfile::default() };
    let mut m = cbr.muxer(Vec::new(), &h264, 1).unwrap();
    write_h264(&mut m, 0).unwrap();
    let data = m.finish().unwrap();
    let p = packets_of(&data, 192);
    assert!(p.iter().any(|&(pid, _)| pid == 0x1FFF));
    let ats = |i: usize| f64::from(u32::from_be_bytes([data[i * 192], data[i * 192 + 1], data[i * 192 + 2], data[i * 192 + 3]]));
    let rate = ((p.len() - 1) * 192 * 8) as f64 / ((ats(p.len() - 1) - ats(0)) / 27e6);
    assert!((rate - 12e6).abs() / 12e6 < 0.005, "{rate}");
    // kept timestamps: the demuxer reads the source's PTS back
    let keep = MpegTsProfile { timestamps: TsTimestamps::Preserve, ..MpegTsProfile::default() };
    let mut m = keep.muxer(Vec::new(), &h264, 8_000_000).unwrap();
    write_h264(&mut m, 450_000).unwrap();
    let data = m.finish().unwrap();
    let f = cfa4_mpegts::open(&data).unwrap();
    assert_eq!(f.streams[0].units[0].pts, Some(450_000));
    assert_eq!(f.streams[0].units[29].pts, Some(450_000 + 29 * 3600));
    // an invalid profile and an impossible stream list stay errors
    assert!(matches!(MpegTsProfile { pcr_period_ms: 5, ..MpegTsProfile::default() }.muxer(Vec::new(), &h264, 1_000_000), Err(ProfileError::OutOfRange { .. })));
    assert!(MpegTsProfile::default().muxer(Vec::new(), &[], 1_000_000).is_err());
    // a 100 ms PCR period and a 25 ms table period are kept as asked
    let slow = MpegTsProfile { pcr_period_ms: 100, psi_period_ms: 25, output: TsOutput::M2ts192, ..MpegTsProfile::default() };
    let mut m = slow.muxer(Vec::new(), &h264, 4_000_000).unwrap();
    write_h264(&mut m, 0).unwrap();
    let data = m.finish().unwrap();
    let t: Vec<f64> =
        data.chunks(192).filter(|c| c[5] & 0x1F == 0 && c[6] == 0).map(|c| f64::from(u32::from_be_bytes([c[0], c[1], c[2], c[3]])) / 27_000.0).collect();
    assert!(t.windows(2).all(|w| w[1] - w[0] <= 25.0 + 3.0), "{:?}", t.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max));
}

#[test]
fn ffprobe_reads_the_profile_service_from_the_file() {
    let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("mpegts profile service") else { return };
    let profile = MpegTsProfile {
        service_name: "Reel 7".into(),
        service_provider: "CFA4 Archive".into(),
        mux: TsMuxMode::Cbr { mux_rate: 10_000_000 },
        ..MpegTsProfile::default()
    };
    let mut m = profile.muxer(Vec::new(), &[cfa4_mpegts::MuxCodec::H264], 1).unwrap();
    write_h264(&mut m, 0).unwrap();
    let data = m.finish().unwrap();
    let path = std::env::temp_dir().join(format!("cfa4-profile-{}.ts", std::process::id()));
    std::fs::write(&path, &data).unwrap();
    let out = std::process::Command::new(ffprobe).args(["-v", "error", "-show_programs", "-of", "json"]).arg(&path).output().unwrap();
    let _ = std::fs::remove_file(&path);
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"service_name\": \"Reel 7\"") && json.contains("\"service_provider\": \"CFA4 Archive\""), "{json}");
}

#[test]
fn garbage_json_never_panics() {
    let inputs = [
        "",
        "null",
        "[]",
        r#"{"version":-1}"#,
        r#"{"pmtPid":70000}"#,
        r#"{"mux":{"mode":"cbr"}}"#,
        r#"{"mux":{"mode":"xyz","muxRate":1}}"#,
        r#"{"output":"ts204"}"#,
        r#"{"serviceName":7}"#,
        r#"{"tablesVersion":255}"#,
        "{\"serviceName\":\"\\u0000\"}",
    ];
    for s in inputs {
        if let Ok(p) = MpegTsProfile::from_json(s) {
            let _ = p.validate(1);
            let _ = p.to_params(1, true);
        }
    }
    assert!(MpegTsProfile::from_json(r#"{"tablesVersion":255}"#).unwrap().validate(1).is_err());
    assert!(MpegTsProfile::from_json("{\"serviceName\":\"\\u0000\"}").unwrap().validate(1).is_err());
}
