//! H.266/VVC in the editor (CFA4-VVC-001 VVC-04): seek, scrubbing and frame stepping on the
//! decoded picture (VVC-TEST-006), picture and sound on one clock (VVC-TEST-007) and a long
//! session of seeks that must not leak decoders or memory (VVC-TEST-016). The pictures are
//! compared bit for bit with FFmpeg's native `vvc` decoder.
//!
//! Needs `scripts/dev/vvc-decoder.py build` and `fixtures` and an FFmpeg with the `vvc` decoder
//! (`scripts/dev/fetch-ffmpeg.sh`); otherwise the tests report SKIPPED (a failure under
//! `CFA4_REQUIRE_VVC_ORACLE=1`).

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use cfa4_codecs::vvc_external::{self, VvcAnnexBSource};
use cfa4_frame::{PixelData, VideoFrame};
use cfa4_media::{FrameRequest, MediaSource};

const REQUIRE_ENV: &str = "CFA4_REQUIRE_VVC_ORACLE";
const FIXTURE: &str = "testsrc-330x202-24f-ip8.266";
const FRAMES: usize = 24;
/// Audio frames per video frame: 48 kHz at 24 fps.
const AUDIO_PER_FRAME: usize = 2000;

fn skip(ctx: &str, reason: &str) {
    if std::env::var(REQUIRE_ENV).is_ok_and(|v| matches!(v.trim(), "1" | "true" | "yes" | "on")) {
        panic!("{ctx}: {reason}, and {REQUIRE_ENV}=1 forbids skipping VVC oracle tests");
    }
    eprintln!("SKIPPED ({ctx}): {reason}");
}

fn root() -> PathBuf {
    cfa4_testkit::workspace_root()
}

fn helper() -> Option<PathBuf> {
    if let Some(p) = vvc_external::configured_helper() {
        return Some(p);
    }
    let exe = root().join("target/vvc-decoder/bin/cfa4-vvc-decode");
    exe.is_file().then_some(exe)
}

fn ffmpeg() -> Option<PathBuf> {
    let mut cands: Vec<PathBuf> = std::env::var_os("CFA4_FFMPEG").map(PathBuf::from).into_iter().collect();
    if let Ok(dir) = std::fs::read_dir("/opt/cfa4") {
        let mut v: Vec<PathBuf> = dir.flatten().map(|e| e.path().join("bin/ffmpeg")).collect();
        v.sort();
        cands.extend(v.into_iter().rev());
    }
    cands.push(PathBuf::from("ffmpeg"));
    cands.into_iter().find(|p| {
        Command::new(p).args(["-hide_banner", "-decoders"]).output().is_ok_and(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.contains(" vvc ")))
    })
}

fn fixture(name: &str) -> Option<PathBuf> {
    let p = root().join("target/fixtures/vvc").join(name);
    p.is_file().then_some(p)
}

fn oracle_frames(ff: &Path, input: &Path, w: usize, h: usize) -> Vec<Vec<u8>> {
    let out = Command::new(ff).args(["-v", "error", "-i"]).arg(input).args(["-f", "rawvideo", "-pix_fmt", "yuv420p10le", "-"]).output().unwrap();
    assert!(out.status.success(), "ffmpeg: {}", String::from_utf8_lossy(&out.stderr));
    let size = (w * h + 2 * w.div_ceil(2) * h.div_ceil(2)) * 2;
    assert!(out.stdout.len().is_multiple_of(size), "{} bytes of oracle output", out.stdout.len());
    out.stdout.chunks(size).map(<[u8]>::to_vec).collect()
}

fn packed(f: &VideoFrame) -> Vec<u8> {
    match &f.data {
        PixelData::Yuv8 { planes, .. } => planes.iter().flat_map(|p| p.iter().copied()).collect(),
        PixelData::Yuv16 { planes, .. } => planes.iter().flat_map(|p| p.iter().flat_map(|v| v.to_le_bytes())).collect(),
        _ => panic!("unexpected pixel data"),
    }
}

/// An MP4 from an Annex B stream: VVC samples in decoding order (composition offsets from the
/// picture order counts, negative for the leading pictures) and, if `audio`, a mono 16-bit PCM
/// track at 48 kHz whose sample `n` is `n % 20000 - 10000`: the value says where the sample is.
fn mux_mp4(annexb: &[u8], audio: bool) -> Vec<u8> {
    use cfa4_isobmff::{Brand, Mp4Writer, PcmConfig, SampleEntry, TrackConfig, WriteSample, WriterOptions};
    let aus = cfa4_vvc::annexb_access_units(annexb);
    let order = cfa4_vvc::poc::presentation_order(&aus).unwrap();
    let mut rank = vec![0usize; aus.len()];
    for (r, &i) in order.iter().enumerate() {
        rank[i] = r;
    }
    let is_param = |n: &[u8]| cfa4_vvc::NalHeader::parse(n).is_ok_and(|h| matches!(h.nal_type, cfa4_vvc::NalType::Sps | cfa4_vvc::NalType::Pps));
    let params: Vec<Vec<u8>> = aus[0].nals.iter().filter(|n| is_param(n)).map(|n| n.to_vec()).collect();
    let sps = aus[0].nals.iter().find_map(|n| cfa4_vvc::Sps::parse(n).ok()).unwrap();
    let (w, h) = sps.cropped_size().unwrap();
    let mut vvcc = vec![0u8; 4];
    vvcc.extend(cfa4_vvc::VvcConfig::build(4, &params).unwrap());
    let mut mux = Mp4Writer::new(std::io::Cursor::new(Vec::new()), WriterOptions::new(Brand::Mp4)).unwrap();
    let t = mux.add_track(TrackConfig::new(SampleEntry::vvc(vvcc, w as u16, h as u16), 24_000)).unwrap();
    let a = audio.then(|| {
        let cfg = PcmConfig { bits: 16, float: false, big_endian: false, signed: true, channels: 1, sample_rate: 48_000.0 };
        mux.add_track(TrackConfig::new(SampleEntry::pcm(cfg), 48_000)).unwrap()
    });
    for (i, au) in aus.iter().enumerate() {
        let data: Vec<u8> = au.nals.iter().filter(|n| !is_param(n)).flat_map(|n| (n.len() as u32).to_be_bytes().into_iter().chain(n.iter().copied())).collect();
        let s = WriteSample { data: &data, duration: 1000, composition_offset: (rank[i] as i32 - i as i32) * 1000, is_sync: au.is_random_access() };
        mux.write_sample(t, s).unwrap();
        if let Some(a) = a {
            let pcm: Vec<u8> = (i * AUDIO_PER_FRAME..(i + 1) * AUDIO_PER_FRAME).flat_map(|n| (((n % 20_000) as i32 - 10_000) as i16).to_le_bytes()).collect();
            mux.write_sample(a, WriteSample { data: &pcm, duration: AUDIO_PER_FRAME as u32, composition_offset: 0, is_sync: true }).unwrap();
        }
    }
    mux.finish().unwrap().into_inner()
}

/// A tiny deterministic generator for scrub positions.
struct Lcg(u64);
impl Lcg {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % n
    }
}

struct Setup {
    helper: PathBuf,
    want: Vec<Vec<u8>>,
    raw: Vec<u8>,
}

fn setup(ctx: &str) -> Option<Setup> {
    let (Some(helper), Some(ff)) = (helper(), ffmpeg()) else {
        skip(ctx, "helper (scripts/dev/vvc-decoder.py build) or FFmpeg with vvc missing");
        return None;
    };
    let Some(path) = fixture(FIXTURE) else {
        skip(ctx, "fixtures missing (scripts/dev/vvc-decoder.py fixtures)");
        return None;
    };
    let want = oracle_frames(&ff, &path, 330, 202);
    assert_eq!(want.len(), FRAMES);
    Some(Setup { helper, want, raw: std::fs::read(path).unwrap() })
}

fn annex_b(s: &Setup) -> VvcAnnexBSource {
    let reader: cfa4_media::SharedReader = Arc::new(cfa4_media::reader::MemReader(s.raw.clone().into()));
    VvcAnnexBSource::open("scrub.266", reader, s.helper.clone()).unwrap()
}

fn mp4(s: &Setup, audio: bool) -> cfa4_media::SharedSource {
    vvc_external::set_helper(Some(s.helper.clone()));
    cfa4_codecs::open_bytes("scrub.mp4", mux_mp4(&s.raw, audio).into()).unwrap()
}

fn check(src: &dyn MediaSource, want: &[Vec<u8>], i: usize, what: &str) {
    let rate = src.info().video.clone().unwrap().frame_rate;
    let f = src.video_frame(FrameRequest::full(rate.tick_of(i as i64))).unwrap();
    assert!(packed(&f) == want[i], "{what}: frame {i} differs from FFmpeg");
}

/// VVC-TEST-006: stepping (forward, backward), jumping to random frames, the first and the last
/// frame, a request past the end and a repeat of the same frame all give the picture FFmpeg gives,
/// for the raw stream and for MP4.
#[test]
fn seek_scrub_and_frame_step_are_exact() {
    let Some(s) = setup("vvc_editing::seek_scrub_and_frame_step_are_exact") else { return };
    let sources: Vec<(&str, Box<dyn MediaSource>)> = vec![
        ("annex b", Box::new(annex_b(&s))),
        ("mp4", {
            let m = mp4(&s, false);
            Box::new(Shared(m))
        }),
    ];
    for (what, src) in &sources {
        for i in 0..FRAMES {
            check(src.as_ref(), &s.want, i, what);
        }
        for i in (0..FRAMES).rev() {
            check(src.as_ref(), &s.want, i, what);
        }
        let mut rng = Lcg(6);
        for _ in 0..150 {
            check(src.as_ref(), &s.want, rng.below(FRAMES), what);
        }
        // the ends, a repeat, and past the end (the last frame stays)
        for i in [0, FRAMES - 1, FRAMES - 1, 0, 0] {
            check(src.as_ref(), &s.want, i, what);
        }
        let rate = src.info().video.clone().unwrap().frame_rate;
        let late = src.video_frame(FrameRequest::full(rate.tick_of(FRAMES as i64 + 40))).unwrap();
        assert!(packed(&late) == s.want[FRAMES - 1], "{what}: a request past the end must show the last frame");
        // negative time clamps to the first frame
        let early = src.video_frame(FrameRequest::full(cfa4_time::Tick::ZERO - rate.tick_of(5))).unwrap();
        assert!(packed(&early) == s.want[0], "{what}: a request before the start must show the first frame");
    }
}

struct Shared(cfa4_media::SharedSource);
impl MediaSource for Shared {
    fn info(&self) -> &cfa4_media::MediaInfo {
        self.0.info()
    }
    fn video_frame(&self, req: FrameRequest) -> Result<Arc<VideoFrame>, cfa4_media::MediaError> {
        self.0.video_frame(req)
    }
    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> Result<cfa4_frame::AudioBuffer, cfa4_media::MediaError> {
        self.0.audio(start, frames, sample_rate)
    }
}

/// VVC-TEST-007: the sound that belongs to frame `i` (its first sample is `i * 2000`) comes with
/// the picture of frame `i`, wherever the playhead jumps, also over the leading pictures whose
/// decoding order differs from the presentation order.
#[test]
fn picture_and_sound_stay_on_one_clock() {
    let Some(s) = setup("vvc_editing::picture_and_sound_stay_on_one_clock") else { return };
    let src = mp4(&s, true);
    let info = src.info().clone();
    assert!(info.audio().is_some(), "the PCM track is not seen: {info:?}");
    let rate = info.video.clone().unwrap().frame_rate;
    let mut rng = Lcg(7);
    let order: Vec<usize> = (0..FRAMES).chain((0..60).map(|_| rng.below(FRAMES))).collect();
    for i in order {
        check(src.as_ref(), &s.want, i, "mp4 with audio");
        // the audio of frame i, asked in sample frames at 48 kHz from the clip start
        let start = (i * AUDIO_PER_FRAME) as i64;
        let a = src.audio(start, 480, 48_000).unwrap();
        assert_eq!(a.sample_rate, 48_000);
        let ch = a.channels.first().expect("a channel");
        assert_eq!(ch.len(), 480);
        for (k, v) in ch.iter().enumerate() {
            let want = (((start as usize + k) % 20_000) as i32 - 10_000) as f32 / 32768.0;
            assert!((v - want).abs() < 1e-6, "frame {i}: audio sample {k} is {v}, want {want}");
        }
        let _ = rate;
    }
}

/// VVC-TEST-016: a long session of seeks (several thousand, mixed with steps) keeps working, stays
/// exact, and holds on to a bounded number of decoders and bytes.
#[test]
fn a_long_session_of_seeks_does_not_leak() {
    let Some(s) = setup("vvc_editing::a_long_session_of_seeks_does_not_leak") else { return };
    let src = mp4(&s, true);
    // the count is process-wide and the other tests run at the same time: what matters is that it
    // does not grow with the number of seeks, so the bound is the one seen after the first seeks
    let mut bound = None;
    let mut rng = Lcg(16);
    let mut peak_bytes = 0;
    for n in 0..4000usize {
        // mostly scrubbing, runs of playback in between
        let i = if n % 7 < 3 { (n / 7 + n) % FRAMES } else { rng.below(FRAMES) };
        check(src.as_ref(), &s.want, i, "long session");
        if n % 250 == 0 {
            peak_bytes = peak_bytes.max(cfa4_codecs::gop::cached_bytes());
            let live = cfa4_codecs::gop::live_decoders();
            let bound = *bound.get_or_insert(live.max(1) + 2);
            assert!(live <= bound, "decoders pile up: {live} (bound {bound})");
        }
    }
    peak_bytes = peak_bytes.max(cfa4_codecs::gop::cached_bytes());
    assert!(peak_bytes < 256 << 20, "the cache holds {peak_bytes} bytes");
    cfa4_codecs::gop::release_idle();
}
