//! Tests of the transport stream parameters, periods, constant rate and timestamp mode of the
//! muxer (CFA4-SCE-001 P2a.2).

use super::tests::{ac3_frame, adts_frame, mpeg2_frame};
use super::*;
use crate::si::{NULL_PID, SDT_PID};
use crate::ts::crc32_mpeg;

const FRAME: i64 = 3600;

/// One transport packet of a written stream.
#[derive(Clone)]
struct Pk {
    pid: u16,
    start: bool,
    cc: u8,
    /// Position of the packet in the file, in packets.
    at: usize,
    pcr: Option<i64>,
    /// The payload (after the adaptation field).
    payload: Vec<u8>,
    /// The BDAV arrival time, if any.
    ats: Option<u32>,
}

fn packets(data: &[u8], size: usize) -> Vec<Pk> {
    let skip = size - 188;
    assert_eq!(data.len() % size, 0, "whole packets");
    data.chunks(size)
        .enumerate()
        .map(|(at, c)| {
            let ats = (skip == 4).then(|| u32::from_be_bytes([c[0], c[1], c[2], c[3]]));
            let p = &c[skip..];
            assert_eq!(p[0], 0x47, "sync at packet {at}");
            let pid = u16::from(p[1] & 0x1F) << 8 | u16::from(p[2]);
            let (mut pcr, mut off) = (None, 4);
            if p[3] & 0x20 != 0 {
                let l = usize::from(p[4]);
                if l >= 7 && p[5] & 0x10 != 0 {
                    let b = &p[6..12];
                    let base = i64::from(b[0]) << 25 | i64::from(b[1]) << 17 | i64::from(b[2]) << 9 | i64::from(b[3]) << 1 | i64::from(b[4] >> 7);
                    pcr = Some(base * 300 + (i64::from(b[4] & 1) << 8 | i64::from(b[5])));
                }
                off = 5 + l;
            }
            let payload = if p[3] & 0x10 != 0 { p[off.min(188)..].to_vec() } else { Vec::new() };
            Pk { pid, start: p[1] & 0x40 != 0, cc: p[3] & 15, at, pcr, payload, ats }
        })
        .collect()
}

/// Video (I every fifth picture) and AAC, as `mux_tests::ts` writes them.
fn stream(m: &mut Muxer<Vec<u8>>, pics: u16, first: i64) -> MuxResult<()> {
    let mut a = 0i64;
    for k in 0..pics {
        let key = k % 5 == 0;
        let p = mpeg2_frame(if key { 1 } else { 2 }, k % 5, false, if key { 12_000 } else { 3000 });
        let t = first + i64::from(k) * FRAME;
        m.write(0, &p, t, None, key)?;
        if k % 4 == 3 || k + 1 == pics {
            let end = first + (i64::from(k) + 1) * FRAME;
            while first - 1920 + a * 1920 < end {
                m.write(1, &adts_frame(a as u8), first - 1920 + a * 1920, None, true)?;
                a += 1;
            }
        }
    }
    Ok(())
}

const CODECS: [MuxCodec; 2] = [MuxCodec::Mpeg2Video, MuxCodec::AacAdts];

fn build(format: MuxFormat, rate: u64, params: &TsParams, timing: TsTiming, pics: u16, first: i64) -> MuxResult<Vec<u8>> {
    let mut m = Muxer::with_params(Vec::new(), format, &CODECS, rate, params)?;
    m.set_ts_timing(timing)?;
    stream(&mut m, pics, first)?;
    m.finish()
}

/// The time (ms) of a packet: its BDAV arrival time, which follows the clock.
fn ms(p: &Pk) -> f64 {
    f64::from(p.ats.unwrap()) / 27_000.0
}

#[test]
fn with_default_params_the_bytes_are_those_of_new() {
    for format in [MuxFormat::Ts, MuxFormat::M2ts] {
        let codecs = [MuxCodec::Mpeg2Video, MuxCodec::AacAdts, MuxCodec::Ac3];
        let run = |m: Muxer<Vec<u8>>| {
            let mut m = m;
            let mut a = 0i64;
            for k in 0..30i64 {
                let key = k % 5 == 0;
                m.write(0, &mpeg2_frame(if key { 1 } else { 2 }, (k % 5) as u16, false, 2000 + 700 * k as usize), k * FRAME, None, key).unwrap();
                while a * 1920 < (k + 1) * FRAME {
                    m.write(1, &adts_frame(a as u8), a * 1920, None, true).unwrap();
                    m.write(2, &ac3_frame(a as u8), a * 2880, None, true).unwrap();
                    a += 1;
                }
            }
            m.finish().unwrap()
        };
        let old = run(Muxer::new(Vec::new(), format, &codecs, 15_000_000).unwrap());
        let new = run(Muxer::with_params(Vec::new(), format, &codecs, 15_000_000, &TsParams::default()).unwrap());
        assert!(old == new, "{format:?}: with_params(default) differs from new");
        // the default timing is what new writes, too
        let mut m = Muxer::with_params(Vec::new(), format, &codecs, 15_000_000, &TsParams::default()).unwrap();
        m.set_ts_timing(TsTiming::default()).unwrap();
        assert!(run(m) == old, "{format:?}: default timing differs");
    }
}

#[test]
fn identifiers_pids_and_version_reach_the_tables() {
    let params = TsParams { transport_stream_id: 0x1234, program_number: 7, pmt_pid: 0x0200, first_es_pid: 0x0300, tables_version: 5, ..TsParams::default() };
    let data = build(MuxFormat::Ts, 10_000_000, &params, TsTiming::default(), 12, 0).unwrap();
    let pk = packets(&data, 188);
    let pat = pk.iter().find(|p| p.pid == 0).unwrap();
    // pointer 0, table 0, length, tsid, version 5 current, section 0 / 0, program 7 → PMT 0x200
    assert_eq!(pat.payload[1], 0x00);
    assert_eq!(&pat.payload[4..6], &[0x12, 0x34]);
    assert_eq!(pat.payload[6], 0xC1 | 5 << 1);
    assert_eq!(&pat.payload[9..13], &[0x00, 0x07, 0xE2, 0x00]);
    let pmt = pk.iter().find(|p| p.pid == 0x200).unwrap();
    assert_eq!(&pmt.payload[4..6], &[0x00, 0x07]);
    assert_eq!(pmt.payload[6], 0xC1 | 5 << 1);
    // the PCR rides on the first video stream, PID 0x300; the audio is 0x301
    assert_eq!(&pmt.payload[9..11], &[0xE3, 0x00]);
    assert!(pk.iter().any(|p| p.pid == 0x300) && pk.iter().any(|p| p.pid == 0x301));
    assert!(!pk.iter().any(|p| p.pid == 0x100 || p.pid == 0x1000));
    // the CRC of both sections is right
    for p in [pat, pmt] {
        let len = usize::from(p.payload[2] & 0x0F) << 8 | usize::from(p.payload[3]);
        assert_eq!(crc32_mpeg(&p.payload[1..4 + len]), 0);
    }
    // the demuxer reads it back
    let f = open(&data).unwrap();
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    assert_eq!(f.streams.len(), 2);
}

#[test]
fn a_dedicated_pcr_pid_carries_only_the_pcr() {
    let params = TsParams { pcr_pid: Some(0x0150), ..TsParams::default() };
    let data = build(MuxFormat::M2ts, 10_000_000, &params, TsTiming::default(), 20, 0).unwrap();
    let pk = packets(&data, 192);
    let on_pcr: Vec<&Pk> = pk.iter().filter(|p| p.pid == 0x150).collect();
    assert!(on_pcr.len() > 10);
    assert!(on_pcr.iter().all(|p| p.pcr.is_some() && p.payload.is_empty() && p.cc == 0));
    let t: Vec<f64> = on_pcr.iter().map(|p| ms(p)).collect();
    let worst = t.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
    assert!(worst <= 40.0 + 2.0, "PCR every {worst} ms at most");
    assert!(open(&data).unwrap().warnings.is_empty());
}

#[test]
fn the_sdt_comes_at_its_period_with_its_own_counter() {
    let params = TsParams { sdt: true, service_name: "Ünit One".into(), service_provider: "Archive".into(), ..TsParams::default() };
    for (period, format, size) in [(1000, MuxFormat::M2ts, 192), (200, MuxFormat::M2ts, 192)] {
        let timing = TsTiming { sdt_period_ms: period, exact_periods: true, ..TsTiming::default() };
        let data = build(format, 8_000_000, &params, timing, 100, 0).unwrap();
        let pk = packets(&data, size);
        let sdt: Vec<&Pk> = pk.iter().filter(|p| p.pid == SDT_PID).collect();
        assert!(sdt.len() >= 3, "{} SDTs", sdt.len());
        // one packet each: consecutive counters, a good CRC, the written names
        for (k, p) in sdt.iter().enumerate() {
            assert!(p.start);
            assert_eq!(usize::from(p.cc), k % 16);
            let len = usize::from(p.payload[2] & 0x0F) << 8 | usize::from(p.payload[3]);
            assert_eq!(p.payload[1], 0x42);
            assert_eq!(crc32_mpeg(&p.payload[1..4 + len]), 0, "CRC of SDT {k}");
        }
        assert!(sdt[0].payload.windows(7).any(|w| w == b"Archive"));
        // the first SDT is at the start; later ones at least every period (a few packets of slack)
        let t: Vec<f64> = sdt.iter().map(|p| ms(p)).collect();
        assert!(t[0] < 5.0, "first SDT at {} ms", t[0]);
        let worst = t.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        assert!(worst <= f64::from(period) + 3.0, "SDT every {worst} ms, asked {period}");
        // the other tables keep their counters apart
        let pats: Vec<&Pk> = pk.iter().filter(|p| p.pid == 0).collect();
        for w in pats.windows(2) {
            assert_eq!((w[0].cc + 1) & 15, w[1].cc);
        }
    }
    // without `sdt` there is none
    let data = build(MuxFormat::Ts, 8_000_000, &TsParams::default(), TsTiming::default(), 30, 0).unwrap();
    assert!(!packets(&data, 188).iter().any(|p| p.pid == SDT_PID));
}

#[test]
fn ffprobe_reads_the_service_back_from_the_whole_file() {
    let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("mpegts service name") else { return };
    let params = TsParams { sdt: true, service_name: "Reel 7".into(), service_provider: "CFA4 Archive".into(), ..TsParams::default() };
    let data = build(MuxFormat::Ts, 8_000_000, &params, TsTiming::default(), 60, 0).unwrap();
    let path = std::env::temp_dir().join(format!("cfa4-mpegts-sdt-{}.ts", std::process::id()));
    std::fs::write(&path, &data).unwrap();
    let out = std::process::Command::new(ffprobe).args(["-v", "error", "-show_programs", "-of", "json"]).arg(&path).output().unwrap();
    let _ = std::fs::remove_file(&path);
    let json = String::from_utf8_lossy(&out.stdout);
    assert!(json.contains("\"service_name\": \"Reel 7\""), "{json} {}", String::from_utf8_lossy(&out.stderr));
    assert!(json.contains("\"service_provider\": \"CFA4 Archive\""), "{json}");
}

#[test]
fn the_tables_and_the_pcr_keep_their_periods() {
    for (psi, pcr) in [(100u32, 40u32), (25, 20), (500, 100)] {
        let timing = TsTiming { psi_period_ms: psi, pcr_period_ms: pcr, exact_periods: true, ..TsTiming::default() };
        let data = build(MuxFormat::M2ts, 6_000_000, &TsParams::default(), timing, 100, 0).unwrap();
        let pk = packets(&data, 192);
        // 192 bytes at 6 Mbit/s: 0.256 ms a packet
        let slack = 4.0;
        let pats: Vec<f64> = pk.iter().filter(|p| p.pid == 0).map(ms).collect();
        let worst = pats.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        assert!(worst <= f64::from(psi) + slack, "PAT every {worst} ms, asked {psi}");
        // the PCR PID (the video's, 0x100)
        let pcrs: Vec<f64> = pk.iter().filter(|p| p.pid == 0x100 && p.pcr.is_some()).map(ms).collect();
        let worst = pcrs.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        assert!(worst <= f64::from(pcr) + slack, "PCR every {worst} ms, asked {pcr}");
        // PCRs increase and match the arrival times
        let vals: Vec<i64> = pk.iter().filter_map(|p| p.pcr).collect();
        assert!(vals.windows(2).all(|w| w[0] <= w[1]));
        // the demuxer is content
        assert!(open(&data).unwrap().warnings.is_empty());
    }
}

#[test]
fn bad_timing_and_parameters_are_errors() {
    let mut m = Muxer::new(Vec::new(), MuxFormat::Ts, &CODECS, 8_000_000).unwrap();
    for t in [
        TsTiming { pcr_period_ms: 0, ..TsTiming::default() },
        TsTiming { pcr_period_ms: 101, ..TsTiming::default() },
        TsTiming { psi_period_ms: 0, ..TsTiming::default() },
        TsTiming { sdt_period_ms: 10_001, ..TsTiming::default() },
    ] {
        assert!(m.set_ts_timing(t).is_err(), "{t:?}");
    }
    // not once data is queued
    m.write(0, &mpeg2_frame(1, 0, false, 500), 0, None, true).unwrap();
    assert!(m.set_ts_timing(TsTiming::default()).is_err());
    // a program stream takes neither
    assert!(Muxer::with_params(Vec::new(), MuxFormat::Ps, &[MuxCodec::Mpeg2Video], 8_000_000, &TsParams::default()).is_err());
    assert!(Muxer::new(Vec::new(), MuxFormat::Ps, &[MuxCodec::Mpeg2Video], 8_000_000).unwrap().set_ts_timing(TsTiming::default()).is_err());
    // parameters that do not fit the streams
    for p in [
        TsParams { pmt_pid: 0x100, ..TsParams::default() },
        TsParams { program_number: 0, ..TsParams::default() },
        TsParams { tables_version: 32, ..TsParams::default() },
        TsParams { first_es_pid: 0x1FFA, ..TsParams::default() },
    ] {
        assert!(Muxer::with_params(Vec::new(), MuxFormat::Ts, &CODECS, 8_000_000, &p).is_err(), "{p:?}");
    }
    assert!(m.set_language(0, "ENG").is_err());
    assert!(m.set_language(0, "en").is_err());
    assert!(m.set_language(9, "eng").is_err());
}

#[test]
fn language_and_hevc_descriptors_are_in_the_pmt() {
    let mut m = Muxer::with_params(Vec::new(), MuxFormat::Ts, &[MuxCodec::H264, MuxCodec::AacAdts], 8_000_000, &TsParams::default()).unwrap();
    m.set_language(1, "hun").unwrap();
    m.write(0, &[0, 0, 0, 1, 0x09, 0xF0, 0, 0, 1, 0x65, 1, 2, 3], 0, None, true).unwrap();
    m.write(1, &adts_frame(0), 0, None, true).unwrap();
    let data = m.finish().unwrap();
    let pk = packets(&data, 188);
    let pmt = pk.iter().find(|p| p.pid == 0x1000).unwrap();
    // the audio entry ends with ES_info of the language descriptor, 6 bytes
    assert!(pmt.payload.windows(8).any(|w| w == [0x0A, 4, b'h', b'u', b'n', 0, 0xFA, 0x7C] || w[..6] == [0x0A, 4, b'h', b'u', b'n', 0]));
    // an HEVC stream gets its registration with the parameters, none through `new`
    let hevc = |with: bool| {
        let c = [MuxCodec::Hevc];
        let mut m = if with {
            Muxer::with_params(Vec::new(), MuxFormat::Ts, &c, 8_000_000, &TsParams::default())
        } else {
            Muxer::new(Vec::new(), MuxFormat::Ts, &c, 8_000_000)
        }
        .unwrap();
        m.write(0, &[0, 0, 0, 1, 0x46, 1, 0x50, 0, 0, 1, 0x26, 1, 2, 3], 0, None, true).unwrap();
        packets(&m.finish().unwrap(), 188).into_iter().find(|p| p.pid == 0x1000).unwrap().payload
    };
    assert!(hevc(true).windows(6).any(|w| w == [0x05, 4, b'H', b'E', b'V', b'C']));
    assert!(!hevc(false).windows(6).any(|w| w == [0x05, 4, b'H', b'E', b'V', b'C']));
}

/// Null packets, the bytes of the payload packets in order, and the PCR-timed rate.
fn cbr_report(data: &[u8], size: usize) -> (usize, f64, f64) {
    let pk = packets(data, size);
    let nulls = pk.iter().filter(|p| p.pid == NULL_PID).count();
    let pcrs: Vec<(usize, i64)> = pk.iter().filter_map(|p| p.pcr.map(|t| (p.at, t))).collect();
    let (a, b) = (pcrs.first().unwrap(), pcrs.last().unwrap());
    let bits = ((b.0 - a.0) * size * 8) as f64;
    let secs = (b.1 - a.1) as f64 / 27e6;
    (nulls, bits / secs, secs)
}

#[test]
fn constant_rate_fills_with_null_packets_and_keeps_the_rate() {
    for (format, size, rate) in [(MuxFormat::Ts, 188usize, 4_000_000u64), (MuxFormat::M2ts, 192, 6_000_000), (MuxFormat::Ts, 188, 25_000_000)] {
        let timing = TsTiming { cbr: true, ..TsTiming::default() };
        let data = build(format, rate, &TsParams { sdt: true, ..TsParams::default() }, timing, 150, 0).unwrap();
        let (nulls, measured, secs) = cbr_report(&data, size);
        assert!(nulls > 0, "{format:?} {rate}: no null packets");
        assert!(secs > 4.0, "{secs}");
        let err = (measured - rate as f64).abs() / rate as f64;
        assert!(err < 0.005, "{format:?}: PCR-timed rate {measured} for {rate} ({:.3}%)", err * 100.0);
        // size over duration, from the first to the last packet's time
        let pk = packets(&data, size);
        if size == 192 {
            let t0 = f64::from(pk.first().unwrap().ats.unwrap());
            let t1 = f64::from(pk.last().unwrap().ats.unwrap());
            let r = (pk.len() - 1) as f64 * size as f64 * 8.0 / ((t1 - t0) / 27e6);
            assert!((r - rate as f64).abs() / (rate as f64) < 0.005, "{r}");
        }
        // PCR spacing holds through the idle stretches
        let t: Vec<i64> = pk.iter().filter(|p| p.pid == 0x100).filter_map(|p| p.pcr).collect();
        let worst = t.windows(2).map(|w| w[1] - w[0]).max().unwrap();
        assert!(worst <= 40 * 27_000 + 27_000, "PCR gap {} ms", worst / 27_000);
        // null packets are 0xFF all through and carry nothing else
        for p in pk.iter().filter(|p| p.pid == NULL_PID) {
            assert!(p.payload.iter().all(|&b| b == 0xFF) && p.payload.len() == 184);
        }
        // the payload is that of the variable-rate stream: same units out of the demuxer
        let vbr = build(format, rate, &TsParams { sdt: true, ..TsParams::default() }, TsTiming::default(), 150, 0).unwrap();
        let (fc, fv) = (open(&data).unwrap(), open(&vbr).unwrap());
        assert!(fc.warnings.is_empty(), "{:?}", fc.warnings);
        assert_eq!(fc.streams.len(), fv.streams.len());
        for (s, (a, b)) in fc.streams.iter().zip(&fv.streams).enumerate() {
            assert_eq!(a.units.len(), b.units.len());
            for k in 0..a.units.len() {
                assert!(fc.read_unit(&data, s, k).unwrap() == fv.read_unit(&vbr, s, k).unwrap(), "stream {s} unit {k}");
            }
        }
    }
}

#[test]
fn content_that_does_not_fit_the_constant_rate_is_an_error() {
    // 12 KB pictures at 25 fps are 2.4 Mbit/s of video alone
    let timing = TsTiming { cbr: true, ..TsTiming::default() };
    let r = build(MuxFormat::Ts, 1_000_000, &TsParams::default(), timing, 200, 0);
    let e = r.expect_err("1 Mbit/s cannot carry it");
    assert!(e.to_string().contains("constant rate"), "{e}");
    // the same content at a variable rate just runs late, with no error
    assert!(build(MuxFormat::Ts, 1_000_000, &TsParams::default(), TsTiming::default(), 200, 0).is_ok());
}

#[test]
fn kept_timestamps_are_those_of_the_source() {
    let first = 900_000i64; // 10 s, as a broadcast capture starts
    let timing = TsTiming { preserve: true, ..TsTiming::default() };
    let data = build(MuxFormat::Ts, 10_000_000, &TsParams::default(), timing, 40, first).unwrap();
    let f = open(&data).unwrap();
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    let v = f.find(Kind::Video, |c| *c == Codec::Mpeg2Video).unwrap();
    let a = f.find(Kind::Audio, |c| *c == Codec::AacAdts).unwrap();
    for (k, u) in f.streams[v].units.iter().enumerate() {
        assert_eq!(u.pts, Some(first + k as i64 * FRAME), "picture {k}");
    }
    for (k, u) in f.streams[a].units.iter().enumerate() {
        assert_eq!(u.pts, Some(first - 1920 + k as i64 * 1920), "audio {k}");
    }
    // the clock runs ahead of the data: every PCR is below the first decode time, so none is
    // negative, and the first one is near the start of the data less the delay
    let (p0, p1) = f.pcr_range.unwrap();
    assert!(p0 <= 300 * (first - Muxer::<Vec<u8>>::DELAY) + 27_000 * 5, "{p0}");
    assert!(p0 >= 300 * (first - Muxer::<Vec<u8>>::DELAY - 1920) - 27_000, "{p0}");
    assert!(p1 < 300 * (first + 39 * FRAME), "{p1}");
    // and the shifting mode would add the delay
    let shifted = build(MuxFormat::Ts, 10_000_000, &TsParams::default(), TsTiming::default(), 40, first).unwrap();
    let fs = open(&shifted).unwrap();
    assert_eq!(fs.streams[v].units[0].pts, Some(first + Muxer::<Vec<u8>>::DELAY));
    // a source that starts too early for the PCR to stay ahead is refused, with the way out
    let e = build(MuxFormat::Ts, 10_000_000, &TsParams::default(), timing, 4, 1000).unwrap_err();
    assert!(e.to_string().contains("shifting mode"), "{e}");
}

#[test]
fn kept_timestamps_work_with_a_constant_rate_without_idling_from_zero() {
    let timing = TsTiming { preserve: true, cbr: true, ..TsTiming::default() };
    let data = build(MuxFormat::Ts, 6_000_000, &TsParams::default(), timing, 100, 90_000 * 60).unwrap();
    // a minute into the timeline, but the file is not a minute of null packets
    let pk = packets(&data, 188);
    let nulls = pk.iter().filter(|p| p.pid == NULL_PID).count();
    assert!(pk.len() < 6_000_000 / 8 * 8 / 188, "{} packets", pk.len());
    assert!(nulls > 0);
    let (_, rate, _) = cbr_report(&data, 188);
    assert!((rate - 6e6).abs() / 6e6 < 0.005, "{rate}");
}

#[test]
fn odd_parameters_and_truncated_input_do_not_panic() {
    let mut s = 0x2545_F491_4F6C_DD1Du64;
    let mut rnd = move |n: u64| {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s % n
    };
    for _ in 0..200 {
        let params = TsParams {
            transport_stream_id: rnd(65536) as u16,
            program_number: rnd(65536) as u16,
            pmt_pid: rnd(0x2000) as u16,
            first_es_pid: rnd(0x2000) as u16,
            pcr_pid: (rnd(2) == 0).then(|| rnd(0x2000) as u16),
            sdt: rnd(2) == 0,
            tables_version: rnd(40) as u8,
            ..TsParams::default()
        };
        let timing = TsTiming {
            pcr_period_ms: rnd(120) as u32,
            psi_period_ms: rnd(40) as u32,
            sdt_period_ms: rnd(40) as u32,
            cbr: rnd(2) == 0,
            preserve: rnd(2) == 0,
            exact_periods: rnd(2) == 0,
        };
        let format = if rnd(2) == 0 { MuxFormat::Ts } else { MuxFormat::M2ts };
        let rate = 100_000 + rnd(30_000_000);
        let Ok(mut m) = Muxer::with_params(Vec::new(), format, &CODECS, rate, &params) else { continue };
        if m.set_ts_timing(timing).is_err() {
            continue;
        }
        let first = if timing.preserve { 63_000 + rnd(200_000) as i64 } else { 0 };
        let n = 1 + rnd(12) as u16;
        for k in 0..n {
            let size = 1 + rnd(30_000) as usize;
            let t = first + i64::from(k) * FRAME;
            if m.write(0, &mpeg2_frame(1, 0, false, size.max(20)), t, None, true).is_err() {
                break;
            }
            if rnd(3) == 0 && m.write(1, &adts_frame(k as u8), t - 1920 * rnd(2) as i64, None, true).is_err() {
                break;
            }
        }
        // finishing may be an error (a rate too low for the content), never a panic
        let _ = m.finish();
    }
}

/// FNV-1a, 64 bit.
fn fnv(d: &[u8]) -> u64 {
    d.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, &b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3))
}

/// The streams `mux_tests` writes, as the muxer wrote them before P2a.2 (hashes taken from the
/// muxer at that commit): `Muxer::new` keeps its bytes, so every existing export does.
#[test]
fn new_still_writes_the_bytes_it_wrote_before_the_parameters() {
    use super::mux_tests::{t_std_stream, ts, video};
    let pics = video(60);
    let vb = VideoBuffers::mpeg2(0x48, 1_835_008, 6_000_000).unwrap();
    assert_eq!(fnv(&ts(MuxFormat::Ts, &pics).0), 0x43f3_ceda_eedf_b6d9);
    assert_eq!(fnv(&ts(MuxFormat::M2ts, &pics).0), 0x6268_d375_2d70_cab6);
    assert_eq!(fnv(&t_std_stream(Some(vb))), 0x3d63_8507_cc77_9d27);
    assert_eq!(fnv(&t_std_stream(None)), 0x0c08_c300_09ae_f8fd);
}

#[test]
fn a_pcr_on_a_late_starting_stream_does_not_wait_for_it() {
    // the PCR rides on the audio (PID 0x101), which starts a second after the video
    let params = TsParams { pcr_pid: Some(0x101), ..TsParams::default() };
    for cbr in [false, true] {
        let timing = TsTiming { cbr, exact_periods: true, ..TsTiming::default() };
        let mut m = Muxer::with_params(Vec::new(), MuxFormat::M2ts, &CODECS, 8_000_000, &params).unwrap();
        m.set_ts_timing(timing).unwrap();
        for k in 0..50i64 {
            let key = k % 5 == 0;
            m.write(0, &mpeg2_frame(if key { 1 } else { 2 }, (k % 5) as u16, false, 3000), k * FRAME, None, key).unwrap();
        }
        for a in 0..100i64 {
            m.write(1, &adts_frame(a as u8), 90_000 + a * 1920, None, true).unwrap();
        }
        let data = m.finish().unwrap();
        let pk = packets(&data, 192);
        let pcrs: Vec<f64> = pk.iter().filter(|p| p.pid == 0x101 && p.pcr.is_some()).map(ms).collect();
        assert!(pcrs[0] < 5.0, "cbr {cbr}: first PCR at {} ms", pcrs[0]);
        // none of the video (which carries no PCR) goes out far from a PCR
        let worst = pcrs.windows(2).map(|w| w[1] - w[0]).fold(0.0, f64::max);
        assert!(worst <= 40.0 + 3.0, "cbr {cbr}: PCR every {worst} ms");
        assert!(open(&data).unwrap().warnings.is_empty());
    }
}

#[test]
fn a_program_map_that_does_not_fit_is_refused_up_front() {
    // 16 streams with a language descriptor each: 12 + 16 x 11 + 4 bytes of section plus pointer
    let codecs = [MuxCodec::AacAdts; 16];
    let mut m = Muxer::with_params(Vec::new(), MuxFormat::Ts, &codecs, 8_000_000, &TsParams::default()).unwrap();
    let mut refused = false;
    for k in 0..16 {
        if m.set_language(k, "eng").is_err() {
            refused = true;
            break;
        }
    }
    assert!(refused, "all 16 languages fit?");
    // nothing was written
    assert!(m.finish().unwrap().is_empty());
}
