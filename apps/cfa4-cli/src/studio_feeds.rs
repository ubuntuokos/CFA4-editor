//! Moving pictures for the live studio host (CFA4-LIVE-STUDIO-001 S1b).
//!
//! A media source and the live graphics source change every frame, so the host cannot get them
//! as one picture file. Each gets a frame ring of its own (`cfa4_obs::ring::create_sized`, a
//! private file in the layer directory) that this side keeps writing straight RGBA frames to;
//! the host shows the newest frame of every feed before each program frame
//! (`cfa4_obs::scene::Feeds`).
//!
//! - [`MediaFeed`]: a thread plays a video file with CFA4's decoders (the media pool's opener) on
//!   its own clock, from the start again at the end when looping, and drops frames when decoding
//!   falls behind instead of slowing down.
//! - [`LiveFeed`]: the C10 live graphics program, drawn on the engine's thread by the serve loop
//!   (`cfa4_engine::live::program_picture`), one frame per program frame; transparent while
//!   nothing is on air.
//!
//! A feed's thread never takes the engine down: a panic in a decoder ends that feed only.

use cfa4_media::{FrameRequest, SharedSource};
use cfa4_obs::ring::{self, RingWriter};
use cfa4_obs::{Frame, PixelFormat};
use cfa4_time::Tick;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// A frame of `width × height` straight RGBA pixels for a feed ring.
fn rgba_frame(width: u32, height: u32, rgba: Vec<u8>, pts_ns: u64) -> Frame {
    Frame { width, height, stride: width * 4, format: PixelFormat::Rgba8, pts_ns, data: rgba }
}

fn checked_side(what: &str, w: u32, h: u32) -> Result<(), String> {
    let ok = |v: u32| (cfa4_obs::MIN_SIDE..=cfa4_obs::MAX_SIDE).contains(&v);
    if ok(w) && ok(h) { Ok(()) } else { Err(format!("{what}: {w}x{h} is outside {}..={} pixels", cfa4_obs::MIN_SIDE, cfa4_obs::MAX_SIDE)) }
}

/// A video file playing into a frame ring.
pub struct MediaFeed {
    pub ring: PathBuf,
    pub width: u32,
    pub height: u32,
    /// The ring of the file's sound; `None` for a silent file.
    pub sound: Option<PathBuf>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    sound_thread: Option<std::thread::JoinHandle<()>>,
}

impl MediaFeed {
    /// Starts playing `source` (its first video stream) into a new ring in `dir`.
    pub fn start(dir: &Path, name: &str, source: SharedSource, looping: bool) -> Result<Self, String> {
        let info = source.info();
        let v = info.video.as_ref().ok_or_else(|| format!("{name} has no video"))?;
        let (width, height) = (v.width, v.height);
        checked_side(name, width, height)?;
        let rate = v.frame_rate;
        let duration = info.duration;
        let ring = ring::create_sized(dir, width, height).map_err(|e| e.to_string())?;
        let mut writer = match RingWriter::open(&ring, 1) {
            Ok(w) => w,
            Err(e) => {
                ring::remove(&ring);
                return Err(e.to_string());
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let stop2 = stop.clone();
        let label = name.to_owned();
        let has_sound = !info.audio_streams.is_empty();
        let sound_source = source.clone();
        let thread = std::thread::Builder::new().name("cfa4-studio-media".into()).spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| play(&*source, &mut writer, (width, height), rate, duration, looping, &stop2));
            if std::panic::catch_unwind(run).is_err() {
                log::warn!("live studio: playing {label} failed; the source stops");
            }
        });
        let thread = match thread {
            Ok(t) => t,
            Err(e) => {
                ring::remove(&ring);
                return Err(format!("starting the player: {e}"));
            }
        };
        // a sound that cannot start leaves the picture playing
        let mut feed = Self { ring, width, height, sound: None, stop, thread: Some(thread), sound_thread: None };
        if has_sound && let Err(e) = feed.start_sound(dir, name, sound_source, duration, looping) {
            log::warn!("live studio: the sound of {name}: {e}");
        }
        Ok(feed)
    }

    fn start_sound(&mut self, dir: &Path, name: &str, source: SharedSource, duration: Tick, looping: bool) -> Result<(), String> {
        let path = ring::create_sound(dir).map_err(|e| e.to_string())?;
        let mut writer = match RingWriter::open(&path, 1) {
            Ok(w) => w,
            Err(e) => {
                ring::remove(&path);
                return Err(e.to_string());
            }
        };
        let stop = self.stop.clone();
        let label = name.to_owned();
        let thread = std::thread::Builder::new().name("cfa4-studio-sound".into()).spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| play_sound(&*source, &mut writer, duration, looping, &stop));
            if std::panic::catch_unwind(run).is_err() {
                log::warn!("live studio: playing the sound of {label} failed; it stops");
            }
        });
        match thread {
            Ok(t) => {
                (self.sound, self.sound_thread) = (Some(path), Some(t));
                Ok(())
            }
            Err(e) => {
                ring::remove(&path);
                Err(format!("starting the player: {e}"))
            }
        }
    }
}

impl Drop for MediaFeed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        if let Some(t) = self.sound_thread.take() {
            let _ = t.join();
        }
        if let Some(sound) = &self.sound {
            ring::remove(sound);
        }
        ring::remove(&self.ring);
    }
}

/// The sound player: 20 ms chunks of stereo, each written when it is due on the wall clock (the
/// picture's player starts at the same moment), from the start again when looping.
fn play_sound(source: &dyn cfa4_media::MediaSource, writer: &mut RingWriter, duration: Tick, looping: bool, stop: &AtomicBool) {
    let total = i64::try_from(i128::from(duration.0) * i128::from(ring::SOUND_RATE) / i128::from(cfa4_time::TICKS_PER_SECOND)).unwrap_or(i64::MAX).max(1);
    let chunk = ring::SOUND_CHUNK;
    let start = Instant::now();
    let mut k = 0u64;
    while !stop.load(Ordering::SeqCst) {
        let samples = k.saturating_mul(chunk as u64);
        let due = Duration::from_nanos(samples.saturating_mul(1_000_000_000) / u64::from(ring::SOUND_RATE));
        let now = start.elapsed();
        if now < due {
            std::thread::sleep((due - now).min(Duration::from_millis(50)));
            continue;
        }
        k += 1;
        // far behind (a slow decoder, a suspended machine): drop, do not burst
        if now.saturating_sub(due) > Duration::from_millis(200) {
            continue;
        }
        let at = i64::try_from(samples).unwrap_or(i64::MAX);
        if !looping && at >= total {
            return;
        }
        let buffer = match source.audio(at % total, chunk, ring::SOUND_RATE) {
            Ok(b) => b,
            Err(e) => {
                log::debug!("live studio: decoding sound at sample {at}: {e}");
                continue;
            }
        };
        let frame = Frame {
            width: 16,
            height: 16,
            stride: 64,
            format: PixelFormat::Bgra8,
            pts_ns: u64::try_from(due.as_nanos()).unwrap_or(u64::MAX),
            data: vec![0; 1024],
        };
        let extras = ring::Extras { audio: Some(stereo_s32(&buffer.channels, chunk)), ..Default::default() };
        if writer.write_with(&frame, &extras).is_err() {
            return;
        }
    }
}

/// `frames` interleaved stereo 32-bit sample frames of planar sound: the first two channels, a mono
/// one on both sides, silence where there is nothing.
fn stereo_s32(channels: &[Vec<f32>], frames: usize) -> cfa4_obs::Audio {
    let left = channels.first();
    let right = channels.get(1).or(left);
    let mut data = Vec::with_capacity(frames * 8);
    for i in 0..frames {
        for side in [left, right] {
            let v = side.and_then(|c| c.get(i)).copied().filter(|v| v.is_finite()).unwrap_or(0.0).clamp(-1.0, 1.0);
            data.extend_from_slice(&((f64::from(v) * f64::from(i32::MAX)) as i32).to_le_bytes());
        }
    }
    cfa4_obs::Audio { channels: 2, format: cfa4_obs::AudioFormat::S32, data }
}

/// The player: the frame due on the wall clock, decoded and written; frames that are late are
/// skipped. Ends when `stop` is set (or, without looping, holds the last frame).
fn play(
    source: &dyn cfa4_media::MediaSource,
    writer: &mut RingWriter,
    (width, height): (u32, u32),
    rate: cfa4_time::FrameRate,
    duration: Tick,
    looping: bool,
    stop: &AtomicBool,
) {
    let fd = rate.frame_duration().0.max(1);
    let frames = (duration.0 / fd).max(1);
    let start = Instant::now();
    let mut shown: Option<i64> = None;
    let mut failures = 0u32;
    while !stop.load(Ordering::SeqCst) {
        let elapsed = Tick(i64::try_from(start.elapsed().as_nanos() * cfa4_time::TICKS_PER_SECOND as u128 / 1_000_000_000).unwrap_or(i64::MAX));
        let n = rate.frame_at(elapsed);
        let index = if looping { n.rem_euclid(frames) } else { n.min(frames - 1) };
        if shown != Some(index) {
            let t = rate.tick_of(index);
            match source.video_frame(FrameRequest::full(t)) {
                Ok(f) if f.width == width && f.height == height => {
                    let rgba = f.to_rgba8();
                    if rgba.len() == width as usize * height as usize * 4 {
                        let pts = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
                        if writer.write(&rgba_frame(width, height, rgba, pts)).is_err() {
                            return;
                        }
                    }
                    failures = 0;
                }
                Ok(f) => log::debug!("live studio: a {}x{} frame in a {width}x{height} video, skipped", f.width, f.height),
                Err(e) => {
                    failures += 1;
                    if failures == 1 || failures.is_multiple_of(100) {
                        log::warn!("live studio: decoding frame {index}: {e}");
                    }
                }
            }
            shown = Some(index);
        }
        // until the next frame is due (short sleeps: `stop` is seen quickly)
        let next = rate.tick_of(n + 1);
        let now = Tick(i64::try_from(start.elapsed().as_nanos() * cfa4_time::TICKS_PER_SECOND as u128 / 1_000_000_000).unwrap_or(i64::MAX));
        let wait_ns = (next.0 - now.0).max(0) as u128 * 1_000_000_000 / cfa4_time::TICKS_PER_SECOND as u128;
        std::thread::sleep(Duration::from_nanos(u64::try_from(wait_ns).unwrap_or(0).clamp(1_000_000, 50_000_000)));
    }
}

/// An ST 2110-20 video stream from the network feeding a frame ring (ST 2110 plan, phase T3): the
/// stream's receiver threads (`cfa4_st2110::net::Stream`) put the images together, and a thread of
/// ours turns each complete one into RGBA and writes it to the ring. A frame that arrived damaged
/// (lost packets) is not shown: the previous one stays, and the loss is in the receiver's counters.
pub struct St2110Feed {
    pub ring: PathBuf,
    pub width: u32,
    pub height: u32,
    stream: Arc<cfa4_st2110::net::Stream>,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

impl St2110Feed {
    /// Joins the stream the SDP describes and starts feeding a new ring in `dir`.
    pub fn start(dir: &Path, sdp: &str, link_offset_us: u32) -> Result<Self, String> {
        let (format, legs) = cfa4_st2110::net::from_sdp(sdp, std::net::Ipv4Addr::UNSPECIFIED).map_err(|e| e.to_string())?;
        cfa4_st2110::rgba::check(&format).map_err(|e| e.to_string())?;
        checked_side("the ST 2110 stream", format.width, format.height)?;
        let link_offset = if link_offset_us == 0 { cfa4_st2110::receiver::DEFAULT_LINK_OFFSET_US } else { u64::from(link_offset_us) };
        let stream = Arc::new(cfa4_st2110::net::Stream::start(format.clone(), &legs, link_offset).map_err(|e| e.to_string())?);
        let (width, height) = (format.width, format.height);
        let ring = ring::create_sized(dir, width, height).map_err(|e| e.to_string())?;
        let mut writer = match RingWriter::open(&ring, 1) {
            Ok(w) => w,
            Err(e) => {
                ring::remove(&ring);
                return Err(e.to_string());
            }
        };
        let stop = Arc::new(AtomicBool::new(false));
        let (stop2, stream2) = (stop.clone(), stream.clone());
        let thread = std::thread::Builder::new().name("cfa4-studio-st2110".into()).spawn(move || {
            let run = std::panic::AssertUnwindSafe(|| show_stream(&stream2, &format, &mut writer, &stop2));
            if std::panic::catch_unwind(run).is_err() {
                log::warn!("live studio: showing an ST 2110 stream failed; the source stops");
            }
        });
        let thread = match thread {
            Ok(t) => t,
            Err(e) => {
                ring::remove(&ring);
                return Err(format!("starting the ST 2110 feed: {e}"));
            }
        };
        Ok(Self { ring, width, height, stream, stop, thread: Some(thread) })
    }

    /// The receiver's counters (packets, losses, duplicates, images shown).
    pub fn stats(&self) -> cfa4_st2110::net::StreamStats {
        self.stream.stats()
    }
}

impl Drop for St2110Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        ring::remove(&self.ring);
    }
}

/// Takes the images the stream makes and writes the complete ones as RGBA frames; ends when `stop`
/// is set, or when the ring cannot be written.
fn show_stream(stream: &cfa4_st2110::net::Stream, format: &cfa4_st2110::VideoFormat, writer: &mut RingWriter, stop: &AtomicBool) {
    let start = Instant::now();
    let mut reported = false;
    while !stop.load(Ordering::SeqCst) {
        let Some(image) = stream.take_image() else {
            std::thread::sleep(Duration::from_millis(2));
            continue;
        };
        if !image.complete {
            continue;
        }
        let rgba = cfa4_st2110::rows_to_planes(format, &image.data).and_then(|p| cfa4_st2110::rgba::to_rgba8(format, &p));
        match rgba {
            Ok(rgba) => {
                let pts = u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX);
                if writer.write(&rgba_frame(format.width, format.height, rgba, pts)).is_err() {
                    return;
                }
            }
            Err(e) => {
                // a format this build cannot show: say so once, keep receiving (the counters still run)
                if !reported {
                    log::warn!("live studio: an ST 2110 picture cannot be shown: {e}");
                    reported = true;
                }
            }
        }
    }
}

/// The live graphics program feeding a frame ring, drawn on the engine's thread.
pub struct LiveFeed {
    pub ring: PathBuf,
    pub width: u32,
    pub height: u32,
    writer: RingWriter,
    interval: Duration,
    last: Option<Instant>,
    /// A transparent frame was written last (nothing on air): not repeated.
    blank: bool,
    start: Instant,
}

impl LiveFeed {
    /// A ring in `dir` for program pictures of `width × height`, written at most once per
    /// `interval` (the host's frame interval).
    pub fn new(dir: &Path, width: u32, height: u32, interval: Duration) -> Result<Self, String> {
        checked_side("live graphics", width, height)?;
        let ring = ring::create_sized(dir, width, height).map_err(|e| e.to_string())?;
        let writer = match RingWriter::open(&ring, 1) {
            Ok(w) => w,
            Err(e) => {
                ring::remove(&ring);
                return Err(e.to_string());
            }
        };
        Ok(Self { ring, width, height, writer, interval, last: None, blank: false, start: Instant::now() })
    }

    /// Whether a frame is due.
    pub fn due(&self) -> bool {
        self.last.is_none_or(|t| t.elapsed() >= self.interval)
    }

    /// Writes the program picture (`None`: nothing on air, a transparent frame once). A picture
    /// of another size is refused (`Err`): the program changed size and the feed is rebuilt.
    pub fn write(&mut self, picture: Option<(Vec<u8>, u32, u32)>) -> Result<(), String> {
        self.last = Some(Instant::now());
        let pts = u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        let (rgba, blank) = match picture {
            Some((rgba, w, h)) => {
                if (w, h) != (self.width, self.height) || rgba.len() != w as usize * h as usize * 4 {
                    return Err(format!("the program is {w}x{h} now, the feed {}x{}", self.width, self.height));
                }
                (rgba, false)
            }
            None if self.blank => return Ok(()),
            None => (vec![0u8; self.width as usize * self.height as usize * 4], true),
        };
        self.writer.write(&rgba_frame(self.width, self.height, rgba, pts)).map_err(|e| e.to_string())?;
        self.blank = blank;
        Ok(())
    }
}

impl Drop for LiveFeed {
    fn drop(&mut self) {
        ring::remove(&self.ring);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_obs::ring::RingReader;

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-feeds-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&d).expect("dir");
        d
    }

    #[test]
    fn the_live_feed_writes_pictures_and_one_blank() {
        let d = dir("live");
        let mut f = LiveFeed::new(&d, 20, 16, Duration::from_millis(10)).expect("feed");
        let r = RingReader::open(&f.ring).expect("reader");
        assert!(f.due());
        f.write(None).expect("blank");
        f.write(None).expect("blank again");
        assert_eq!(r.latest_seq().expect("seq"), 1, "a blank frame is written once");
        f.write(Some((vec![7; 20 * 16 * 4], 20, 16))).expect("picture");
        let got = r.latest().expect("read").expect("frame");
        assert_eq!((got.seq, got.frame.format, got.frame.data[0]), (2, PixelFormat::Rgba8, 7));
        assert!(f.write(Some((vec![0; 30 * 16 * 4], 30, 16))).is_err(), "another size");
        assert!(LiveFeed::new(&d, 4, 16, Duration::ZERO).is_err());
        let ring = f.ring.clone();
        drop(f);
        assert!(!ring.exists(), "the ring goes with the feed");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// An SDP of a 64×16 10-bit 4:2:2 BT.709 stream to `127.0.0.1:port`.
    fn sdp(port: u16) -> String {
        format!(
            "v=0\r\no=- 1 1 IN IP4 127.0.0.1\r\ns=t\r\nt=0 0\r\nm=video {port} RTP/AVP 96\r\nc=IN IP4 127.0.0.1\r\n\
a=rtpmap:96 raw/90000\r\n\
a=fmtp:96 sampling=YCbCr-4:2:2; width=64; height=16; exactframerate=50; depth=10; TCS=SDR; colorimetry=BT709; PM=2110GPM; SSN=ST2110-20:2017; TP=2110TPN\r\n\
a=ts-refclk:ptp=IEEE1588-2008:00-00-00-FF-FE-00-00-01:127\r\na=mediaclk:direct=0\r\n"
        )
    }

    #[test]
    fn an_st2110_stream_becomes_rgba_frames_in_a_ring() {
        use cfa4_st2110::video::{Colorimetry, Depth, FrameRate, Sampling};
        use cfa4_st2110::{Packetizer, Planes, VideoFormat, planes_to_rows};
        let d = dir("st2110");
        let port = {
            let s = std::net::UdpSocket::bind("127.0.0.1:0").expect("port");
            s.local_addr().expect("addr").port()
        };
        let feed = St2110Feed::start(&d, &sdp(port), 0).expect("feed");
        assert_eq!((feed.width, feed.height), (64, 16));
        let reader = RingReader::open(&feed.ring).expect("reader");
        // white: Y 940, Cb = Cr = 512 (10-bit narrow range)
        let f = VideoFormat::progressive(Sampling::YCbCr422, Depth::D10, 64, 16, FrameRate::new(50, 1).expect("rate"), Colorimetry::Bt709);
        let planes = Planes { width: 64, height: 16, planes: vec![vec![940; 64 * 16], vec![512; 32 * 16], vec![512; 32 * 16]] };
        let image = planes_to_rows(&f, &planes).expect("rows");
        let mut p = Packetizer::new(f, 96, 7, 1).expect("packetizer");
        let tx = std::net::UdpSocket::bind("127.0.0.1:0").expect("tx");
        let until = Instant::now() + Duration::from_secs(10);
        let got = loop {
            // a frame every 20 ms until the first picture is in the ring
            p.packetize(&image, 0, false, |dg| {
                tx.send_to(dg, ("127.0.0.1", port)).expect("send");
            })
            .expect("packetize");
            std::thread::sleep(Duration::from_millis(20));
            if let Some(g) = reader.latest().expect("read") {
                break g;
            }
            assert!(Instant::now() < until, "no frame in the ring: {:?}", feed.stats());
        };
        assert_eq!((got.frame.width, got.frame.height, got.frame.format), (64, 16, PixelFormat::Rgba8));
        assert_eq!(&got.frame.data[..4], &[255, 255, 255, 255]);
        let ring = feed.ring.clone();
        drop(feed);
        assert!(!ring.exists(), "the ring goes with the feed");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_st2110_stream_that_cannot_be_shown_or_read_is_an_error_at_the_start() {
        let d = dir("st2110-bad");
        let port = 40_000;
        assert!(St2110Feed::start(&d, "v=0\r\n", 0).is_err());
        let pq = sdp(port).replace("TCS=SDR", "TCS=PQ");
        let e = St2110Feed::start(&d, &pq, 0).err().expect("PQ is refused");
        assert!(e.contains("PQ"), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn planar_sound_becomes_interleaved_stereo() {
        let mono = stereo_s32(&[vec![1.0, f32::NAN]], 3);
        assert_eq!((mono.channels, mono.sample_frames()), (2, 3));
        let samples: Vec<i32> = mono.data.chunks_exact(4).map(|b| i32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect();
        assert_eq!(samples, [i32::MAX, i32::MAX, 0, 0, 0, 0]);
    }
}
