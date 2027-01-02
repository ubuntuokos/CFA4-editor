use super::*;
use cfa4_capture::mock::{MockConfig, MockProvider};
use cfa4_capture::{DeviceProvider, InputConfig, PixelFormat};
use cfa4_ingest::contract::Container;
use cfa4_mxf::{Rational, TrackKind};

fn recorder(cfg: MockConfig) -> CaptureRecorder {
    CaptureRecorder::new(Box::new(move || {
        let mut p = MockProvider::new(cfg.clone());
        let dev = p.devices()?.remove(0);
        let connector = dev.capabilities.inputs[0].clone();
        p.open_input(&dev.id, &InputConfig { connector, mode: None, format: PixelFormat::Yuv10V210 })
    }))
}

fn job(name: &str) -> RecordJob {
    let dir = std::env::temp_dir().join(format!("cfa4-ingest-capture-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    RecordJob { target: dir.join(name).to_string_lossy().into_owned(), container: Container::Mxf, video_tracks: 1, audio_tracks: 1, start_timecode: None }
}

fn small(frames: u64) -> MockConfig {
    let mut c = MockConfig::new("cam");
    c.mode.width = 64;
    c.mode.height = 36;
    c.frames = Some(frames);
    c
}

#[test]
fn records_the_mock_into_a_readable_mxf() {
    let mut r = recorder(small(10));
    let j = job("plain.mxf");
    let h = r.start(&j).unwrap();
    let p = r.pump(h, 100).unwrap();
    assert_eq!((p.taken, p.ended), (10, true));
    let rep = r.stop(h).unwrap();
    assert_eq!((rep.frames, rep.dropped), (10, 0));
    assert_eq!(rep.preserved, ["video", "audio", "timecode", "anc"]);
    assert!(rep.lost.is_empty());
    let bytes = std::fs::read(&j.target).unwrap();
    let f = cfa4_mxf::open(&bytes[..]).unwrap();
    let pic = f.tracks.iter().find(|t| t.kind == TrackKind::Picture).unwrap();
    assert_eq!(pic.samples.len(), 10);
    let tc = f.timecode.unwrap();
    assert_eq!((tc.start, tc.drop_frame), ((60 * 60 * 25) as i64, false));
    let snd = f.tracks.iter().find(|t| t.kind == TrackKind::Sound).unwrap();
    assert_eq!(snd.sound.as_ref().map(|s| (s.channels, s.sample_rate)), Some((2, Rational { num: 48_000, den: 1 })));
}

#[test]
fn a_dropped_frame_is_filled_and_reported() {
    let mut cfg = small(8);
    cfg.drop_seqs = vec![3];
    let mut r = recorder(cfg);
    let j = job("dropped.mxf");
    let h = r.start(&j).unwrap();
    r.pump(h, 100).unwrap();
    let rep = r.stop(h).unwrap();
    // 7 frames arrived, 1 was dropped: 8 pictures in the file, the gap filled
    assert_eq!((rep.frames, rep.dropped), (8, 1));
    assert_eq!(rep.lost.len(), 1);
    assert_eq!(rep.lost[0].0, "dropped_frames");
    let f = cfa4_mxf::open(&std::fs::read(&j.target).unwrap()[..]).unwrap();
    assert_eq!(f.tracks.iter().find(|t| t.kind == TrackKind::Picture).unwrap().samples.len(), 8);
}

#[test]
fn markers_are_listed_as_lost() {
    let mut r = recorder(small(2));
    let h = r.start(&job("markers.mxf")).unwrap();
    r.marker(h, Tick::ZERO, "a").unwrap();
    r.marker(h, Tick::ZERO, "b").unwrap();
    r.pump(h, 10).unwrap();
    let rep = r.stop(h).unwrap();
    assert_eq!(rep.lost.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["markers"]);
}

#[test]
fn bad_jobs_and_handles_are_errors() {
    let mut r = recorder(small(1));
    let mut j = job("bad.mxf");
    j.target.clear();
    assert!(matches!(r.start(&j), Err(RecordError::InvalidJob(_))));
    let mut j = job("bad.mxf");
    j.container = Container::Mkv;
    assert!(matches!(r.start(&j), Err(RecordError::InvalidJob(_))));
    j = job("bad.mxf");
    j.video_tracks = 2;
    assert!(matches!(r.start(&j), Err(RecordError::InvalidJob(_))));
    assert_eq!(r.pump(RecordHandle(9), 1), Err(RecordError::UnknownHandle));
    assert_eq!(r.marker(RecordHandle(9), Tick::ZERO, "x"), Err(RecordError::UnknownHandle));
    assert_eq!(r.stop(RecordHandle(9)), Err(RecordError::UnknownHandle));
    let h = r.start(&job("one.mxf")).unwrap();
    assert!(matches!(r.start(&job("two.mxf")), Err(RecordError::InvalidJob(_))));
    r.stop(h).unwrap();
}

#[test]
fn an_unwritable_target_is_a_backend_error() {
    let mut r = recorder(small(2));
    let mut j = job("x.mxf");
    j.target = "/nonexistent-dir-for-test/x.mxf".into();
    let h = r.start(&j).unwrap();
    assert!(matches!(r.pump(h, 5), Err(RecordError::Backend(_))));
}

#[test]
fn drop_frame_time_code_counts_like_smpte_12m() {
    let m = VideoMode { width: 1920, height: 1080, rate_num: 30000, rate_den: 1001, interlaced: false };
    let tc = |h, mi, s, f| cfa4_capture::FrameTimecode {
        hours: h,
        minutes: mi,
        seconds: s,
        frames: f,
        drop_frame: true,
        source: cfa4_capture::TimecodeSource::Rp188Ltc,
    };
    // 00:01:00;02 is frame 1800 (the first two numbers of minute one are dropped)
    assert_eq!(timecode_frames(&tc(0, 1, 0, 2), m), 1800);
    assert_eq!(timecode_frames(&tc(0, 10, 0, 0), m), 17982);
}

// F3.3 / F3.4.3: AFD and captions of the signal go to side files, written atomically.

fn afd_packet(code: u8) -> AncPacket {
    let afd = cfa4_afd::Afd::new(cfa4_afd::AfdCode::new(code).unwrap(), true);
    cfa4_afd::anc::to_packet(cfa4_afd::anc::AfdPacket { afd, bars: cfa4_afd::BarData::None }, cfa4_anc::AncLocation { line: 9, ..Default::default() }).unwrap()
}

/// The mock signal with a known AFD sequence: 10 (frames 0–249), 8 (250–399), no packet
/// (400–449), 8 (450–499), 10 (500–999).
fn afd_signal() -> MockConfig {
    let mut c = small(1000);
    for f in 0..1000u64 {
        match f {
            0..=249 | 500.. => c.anc_script.push((f, afd_packet(10))),
            250..=399 | 450..=499 => c.anc_script.push((f, afd_packet(8))),
            _ => {}
        }
    }
    c
}

#[test]
fn the_afd_of_a_recording_goes_to_a_side_file() {
    let mut r = recorder(afd_signal());
    let j = job("afd.mxf");
    let h = r.start(&j).unwrap();
    r.pump(h, 2000).unwrap();
    let rep = r.stop(h).unwrap();
    assert_eq!(rep.frames, 1000);
    assert_eq!(rep.preserved, ["video", "audio", "timecode", "anc", "afd-sidecar"]);
    assert!(rep.lost.is_empty(), "{:?}", rep.lost);
    let side = std::path::Path::new(&j.target).with_extension("afd.json");
    let (track, rate) = AfdTrack::from_json(&std::fs::read(&side).unwrap()).unwrap();
    assert_eq!(rate, (25, 1));
    let got: Vec<(u64, Option<u8>)> = track.changes().iter().map(|c| (c.frame, c.state.map(|p| p.afd.code.bits()))).collect();
    assert_eq!(got, [(0, Some(10)), (250, Some(8)), (400, None), (450, Some(8)), (500, Some(10))]);
    assert_eq!(track.frames(), 1000);
    assert!(!std::path::Path::new(&format!("{}.part", side.display())).exists());
}

#[test]
fn a_recording_without_afd_or_captions_has_no_side_files() {
    let mut r = recorder(small(10));
    let j = job("nosidecar.mxf");
    let h = r.start(&j).unwrap();
    r.pump(h, 100).unwrap();
    let rep = r.stop(h).unwrap();
    assert_eq!(rep.preserved, ["video", "audio", "timecode", "anc"]);
    for ext in ["afd.json", "mcc"] {
        assert!(!std::path::Path::new(&j.target).with_extension(ext).exists(), "{ext}");
    }
}

#[test]
fn a_side_file_that_cannot_be_written_is_reported_and_leaves_nothing_behind() {
    let mut r = recorder(afd_signal());
    let j = job("blocked.mxf");
    let side = std::path::Path::new(&j.target).with_extension("afd.json");
    let _ = std::fs::remove_dir_all(&side);
    std::fs::create_dir_all(&side).unwrap(); // a folder in the way: the rename fails
    let h = r.start(&j).unwrap();
    r.pump(h, 2000).unwrap();
    let rep = r.stop(h).unwrap();
    assert!(!rep.preserved.contains(&"afd-sidecar".to_string()));
    assert_eq!(rep.lost.iter().map(|l| l.0.as_str()).collect::<Vec<_>>(), ["afd_sidecar"]);
    assert!(!std::path::Path::new(&format!("{}.part", side.display())).exists());
    let _ = std::fs::remove_dir_all(&side);
}

#[test]
fn the_captions_of_a_recording_go_to_an_mcc_file_with_the_same_cues() {
    use cfa4_captions::mcc;
    use cfa4_time::{TICKS_PER_SECOND, Tick};
    let doc = cfa4_captions::Document {
        cues: vec![
            cfa4_captions::Cue { start: Tick(TICKS_PER_SECOND), end: Tick(3 * TICKS_PER_SECOND), text: "Hello ANC".into(), ..Default::default() },
            cfa4_captions::Cue { start: Tick(4 * TICKS_PER_SECOND), end: Tick(6 * TICKS_PER_SECOND), text: "Second line".into(), ..Default::default() },
        ],
        ..Default::default()
    };
    let mut cdps = mcc::CdpStream::new(&doc);
    let last = cdps.last_frame().unwrap();
    let mut cfg = small(u64::try_from(last).unwrap() + 30);
    cfg.mode.rate_num = 30000;
    cfg.mode.rate_den = 1001;
    cfg.start_timecode = (0, 0, 0, 0);
    for f in 0..=last {
        let bytes = cdps.frame(f);
        let p = AncPacket::new(0x61, 0x01, cfa4_anc::AncLocation { line: 9, ..Default::default() }, bytes[3..].to_vec()).unwrap();
        cfg.anc_script.push((u64::try_from(f).unwrap(), p));
    }
    let mut r = recorder(cfg);
    let j = job("captions.mxf");
    let h = r.start(&j).unwrap();
    r.pump(h, 10_000).unwrap();
    let rep = r.stop(h).unwrap();
    assert!(rep.preserved.contains(&"captions-sidecar".to_string()), "{rep:?}");
    assert!(rep.lost.is_empty(), "{:?}", rep.lost);
    let text = std::fs::read_to_string(std::path::Path::new(&j.target).with_extension("mcc")).unwrap();
    let got = mcc::parse(&text).unwrap();
    assert!(got.warnings.is_empty(), "{:?}", got.warnings);
    let want = mcc::parse(&mcc::write(&doc, false)).unwrap();
    assert_eq!(got.cues.len(), want.cues.len());
    for (g, w) in got.cues.iter().zip(&want.cues) {
        assert_eq!((&g.text, g.start, g.end), (&w.text, w.start, w.end));
    }
}
