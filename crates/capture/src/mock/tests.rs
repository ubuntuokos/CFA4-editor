use super::*;

fn small(name: &str) -> MockConfig {
    let mut c = MockConfig::new(name);
    c.mode = VideoMode { width: 64, height: 32, rate_num: 25, rate_den: 1, interlaced: false };
    c.frames = Some(10);
    c
}

fn open(cfg: MockConfig) -> Box<dyn CaptureStream> {
    let mut p = MockProvider::new(cfg.clone());
    let id = DeviceId { provider: ProviderKind::Mock, persistent: cfg.name.clone() };
    let input = InputConfig { connector: connector(), mode: None, format: PixelFormat::Yuv10V210 };
    let mut s = p.open_input(&id, &input).expect("open");
    s.start().expect("start");
    s
}

fn all(mut s: Box<dyn CaptureStream>) -> Vec<CapturedFrame> {
    let mut v = Vec::new();
    while let Some(f) = s.next(Duration::ZERO).expect("next") {
        v.push(f);
    }
    v
}

#[test]
fn the_provider_lists_one_device_and_announces_it_once() {
    let mut p = MockProvider::new(small("a"));
    assert_eq!(p.kind(), ProviderKind::Mock);
    assert!(matches!(p.available(), Availability::Ready { .. }));
    let d = p.devices().unwrap();
    assert_eq!(d.len(), 1);
    assert!(d[0].capabilities.anc.input);
    assert_eq!(p.poll_events().len(), 1);
    assert!(p.poll_events().is_empty());
    let other = DeviceId { provider: ProviderKind::Mock, persistent: "nope".into() };
    let input = InputConfig { connector: connector(), mode: None, format: PixelFormat::Yuv10V210 };
    assert!(matches!(p.open_input(&other, &input), Err(CaptureError::DeviceNotFound(_))));
    assert!(p.open_output(&d[0].id, &OutputConfig { connector: connector(), mode: d[0].capabilities.modes[0].mode, format: PixelFormat::Yuv10V210 }).is_err());
}

#[test]
fn the_same_configuration_gives_the_same_frames() {
    let a = all(open(small("a")));
    let b = all(open(small("a")));
    assert_eq!(a.len(), 10);
    for (x, y) in a.iter().zip(&b) {
        assert_eq!((x.seq, &x.audio, x.timecode, &x.anc), (y.seq, &y.audio, y.timecode, &y.anc));
        assert_eq!(x.video.as_ref().map(|v| v.pts), y.video.as_ref().map(|v| v.pts));
    }
    assert_eq!(a[3].seq, 3);
    assert_eq!(a[3].video.as_ref().map(|v| (v.width, v.height)), Some((64, 32)));
}

#[test]
fn audio_follows_the_exact_cadence() {
    let ntsc = VideoMode { width: 64, height: 32, rate_num: 30000, rate_den: 1001, interlaced: false };
    let counts: Vec<u64> = (0..10).map(|n| audio_samples(&ntsc, n)).collect();
    assert!(counts.iter().all(|c| *c == 1601 || *c == 1602), "{counts:?}");
    assert_eq!(counts[..5].iter().sum::<u64>(), 8008);
    assert_eq!(counts[5..].iter().sum::<u64>(), 8008);
    let pal = VideoMode { rate_num: 50, rate_den: 1, ..ntsc };
    assert!((0..100).all(|n| audio_samples(&pal, n) == 960));
    let mut c = small("a");
    c.channels = 16;
    let f = all(open(c));
    assert!(f.iter().all(|f| f.audio.as_ref().is_some_and(|a| a.interleaved.len() == 1920 * 16)));
    assert!(f[0].audio.as_ref().is_some_and(|a| a.interleaved.iter().all(|v| (-0x80_0000..0x80_0000).contains(v))));
}

#[test]
fn time_code_runs_and_drops_frames_correctly() {
    let pal = VideoMode { width: 64, height: 32, rate_num: 25, rate_den: 1, interlaced: false };
    let tc = timecode_at(&pal, (1, 0, 0, 0), false, 25 * 3600);
    assert_eq!((tc.hours, tc.minutes, tc.seconds, tc.frames), (2, 0, 0, 0));
    let ntsc = VideoMode { rate_num: 30000, rate_den: 1001, ..pal };
    // frame 1800 is the first of minute 1: 00:01:00;02 in drop frame
    let tc = timecode_at(&ntsc, (0, 0, 0, 0), true, 1800);
    assert_eq!((tc.minutes, tc.seconds, tc.frames, tc.drop_frame), (1, 0, 2, true));
    // every tenth minute keeps its frames: frame 17982 is 00:10:00;00
    let tc = timecode_at(&ntsc, (0, 0, 0, 0), true, 17982);
    assert_eq!((tc.minutes, tc.seconds, tc.frames), (10, 0, 0));
    // an hour of drop frame is 107892 frames
    let tc = timecode_at(&ntsc, (0, 0, 0, 0), true, 107_892);
    assert_eq!((tc.hours, tc.minutes, tc.seconds, tc.frames), (1, 0, 0, 0));
}

#[test]
fn drops_a_signal_loss_and_a_format_change_are_reported() {
    let mut c = small("a");
    c.drop_seqs = vec![2, 3];
    c.signal_loss = Some((5, 2));
    c.format_change = Some((8, VideoMode { width: 96, height: 32, rate_num: 25, rate_den: 1, interlaced: false }));
    let f = all(open(c));
    let seqs: Vec<u64> = f.iter().map(|f| f.seq).collect();
    assert_eq!(seqs, vec![0, 1, 4, 5, 6, 7, 8, 9]);
    assert_eq!(f[2].flags.dropped, 2);
    assert!(f.iter().filter(|f| f.flags.dropped > 0).count() == 1);
    assert!(f[3].flags.no_signal && f[3].video.is_none() && f[4].flags.no_signal);
    assert!(!f[5].flags.no_signal && f[5].video.is_some());
    let changed = f.iter().find(|f| f.flags.format_changed).expect("format change");
    assert_eq!((changed.seq, changed.mode.width), (8, 96));
}

#[test]
fn stats_count_what_happened() {
    let mut c = small("a");
    c.drop_seqs = vec![1];
    let mut s = open(c);
    while s.next(Duration::ZERO).unwrap().is_some() {}
    assert_eq!((s.stats().received, s.stats().dropped), (9, 1));
}

#[test]
fn hostile_configurations_are_errors() {
    let bad = |f: fn(&mut MockConfig)| {
        let mut c = small("a");
        f(&mut c);
        MockProvider::new(c).devices().is_err()
    };
    assert!(bad(|c| c.mode.width = 0));
    assert!(bad(|c| c.mode.width = 63));
    assert!(bad(|c| c.mode.height = MAX_EDGE + 1));
    assert!(bad(|c| c.mode.rate_den = 0));
    assert!(bad(|c| c.channels = 0));
    assert!(bad(|c| c.channels = MAX_CHANNELS + 1));
    assert!(bad(|c| c.drop_frame = true));
    assert!(bad(|c| c.format_change = Some((3, VideoMode { width: 0, ..c.mode }))));
}

#[test]
fn a_stream_must_be_started_and_can_stop() {
    let mut p = MockProvider::new(small("a"));
    let id = DeviceId { provider: ProviderKind::Mock, persistent: "a".into() };
    let input = InputConfig { connector: connector(), mode: None, format: PixelFormat::Yuv10V210 };
    let mut s = p.open_input(&id, &input).unwrap();
    assert!(s.next(Duration::ZERO).is_err());
    s.start().unwrap();
    assert!(s.next(Duration::ZERO).unwrap().is_some());
    s.stop().unwrap();
    assert!(s.next(Duration::ZERO).is_err());
}
