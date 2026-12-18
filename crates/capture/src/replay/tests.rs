use super::*;
use crate::mock::{MockConfig, MockProvider};
use std::io::Cursor;

fn mock_frames(f: impl FnOnce(&mut MockConfig)) -> (ReplayHeader, Vec<CapturedFrame>) {
    let mut c = MockConfig::new("m");
    c.mode = VideoMode { width: 64, height: 32, rate_num: 30000, rate_den: 1001, interlaced: false };
    c.channels = 4;
    c.frames = Some(12);
    f(&mut c);
    let header = ReplayHeader { mode: c.mode, channels: c.channels, sample_rate: crate::mock::SAMPLE_RATE };
    let mut p = MockProvider::new(c);
    let id = DeviceId { provider: ProviderKind::Mock, persistent: "m".into() };
    let connector = p.devices().unwrap()[0].capabilities.inputs[0].clone();
    let mut s = p.open_input(&id, &InputConfig { connector, mode: None, format: PixelFormat::Yuv10V210 }).unwrap();
    s.start().unwrap();
    let mut v = Vec::new();
    while let Some(f) = s.next(Duration::ZERO).unwrap() {
        v.push(f);
    }
    (header, v)
}

fn record(header: ReplayHeader, frames: &[CapturedFrame]) -> Vec<u8> {
    let mut w = ReplayWriter::new(Vec::new(), header).unwrap();
    for f in frames {
        w.write_frame(f).unwrap();
    }
    w.finish().unwrap()
}

fn play(bytes: Vec<u8>) -> Result<Vec<CapturedFrame>> {
    let mut s = ReplayStream::from_reader(Cursor::new(bytes))?;
    s.start()?;
    let mut v = Vec::new();
    while let Some(f) = s.next(Duration::ZERO)? {
        v.push(f);
    }
    Ok(v)
}

fn planes(f: &CapturedFrame) -> Option<Vec<Vec<u16>>> {
    match &f.video.as_ref()?.data {
        PixelData::Yuv16 { planes, .. } => Some(planes.iter().map(|p| p.to_vec()).collect()),
        _ => None,
    }
}

#[test]
fn a_recording_plays_back_exactly() {
    let (header, frames) = mock_frames(|c| {
        c.drop_seqs = vec![3, 4];
        c.signal_loss = Some((7, 2));
    });
    let back = play(record(header, &frames)).unwrap();
    assert_eq!(back.len(), frames.len());
    for (a, b) in frames.iter().zip(&back) {
        assert_eq!((a.seq, a.mode, &a.audio, a.timecode, &a.anc, a.flags), (b.seq, b.mode, &b.audio, b.timecode, &b.anc, b.flags));
        assert_eq!(planes(a), planes(b));
        assert_eq!(a.clocks.stream, b.clocks.stream);
    }
    assert_eq!(back.iter().find(|f| f.flags.dropped > 0).map(|f| f.flags.dropped), Some(2));
    assert!(back.iter().any(|f| f.flags.no_signal && f.video.is_none()));
}

#[test]
fn the_provider_plays_a_file() {
    let (header, frames) = mock_frames(|_| {});
    let path = std::env::temp_dir().join(format!("cfa4-replay-test-{}.cap", std::process::id()));
    std::fs::write(&path, record(header, &frames)).unwrap();
    let mut p = ReplayProvider::new(&path, "take1");
    assert_eq!(p.kind(), ProviderKind::Replay);
    assert!(matches!(p.available(), Availability::Ready { .. }));
    let d = p.devices().unwrap();
    assert_eq!((d.len(), d[0].capabilities.audio.max_channels), (1, 4));
    assert_eq!(p.poll_events().len(), 1);
    let input = InputConfig { connector: d[0].capabilities.inputs[0].clone(), mode: None, format: PixelFormat::Yuv10V210 };
    let mut s = p.open_input(&d[0].id, &input).unwrap();
    s.start().unwrap();
    let mut n = 0;
    while s.next(Duration::ZERO).unwrap().is_some() {
        n += 1;
    }
    assert_eq!((n, s.stats().received), (12, 12));
    let other = DeviceId { provider: ProviderKind::Replay, persistent: "x".into() };
    assert!(matches!(p.open_input(&other, &input), Err(CaptureError::DeviceNotFound(_))));
    let _ = std::fs::remove_file(&path);
    assert!(matches!(p.available(), Availability::Failed { .. }));
}

#[test]
fn damaged_files_are_errors() {
    let (header, frames) = mock_frames(|_| {});
    let good = record(header, &frames);
    // every cut inside the header or inside a record is an error; a cut at a record boundary is a shorter file
    for cut in [0, 1, 7, 20, 35, 37, 40, 100, good.len() - 1] {
        assert!(play(good[..cut].to_vec()).is_err(), "cut at {cut}");
    }
    let mut bad_magic = good.clone();
    bad_magic[0] = b'X';
    assert!(play(bad_magic).is_err());
    let mut bad_version = good.clone();
    bad_version[8] = 9;
    assert!(play(bad_version).is_err());
    // a record that claims more than the limit, and one that claims more than the file holds
    let mut huge = good[..HEADER].to_vec();
    huge.extend_from_slice(&u32::MAX.to_le_bytes());
    assert!(play(huge).is_err());
    let mut long = good[..HEADER].to_vec();
    long.extend_from_slice(&1000u32.to_le_bytes());
    long.extend_from_slice(&[0; 10]);
    assert!(play(long).is_err());
    // header with a zero frame rate or an enormous picture
    let mut zero_rate = good.clone();
    zero_rate[24..28].copy_from_slice(&0u32.to_le_bytes());
    assert!(play(zero_rate).is_err());
    let mut wide = good.clone();
    wide[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(play(wide).is_err());
}

#[test]
fn flipped_bytes_never_panic() {
    let (header, frames) = mock_frames(|c| c.frames = Some(3));
    let good = record(header, &frames);
    for i in (HEADER..good.len()).step_by(97) {
        let mut b = good.clone();
        b[i] ^= 0xFF;
        let _ = play(b);
    }
}

#[test]
fn the_writer_refuses_what_it_cannot_store() {
    let (header, frames) = mock_frames(|_| {});
    let mut w = ReplayWriter::new(Vec::new(), header).unwrap();
    let mut f = frames[0].clone();
    f.video = Some(VideoFrame::rgba8(2, 2, vec![0; 16]));
    assert!(w.write_frame(&f).is_err());
    let mut g = frames[0].clone();
    g.audio = Some(PcmBlock { sample_rate: 48000, channels: 4, bits: 24, interleaved: vec![0; 7] });
    assert!(w.write_frame(&g).is_err());
    assert!(ReplayWriter::new(Vec::new(), ReplayHeader { channels: 65, ..header }).is_err());
}

#[test]
fn a_stream_must_be_started() {
    let (header, frames) = mock_frames(|_| {});
    let mut s = ReplayStream::from_reader(Cursor::new(record(header, &frames))).unwrap();
    assert!(s.next(Duration::ZERO).is_err());
    s.start().unwrap();
    assert!(s.next(Duration::ZERO).unwrap().is_some());
    s.stop().unwrap();
    assert!(s.next(Duration::ZERO).is_err());
}
