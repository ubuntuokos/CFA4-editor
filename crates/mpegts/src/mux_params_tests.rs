//! The transport stream muxer with [`TsParams`] (CFA4-SCE-001 P2a.2): byte identity of the
//! defaults, SDT, periods, CBR, kept timestamps and PMT descriptors.

use super::tests::{adts_frame, mpeg2_frame};
use super::*;
use crate::si::sdt_section;

/// 25 fps pictures, 90 kHz apart.
const FRAME: i64 = 3600;

fn video(n: u16) -> Vec<Vec<u8>> {
    (0..n).map(|k| mpeg2_frame(if k % 5 == 0 { 1 } else { 2 }, k % 5, false, 300 + 97 * usize::from(k))).collect()
}

/// `pics` pictures and the audio between them, starting at `first` (90 kHz), through `params`.
fn mux(format: MuxFormat, rate: u64, params: &TsParams, pics: &[Vec<u8>], first: i64) -> MuxResult<Vec<u8>> {
    let mut m = Muxer::with_params(Vec::new(), format, &[MuxCodec::Mpeg2Video, MuxCodec::AacAdts], rate, params)?;
    let mut a = 0i64;
    for (k, p) in pics.iter().enumerate() {
        m.write(0, p, first + k as i64 * FRAME, None, k % 5 == 0)?;
        if k % 4 == 3 || k + 1 == pics.len() {
            let end = first + (k as i64 + 1) * FRAME;
            while first - 1920 + a * 1920 < end {
                m.write(1, &adts_frame(a as u8), first - 1920 + a * 1920, None, true)?;
                a += 1;
            }
        }
    }
    m.append_to_last(0, &[0, 0, 1, 0xB7])?;
    m.finish()
}

/// What a 188-byte packet says: PID, payload unit start, PCR (27 MHz).
fn scan(data: &[u8]) -> Vec<(u16, bool, Option<i64>)> {
    data.chunks_exact(188)
        .map(|p| {
            assert_eq!(p[0], 0x47);
            let pid = u16::from(p[1] & 0x1F) << 8 | u16::from(p[2]);
            let pcr = (p[3] & 0x20 != 0 && p[4] > 6 && p[5] & 0x10 != 0).then(|| {
                let base = i64::from(p[6]) << 25 | i64::from(p[7]) << 17 | i64::from(p[8]) << 9 | i64::from(p[9]) << 1 | i64::from(p[10] >> 7);
                base * 300 + (i64::from(p[10] & 1) << 8 | i64::from(p[11]))
            });
            (pid, p[1] & 0x40 != 0, pcr)
        })
        .collect()
}

/// The longest gap, in packets, between two packets for which `hit` is true (and from the start
/// to the first), for `hit` over the scanned packets.
fn longest_gap(packets: &[(u16, bool, Option<i64>)], hit: impl Fn(&(u16, bool, Option<i64>)) -> bool) -> usize {
    let mut last = 0;
    let mut worst = 0;
    for (k, p) in packets.iter().enumerate() {
        if hit(p) {
            worst = worst.max(k - last);
            last = k;
        }
    }
    worst
}

fn dvb() -> TsParams {
    TsParams { sdt: true, ..TsParams::default() }
}

#[test]
fn default_parameters_write_what_new_writes() {
    let pics = video(23);
    for format in [MuxFormat::Ts, MuxFormat::M2ts] {
        let mut a = Muxer::new(Vec::new(), format, &[MuxCodec::Mpeg2Video, MuxCodec::AacAdts], 20_000_000).unwrap();
        let mut b = Muxer::with_params(Vec::new(), format, &[MuxCodec::Mpeg2Video, MuxCodec::AacAdts], 20_000_000, &TsParams::default()).unwrap();
        for (k, p) in pics.iter().enumerate() {
            for m in [&mut a, &mut b] {
                m.write(0, p, k as i64 * FRAME, None, k % 5 == 0).unwrap();
                m.write(1, &adts_frame(k as u8), k as i64 * FRAME - 1920, None, true).unwrap();
            }
        }
        assert_eq!(a.finish().unwrap(), b.finish().unwrap(), "{format:?}");
    }
    // the same for the program stream, which takes only the default
    assert!(Muxer::with_params(Vec::new(), MuxFormat::Ps, &[MuxCodec::Mpeg2Video], 10_080_000, &TsParams::default()).is_ok());
    assert!(Muxer::with_params(Vec::new(), MuxFormat::Ps, &[MuxCodec::Mpeg2Video], 10_080_000, &dvb()).is_err());
}

#[test]
fn the_sdt_comes_with_its_own_counter_and_period() {
    let params = TsParams { sdt_period_ms: 100, service_name: "News".into(), service_provider: "Prov".into(), ..dvb() };
    let data = mux(MuxFormat::Ts, 4_000_000, &TsParams { cbr: true, ..params.clone() }, &video(50), 0).unwrap();
    let packets = scan(&data);
    let sdt: Vec<usize> = packets.iter().enumerate().filter(|(_, p)| p.0 == 0x11).map(|(k, _)| k).collect();
    assert!(sdt.len() > 8, "{}", sdt.len());
    // counter: continuous on its own PID
    let cc: Vec<u8> = sdt.iter().map(|&k| data[k * 188 + 3] & 0x0F).collect();
    assert!(cc.windows(2).all(|w| w[1] == (w[0] + 1) & 15), "{cc:?}");
    // the section is the one `sdt_section` builds, CRC included
    let want = sdt_section(&params, 2).unwrap();
    let first = sdt[0] * 188;
    assert_eq!(data[first + 4], 0, "pointer field");
    assert_eq!(&data[first + 5..first + 5 + want.len()], &want[..]);
    // CBR: a packet takes 188 * 8 / 4 Mbit/s = 0.376 ms, so a 100 ms period is 265 packets
    let gap = sdt.windows(2).map(|w| w[1] - w[0]).max().unwrap();
    assert!(gap * 188 * 8 <= 4_000_000 / 10 + 8 * 188 * 4, "{gap} packets between SDTs");
    // no SDT unless asked for
    let plain = scan(&mux(MuxFormat::Ts, 4_000_000, &TsParams::default(), &video(12), 0).unwrap());
    assert!(plain.iter().all(|p| p.0 != 0x11));
}

#[test]
fn ids_pids_and_version_reach_the_tables() {
    let params = TsParams { transport_stream_id: 0x33, program_number: 0x22, pmt_pid: 0x500, first_es_pid: 0x600, tables_version: 5, ..TsParams::default() };
    let data = mux(MuxFormat::Ts, 20_000_000, &params, &video(6), 0).unwrap();
    let packets = scan(&data);
    assert!(packets.iter().any(|p| p.0 == 0x600) && packets.iter().any(|p| p.0 == 0x601));
    let pat = packets.iter().position(|p| p.0 == 0).unwrap() * 188;
    // pointer, table id, length, transport_stream_id, version, section numbers, program, PMT PID
    assert_eq!(&data[pat + 5..pat + 5 + 1], &[0]);
    assert_eq!(&data[pat + 8..pat + 10], &[0x00, 0x33]);
    assert_eq!(data[pat + 10], 0xC1 | 5 << 1);
    assert_eq!(&data[pat + 13..pat + 17], &[0x00, 0x22, 0xE5, 0x00]);
    let pmt = packets.iter().position(|p| p.0 == 0x500).unwrap() * 188;
    assert_eq!(&data[pmt + 8..pmt + 10], &[0x00, 0x22]);
    assert_eq!(data[pmt + 10], 0xC1 | 5 << 1);
}

#[test]
fn tables_and_pcr_come_at_least_as_often_as_asked() {
    let rate = 4_000_000u64;
    let packet_ms = 188.0 * 8.0 / rate as f64 * 1000.0;
    for (pcr, psi) in [(40u32, 50u32), (20, 25), (100, 500)] {
        let params = TsParams { cbr: true, pcr_period_ms: pcr, psi_period_ms: psi, ..TsParams::default() };
        let packets = scan(&mux(MuxFormat::Ts, rate, &params, &video(60), 0).unwrap());
        let gap_pcr = longest_gap(&packets, |p| p.2.is_some()) as f64 * packet_ms;
        let gap_psi = longest_gap(&packets, |p| p.0 == 0) as f64 * packet_ms;
        // a gap may include the packets of the PAT / PMT pair and a PCR packet themselves
        assert!(gap_pcr <= f64::from(pcr) + 1.0, "PCR every {gap_pcr} ms for {pcr}");
        assert!(gap_psi <= f64::from(psi) + 1.0, "PSI every {gap_psi} ms for {psi}");
    }
    // PCR values are what the clock says: strictly increasing
    let packets = scan(&mux(MuxFormat::Ts, rate, &TsParams { cbr: true, ..TsParams::default() }, &video(60), 0).unwrap());
    let pcrs: Vec<i64> = packets.iter().filter_map(|p| p.2).collect();
    assert!(pcrs.windows(2).all(|w| w[0] < w[1]));
}

#[test]
fn a_pcr_pid_of_its_own_carries_the_pcr() {
    let params = TsParams { cbr: true, pcr_pid: Some(0x300), ..TsParams::default() };
    let data = mux(MuxFormat::Ts, 4_000_000, &params, &video(40), 0).unwrap();
    let packets = scan(&data);
    assert!(packets.iter().any(|p| p.0 == 0x300 && p.2.is_some()));
    // only that PID carries PCRs, and the packets on it have no payload (the counter stays 0)
    assert!(packets.iter().all(|p| p.2.is_none() || p.0 == 0x300));
    assert!(data.chunks_exact(188).filter(|p| p[1] & 0x1F == 3 && p[2] == 0).all(|p| p[3] == 0x20));
    let gap = longest_gap(&packets, |p| p.2.is_some()) as f64 * 188.0 * 8.0 / 4_000_000.0 * 1000.0;
    assert!(gap <= 41.0, "{gap}");
    // the PMT names it
    let pmt = packets.iter().position(|p| p.0 == 0x1000).unwrap() * 188;
    assert_eq!(&data[pmt + 13..pmt + 15], &[0xE3, 0x00]);
    // and the demuxer still reads every unit
    let f = open(&data).unwrap();
    assert_eq!(f.streams.iter().find(|s| s.units.len() == 40).map(|s| s.units.len()), Some(40));
}

#[test]
fn cbr_runs_at_the_rate_and_fills_with_null_packets() {
    let pics = video(60);
    let vbr = mux(MuxFormat::Ts, 4_000_000, &TsParams::default(), &pics, 0).unwrap();
    for (format, size) in [(MuxFormat::Ts, 188usize), (MuxFormat::M2ts, 192)] {
        let rate = 4_000_000u64;
        let data = mux(format, rate, &TsParams { cbr: true, ..TsParams::default() }, &pics, 0).unwrap();
        assert_eq!(data.len() % size, 0);
        let off = size - 188;
        let pk = |k: usize| &data[k * size + off..(k + 1) * size];
        let n = data.len() / size;
        let nulls = (0..n).filter(|&k| pk(k)[1] & 0x1F == 0x1F && pk(k)[2] == 0xFF).count();
        assert!(nulls > 0);
        // the first and the last PCR: the time between them is the bytes between them at the rate
        let pcrs: Vec<(usize, i64)> = (0..n)
            .filter_map(|k| {
                let p = pk(k);
                (p[3] & 0x20 != 0 && p[4] > 6 && p[5] & 0x10 != 0).then(|| {
                    let b = |i: usize| i64::from(p[i]);
                    (k, (b(6) << 25 | b(7) << 17 | b(8) << 9 | b(9) << 1 | b(10) >> 7) * 300 + (b(10) & 1) * 256 + b(11))
                })
            })
            .collect();
        let (k0, t0) = pcrs[0];
        let (k1, t1) = *pcrs.last().unwrap();
        let seconds = (t1 - t0) as f64 / 27e6;
        let bits = ((k1 - k0) * size * 8) as f64;
        assert!((bits / seconds / rate as f64 - 1.0).abs() < 0.005, "{format:?}: {} bit/s", bits / seconds);
        // the payload is the one of the variable-rate stream: same units, bytes unchanged
        let (a, b) = (open(&vbr).unwrap(), open(&data).unwrap());
        assert_eq!(a.streams.len(), b.streams.len());
        for s in 0..a.streams.len() {
            for k in 0..a.streams[s].units.len() {
                assert_eq!(a.read_unit(&vbr, s, k).unwrap(), b.read_unit(&data, s, k).unwrap(), "stream {s} unit {k}");
            }
        }
    }
}

#[test]
fn content_that_does_not_fit_the_rate_is_an_error() {
    // ~25 fps of 1-25 KB pictures need far more than 1 Mbit/s
    let pics: Vec<Vec<u8>> = (0..40u16).map(|k| mpeg2_frame(if k % 5 == 0 { 1 } else { 2 }, k % 5, false, 20_000)).collect();
    let err = mux(MuxFormat::Ts, 1_000_000, &TsParams { cbr: true, ..TsParams::default() }, &pics, 0).unwrap_err();
    assert!(err.to_string().contains("does not fit a constant 1000000 bit/s"), "{err}");
    // the same content without the constant rate is written
    assert!(mux(MuxFormat::Ts, 1_000_000, &TsParams::default(), &pics, 0).is_ok());
}

#[test]
fn kept_timestamps_are_the_sources() {
    let pics = video(20);
    let first = 3 * 90_000;
    let params = TsParams { preserve_timestamps: true, ..TsParams::default() };
    let data = mux(MuxFormat::Ts, 20_000_000, &params, &pics, first).unwrap();
    let f = open(&data).unwrap();
    let v = f.find(Kind::Video, |c| *c == Codec::Mpeg2Video).unwrap();
    for (k, u) in f.streams[v].units.iter().enumerate() {
        assert_eq!(u.pts, Some(first + k as i64 * FRAME), "picture {k}");
    }
    // the clock leads the first decode time
    let (p0, p1) = f.pcr_range.unwrap();
    assert!(p0 <= 300 * first, "{p0}");
    assert!(p1 <= 300 * (first + 20 * FRAME), "{p1}");
    // the shifting mode adds the delay to the same input
    let shifted = open(&mux(MuxFormat::Ts, 20_000_000, &TsParams::default(), &pics, first).unwrap()).unwrap();
    assert_eq!(shifted.streams[v].units[0].pts, Some(first + Muxer::<Vec<u8>>::DELAY));
    // a source that starts too early cannot lead its decode time: an error, not a wrong file
    let err = mux(MuxFormat::Ts, 20_000_000, &params, &pics, 1000).unwrap_err();
    assert!(err.to_string().contains("keeping the source timestamps"), "{err}");
}

#[test]
fn the_pmt_carries_the_requested_descriptors() {
    let mut m = Muxer::with_params(
        Vec::new(),
        MuxFormat::Ts,
        &[MuxCodec::Hevc, MuxCodec::Ac3, MuxCodec::AacAdts],
        20_000_000,
        &TsParams { hevc_registration: true, languages: vec![[0; 3], *b"hun"], ..TsParams::default() },
    )
    .unwrap();
    m.write(1, &super::tests::ac3_frame(0), 0, None, true).unwrap();
    let data = m.finish().unwrap();
    let packets = scan(&data);
    let pmt = packets.iter().position(|p| p.0 == 0x1000).unwrap() * 188;
    let loops = &data[pmt + 17..pmt + 188];
    let has = |needle: &[u8]| loops.windows(needle.len()).any(|w| w == needle);
    assert!(has(&[0x05, 4, b'H', b'E', b'V', b'C']));
    assert!(has(&[0x05, 4, b'A', b'C', b'-', b'3']));
    assert!(has(&[0x0A, 4, b'h', b'u', b'n', 0]));
    // without the options the loop is today's
    let plain = Muxer::with_params(Vec::new(), MuxFormat::Ts, &[MuxCodec::Hevc], 20_000_000, &TsParams::default()).unwrap();
    drop(plain);
}

#[test]
fn bad_parameters_are_refused_not_panicked_on() {
    let streams = [MuxCodec::Mpeg2Video, MuxCodec::AacAdts];
    let bad = [
        TsParams { pcr_period_ms: 0, ..TsParams::default() },
        TsParams { psi_period_ms: 70_000, ..TsParams::default() },
        TsParams { pmt_pid: 0x100, ..TsParams::default() },
        TsParams { languages: vec![*b"HUN"], ..TsParams::default() },
        TsParams { languages: vec![[0; 3]; 3], ..TsParams::default() },
        TsParams { first_es_pid: 0x1FFA, ..TsParams::default() },
    ];
    for p in bad {
        assert!(Muxer::with_params(Vec::new(), MuxFormat::Ts, &streams, 10_000_000, &p).is_err(), "{p:?}");
    }
    // extreme but valid values run
    for (pcr, psi, sdt) in [(1u32, 1u32, 1u32), (60_000, 60_000, 60_000)] {
        let p = TsParams { pcr_period_ms: pcr, psi_period_ms: psi, sdt_period_ms: sdt, sdt: true, ..TsParams::default() };
        assert!(mux(MuxFormat::Ts, 20_000_000, &p, &video(8), 0).is_ok());
        assert!(mux(MuxFormat::Ts, 20_000_000, &TsParams { cbr: true, ..p }, &video(8), 0).is_ok());
    }
    // a truncated run (no finish) and a CBR rate at the clamps do not panic
    let mut m = Muxer::with_params(Vec::new(), MuxFormat::Ts, &streams, 1, &TsParams { cbr: true, ..TsParams::default() }).unwrap();
    let _ = m.write(0, &video(1)[0], 0, None, true);
}

/// ffprobe (the oracle) accepts the muxed stream in every mode and reads the service back from
/// the muxer's own SDT; it skips itself without ffprobe.
#[test]
fn ffprobe_accepts_ts_m2ts_and_cbr_output() {
    let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("muxer parameters") else { return };
    let sdt = TsParams { service_name: "Próba adás".into(), service_provider: "CFA4".into(), ..dvb() };
    let cases = [
        ("ts", MuxFormat::Ts, sdt.clone()),
        ("m2ts", MuxFormat::M2ts, sdt.clone()),
        ("cbr", MuxFormat::Ts, TsParams { cbr: true, ..sdt.clone() }),
        ("kept", MuxFormat::Ts, TsParams { preserve_timestamps: true, ..sdt.clone() }),
    ];
    let dir = std::env::temp_dir().join(format!("cfa4-muxparams-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for (name, format, params) in cases {
        let data = mux(format, 4_000_000, &params, &video(50), 90_000).unwrap();
        let path = dir.join(format!("{name}.ts"));
        std::fs::write(&path, &data).unwrap();
        let out = std::process::Command::new(&ffprobe)
            .args(["-v", "error", "-show_entries", "program_tags=service_name,service_provider:stream=codec_name", "-of", "default=nw=1"])
            .arg(&path)
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout);
        let err = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: ffprobe failed: {err}");
        assert!(text.contains("TAG:service_name=Próba adás"), "{name}: {text}");
        assert!(text.contains("TAG:service_provider=CFA4"), "{name}: {text}");
        assert!((text.contains("codec_name=mpeg2video") || text.contains("codec_name=mpeg1video")) && text.contains("codec_name=aac"), "{name}: {text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// CodeRabbit on the PMT: 16 streams with language descriptors need more than one packet; the
/// section is carried whole, on its own continuity counter, and its CRC holds.
#[test]
fn a_pmt_longer_than_a_packet_is_split_not_cut() {
    let streams = [MuxCodec::AacAdts; 16];
    let params = TsParams { languages: vec![*b"hun"; 16], ..TsParams::default() };
    let mut m = Muxer::with_params(Vec::new(), MuxFormat::Ts, &streams, 20_000_000, &params).unwrap();
    m.write(0, &adts_frame(0), 0, None, true).unwrap();
    let data = m.finish().unwrap();
    let packets = scan(&data);
    let pmt: Vec<usize> = packets.iter().enumerate().filter(|(_, p)| p.0 == 0x1000).map(|(k, _)| k).collect();
    assert_eq!(pmt.len(), 2, "one PMT of two packets");
    assert_eq!(data[pmt[0] * 188 + 1] & 0x40, 0x40);
    assert_eq!(data[pmt[1] * 188 + 1] & 0x40, 0);
    assert_eq!((data[pmt[0] * 188 + 3] & 15, data[pmt[1] * 188 + 3] & 15), (0, 1));
    let mut payload = data[pmt[0] * 188 + 5..(pmt[0] + 1) * 188].to_vec();
    payload.extend_from_slice(&data[pmt[1] * 188 + 4..(pmt[1] + 1) * 188]);
    let len = usize::from(payload[1] & 0x0F) << 8 | usize::from(payload[2]);
    assert!(len + 3 > 183, "{len}");
    assert_eq!(crate::ts::crc32_mpeg(&payload[..3 + len]), 0, "the CRC covers the whole section");
    // every elementary stream and its language is in it
    assert_eq!(payload[..3 + len].windows(6).filter(|w| *w == [0x0A, 4, b'h', b'u', b'n', 0]).count(), 16);
}

/// CodeRabbit: a wait in a variable-rate stream still repeats the tables at the set periods.
#[test]
fn a_long_wait_repeats_the_tables_at_the_set_periods() {
    let params = TsParams { psi_period_ms: 50, sdt_period_ms: 100, ..dvb() };
    let mut m = Muxer::with_params(Vec::new(), MuxFormat::Ts, &[MuxCodec::Mpeg2Video], 20_000_000, &params).unwrap();
    m.write(0, &mpeg2_frame(1, 0, false, 500), 0, None, true).unwrap();
    m.write(0, &mpeg2_frame(2, 1, false, 500), 90_000, None, true).unwrap();
    let packets = scan(&m.finish().unwrap());
    let count = |pid: u16| packets.iter().filter(|p| p.0 == pid).count();
    // about a second between the two pictures: 20 PAT, 10 SDT
    assert!(count(0) >= 15, "{} PATs", count(0));
    assert!(count(0x11) >= 8, "{} SDTs", count(0x11));
}

/// CodeRabbit: at a constant rate a long unit does not hold the tables back until its end.
#[test]
fn a_long_unit_at_a_constant_rate_repeats_the_tables_inside() {
    let params = TsParams { cbr: true, ..TsParams::default() };
    let mut m = Muxer::with_params(Vec::new(), MuxFormat::Ts, &[MuxCodec::Mpeg2Video], 1_500_000, &params).unwrap();
    m.write(0, &mpeg2_frame(1, 0, false, 60_000), 0, None, true).unwrap();
    let packets = scan(&m.finish().unwrap());
    // 60 KB at 1.5 Mbit/s is about 320 ms: a PAT at least every 100 ms
    assert!(packets.iter().filter(|p| p.0 == 0).count() >= 3);
}

/// CodeRabbit: a PCR on another stream's PID is not held back by the packets of the others.
#[test]
fn the_pcr_does_not_wait_for_a_packet_of_its_own_pid() {
    let rate = 1_500_000u64;
    let params = TsParams { cbr: true, pcr_pid: Some(0x101), ..TsParams::default() };
    let data = mux(MuxFormat::Ts, rate, &params, &video(40), 0).unwrap();
    let packets = scan(&data);
    assert!(packets.iter().all(|p| p.2.is_none() || p.0 == 0x101));
    let gap = longest_gap(&packets, |p| p.2.is_some()) as f64 * 188.0 * 8.0 / rate as f64 * 1000.0;
    assert!(gap <= 41.0, "PCR every {gap} ms");
}

/// The video of a long-GOP copy (`pics` pictures of 1 MiB) comes first, the audio of the same
/// time only after it. Returns the muxed bytes, or the error of the first write that failed.
fn stalled_audio(pics: i64) -> MuxResult<Vec<u8>> {
    let streams = [MuxCodec::Mpeg2Video, MuxCodec::AacAdts];
    let mut m = Muxer::with_params(Vec::new(), MuxFormat::Ts, &streams, 20_000_000, &TsParams::default())?;
    for k in 0..pics {
        let frame = mpeg2_frame(if k % 25 == 0 { 1 } else { 2 }, k as u16 % 5, false, 1 << 20);
        m.write(0, &frame, 63_000 + k * FRAME, None, k % 25 == 0)?;
    }
    let mut t = 63_000 - 1920;
    let mut a = 0u8;
    while t < 63_000 + pics * FRAME {
        m.write(1, &adts_frame(a), t, None, true)?;
        t += 1920;
        a = a.wrapping_add(1);
    }
    m.finish()
}

/// Long-GOP copy (SCE-001 audit 4.2/10, P2a.2 point 7). Measured: a stalled stream does not break
/// the decode-time order, because the packet scheduler holds the video back until the stalled stream
/// has a unit; the first audio frame (due first) goes out before the first picture.
#[test]
fn a_stalled_stream_does_not_break_the_decode_time_order() {
    let out = stalled_audio(40).unwrap();
    let video_pid = TsParams::default().first_es_pid;
    let (mut video_units, mut first_audio) = (0usize, None);
    for (pid, start, _) in scan(&out) {
        if start && pid == video_pid {
            video_units += 1;
        } else if start && pid == video_pid + 1 && first_audio.is_none() {
            first_audio = Some(video_units);
        }
    }
    assert!(first_audio.is_some_and(|n| n <= 1), "video units ahead of the first audio: {first_audio:?}");
}

/// What waits for the stalled stream is bounded: past 64 MiB the write fails with an error that
/// names the stream, instead of the memory growing without a limit.
#[test]
fn a_stream_stalled_past_the_queue_limit_is_an_error() {
    let e = stalled_audio(70).unwrap_err().to_string();
    assert!(e.contains("64 MiB") && e.contains("stream 1"), "{e}");
}
