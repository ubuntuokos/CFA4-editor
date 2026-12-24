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
