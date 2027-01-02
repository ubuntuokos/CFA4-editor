//! The capture recorder backend of the ingest core (CFA4-DECKLINK-001 F1a.7).
//!
//! [`CaptureRecorder`] implements the core's [`Recorder`] trait on a `cfa4-capture` stream (a
//! DeckLink card, the mock or a replay). It writes one MXF OP1a file (ST 378) with uncompressed
//! v210 pictures (ST 384), 24-bit PCM of all captured channels, the start time code and one ANC
//! element per frame (ST 436). The core (state machine, extent view, events, recovery) is not
//! rewritten here.
//!
//! The recorder has no thread of its own: the caller (the I/O host, a test) drives it with
//! [`CaptureRecorder::pump`], so the order of events is exact and a test needs no clock.
//!
//! No silent loss: a frame the device dropped is filled by repeating the last picture with silent
//! audio, so audio and picture stay in step, and the report lists it in `lost`; what the file
//! cannot hold (markers) and what was left out (a format change) is listed as well.

use std::fs::File;
use std::io::BufWriter;
use std::path::{Path, PathBuf};

use cfa4_afd::AfdTrack;
use cfa4_anc::AncPacket;
use cfa4_capture::{CaptureError, CaptureStream, CapturedFrame, PcmBlock, VideoMode};
use cfa4_frame::{Chroma, PixelData};
use cfa4_ingest::contract::Container;
use cfa4_ingest::{RecordError, RecordHandle, RecordJob, RecordReport, Recorder};
use cfa4_mxf::{
    ColorSpace, FrameInfo, MxfWriter, PackageIds, Pattern, PictureCoding, PictureDesc, Rational, SoundDesc, StartTimecode, UncompressedLayout, WriterConfig,
};
use cfa4_time::Tick;

/// Opens the capture stream when a recording starts.
pub type OpenStream = Box<dyn FnMut() -> Result<Box<dyn CaptureStream>, CaptureError> + Send>;

/// Most audio channels in the file (the same limit as the mock and the DeckLink cards).
const MAX_CHANNELS: u16 = 16;

fn backend(e: impl std::fmt::Display) -> RecordError {
    RecordError::Backend(e.to_string())
}

/// What one [`CaptureRecorder::pump`] call did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pumped {
    /// Frames of the device taken (written or skipped).
    pub taken: u64,
    /// The device has no more frames (a replay or a mock with a frame limit).
    pub ended: bool,
}

struct Open {
    handle: RecordHandle,
    stream: Box<dyn CaptureStream>,
    target: String,
    writer: Option<MxfWriter<BufWriter<File>>>,
    mode: Option<VideoMode>,
    channels: u16,
    /// The last written picture, for filling dropped frames.
    last_picture: Option<Vec<u8>>,
    next_seq: Option<u64>,
    frames: u64,
    dropped: u64,
    filled: u64,
    skipped_mode: u64,
    markers: u64,
    had_anc: bool,
    had_timecode: bool,
    had_audio: bool,
    /// The AFD of the written frames (F3.4.2); written beside the file as `<name>.afd.json`.
    afd: AfdTrack,
    /// The caption distribution packets with the frame (of the file) they arrived in (F3.3);
    /// written beside the file as `<name>.mcc`. Bounded by [`MAX_CDPS`].
    cdps: Vec<(i64, AncPacket)>,
    cdps_dropped: u64,
    /// The time code of the first written frame, as a frame count (the frame 0 of the MCC file).
    first_timecode: Option<(i64, bool)>,
}

/// Most caption packets kept for the MCC side file (over a million frames, 9 hours at 30 Hz).
const MAX_CDPS: usize = 1 << 20;

/// The ingest backend for a capture device.
pub struct CaptureRecorder {
    open: OpenStream,
    active: Option<Open>,
    next_handle: u64,
}

impl CaptureRecorder {
    pub fn new(open: OpenStream) -> Self {
        Self { open, active: None, next_handle: 1 }
    }

    fn active(&mut self, h: RecordHandle) -> Result<&mut Open, RecordError> {
        self.active.as_mut().filter(|a| a.handle == h).ok_or(RecordError::UnknownHandle)
    }

    /// Takes up to `max` frames from the device and writes them. Returns when `max` frames are
    /// taken or the device has no more.
    pub fn pump(&mut self, h: RecordHandle, max: u64) -> Result<Pumped, RecordError> {
        let a = self.active(h)?;
        let mut out = Pumped::default();
        while out.taken < max {
            match a.stream.next(std::time::Duration::ZERO) {
                Ok(Some(frame)) => {
                    out.taken += 1;
                    a.write(frame)?;
                }
                Ok(None) => {
                    out.ended = true;
                    break;
                }
                Err(CaptureError::Timeout) => break,
                Err(CaptureError::NoSignal) => return Err(RecordError::SourceLost),
                Err(e) => return Err(backend(e)),
            }
        }
        Ok(out)
    }
}

impl Recorder for CaptureRecorder {
    fn start(&mut self, job: &RecordJob) -> Result<RecordHandle, RecordError> {
        if job.target.is_empty() {
            return Err(RecordError::InvalidJob("empty target".into()));
        }
        if job.container != Container::Mxf {
            return Err(RecordError::InvalidJob("the capture recorder writes MXF only".into()));
        }
        if job.video_tracks != 1 || job.audio_tracks > 1 {
            return Err(RecordError::InvalidJob("one video track and at most one audio track (all channels) are supported".into()));
        }
        if self.active.is_some() {
            return Err(RecordError::InvalidJob("a recording is already running".into()));
        }
        let mut stream = (self.open)().map_err(backend)?;
        stream.start().map_err(backend)?;
        let handle = RecordHandle(self.next_handle);
        self.next_handle = self.next_handle.saturating_add(1);
        self.active = Some(Open {
            handle,
            stream,
            target: job.target.clone(),
            writer: None,
            mode: None,
            channels: 0,
            last_picture: None,
            next_seq: None,
            frames: 0,
            dropped: 0,
            filled: 0,
            skipped_mode: 0,
            markers: 0,
            had_anc: false,
            had_timecode: false,
            had_audio: false,
            afd: AfdTrack::new(),
            cdps: Vec::new(),
            cdps_dropped: 0,
            first_timecode: None,
        });
        Ok(handle)
    }

    fn marker(&mut self, h: RecordHandle, _at: Tick, _label: &str) -> Result<(), RecordError> {
        // an MXF OP1a file has no marker track: counted and reported as lost
        self.active(h)?.markers += 1;
        Ok(())
    }

    fn stop(&mut self, h: RecordHandle) -> Result<RecordReport, RecordError> {
        self.active(h)?;
        let mut a = self.active.take().ok_or(RecordError::UnknownHandle)?;
        let stopped = a.stream.stop().map_err(backend);
        if let Some(w) = a.writer.take() {
            w.finish().map_err(backend)?.into_inner().map_err(|e| backend(e.error()))?.sync_all().map_err(backend)?;
        }
        stopped?;
        let mut preserved = Vec::new();
        if a.writer_was_used() {
            preserved.push("video".to_string());
            if a.had_audio {
                preserved.push("audio".into());
            }
            if a.had_timecode {
                preserved.push("timecode".into());
            }
            if a.had_anc {
                preserved.push("anc".into());
            }
        }
        let mut lost = Vec::new();
        if a.writer_was_used() {
            a.write_sidecars(&mut preserved, &mut lost);
        }
        if a.filled > 0 {
            lost.push(("dropped_frames".to_string(), format!("{} frame(s) filled with the last picture and silence", a.filled)));
        }
        if a.skipped_mode > 0 {
            lost.push(("format_change".to_string(), format!("{} frame(s) in another video mode were not written", a.skipped_mode)));
        }
        if a.markers > 0 {
            lost.push(("markers".to_string(), format!("{} marker(s): MXF OP1a has no marker track", a.markers)));
        }
        Ok(RecordReport { frames: a.frames, dropped: a.dropped, preserved, lost })
    }
}

impl Open {
    fn writer_was_used(&self) -> bool {
        self.frames > 0
    }

    fn write(&mut self, f: CapturedFrame) -> Result<(), RecordError> {
        let gap = match self.next_seq {
            Some(n) => f.seq.saturating_sub(n),
            None => 0,
        };
        self.next_seq = Some(f.seq.saturating_add(1));
        self.dropped = self.dropped.saturating_add(gap.max(u64::from(f.flags.dropped)));
        if f.flags.no_signal || f.video.is_none() {
            // no picture to write: a lost frame, filled like a dropped one
            return self.fill(1u64.saturating_add(gap));
        }
        if let Some(m) = self.mode
            && m != f.mode
        {
            self.skipped_mode += 1;
            return Ok(());
        }
        let video = f.video.as_ref().ok_or_else(|| backend("frame without a picture"))?;
        let PixelData::Yuv16 { planes, chroma: Chroma::C422, bits: 10, alpha: None } = &video.data else {
            return Err(RecordError::InvalidJob("the capture recorder takes 10-bit 4:2:2 pictures".into()));
        };
        let picture = UncompressedLayout::V210.pack(f.mode.width, f.mode.height, [planes[0].as_slice(), planes[1].as_slice(), planes[2].as_slice()]);
        if self.writer.is_none() {
            self.begin(&f)?;
        }
        if gap > 0 {
            self.fill(gap)?;
        }
        let channels = usize::from(self.channels);
        let pcm = pcm_bytes(f.audio.as_ref(), channels)?;
        self.had_audio |= f.audio.is_some();
        self.had_timecode |= f.timecode.is_some();
        self.had_anc |= !f.anc.is_empty();
        self.note_anc(&f);
        let anc = anc_element(&f);
        let w = self.writer.as_mut().ok_or_else(|| backend("no writer"))?;
        w.push_picture(&picture, FrameInfo::intra()).map_err(backend)?;
        if channels > 0 {
            w.push_sound(0, &pcm).map_err(backend)?;
        }
        w.push_anc(&anc).map_err(backend)?;
        self.last_picture = Some(picture);
        self.frames += 1;
        Ok(())
    }

    /// Takes the AFD and the captions of a frame that is being written (its file frame is
    /// `self.frames`).
    fn note_anc(&mut self, f: &CapturedFrame) {
        let frame = self.frames;
        self.afd.push(frame, f.anc.iter(), None);
        if self.first_timecode.is_none() {
            self.first_timecode = Some(f.timecode.map_or((0, false), |t| (timecode_frames(&t, f.mode), t.drop_frame)));
        }
        for p in f.anc.iter().filter(|p| cfa4_captions::anc::cdp(p).is_some()) {
            if self.cdps.len() >= MAX_CDPS {
                self.cdps_dropped += 1;
            } else {
                self.cdps.push((i64::try_from(frame).unwrap_or(i64::MAX), p.clone()));
            }
        }
    }

    /// The side files of the recording, written after the media file is closed: the AFD track
    /// and the MCC captions. Each is written atomically (a temporary name, then a rename); a
    /// file that cannot be written is listed in `lost`, never half written.
    fn write_sidecars(&self, preserved: &mut Vec<String>, lost: &mut Vec<(String, String)>) {
        let Some(mode) = self.mode else { return };
        if !self.afd.is_empty() {
            let json = self.afd.to_json((mode.rate_num, mode.rate_den));
            match write_atomic(&sidecar(&self.target, "afd.json"), json.as_bytes()) {
                Ok(()) => preserved.push("afd-sidecar".into()),
                Err(e) => lost.push(("afd_sidecar".into(), format!("the AFD side file could not be written: {e}"))),
            }
            if self.afd.truncated() {
                lost.push(("afd_changes".into(), format!("{} AFD change point(s) beyond the limit were not kept", self.afd.counters().dropped_changes)));
            }
        }
        if !self.cdps.is_empty() {
            let rate = cfa4_time::FrameRate::new(i64::from(mode.rate_num), i64::from(mode.rate_den));
            let (first, drop_frame) = self.first_timecode.unwrap_or((0, false));
            let frames = self.cdps.iter().map(|(n, p)| (n.saturating_add(first), p));
            match cfa4_captions::anc::mcc(frames, rate, drop_frame) {
                Some(text) => match write_atomic(&sidecar(&self.target, "mcc"), text.as_bytes()) {
                    Ok(()) => preserved.push("captions-sidecar".into()),
                    Err(e) => lost.push(("captions_sidecar".into(), format!("the MCC side file could not be written: {e}"))),
                },
                None => lost.push(("captions_sidecar".into(), "captions in the signal, but MCC has no time code rate for this frame rate".into())),
            }
            if self.cdps_dropped > 0 {
                lost.push(("captions_packets".into(), format!("{} caption packet(s) beyond the limit were not written to the MCC file", self.cdps_dropped)));
            }
        }
    }

    /// `n` frames of the last picture with silent audio and no ANC.
    fn fill(&mut self, n: u64) -> Result<(), RecordError> {
        let (Some(w), Some(p), Some(m)) = (self.writer.as_mut(), self.last_picture.as_ref(), self.mode) else {
            // nothing written yet: there is no picture to repeat
            return Ok(());
        };
        let channels = usize::from(self.channels);
        for _ in 0..n.min(1 << 20) {
            w.push_picture(p, FrameInfo::intra()).map_err(backend)?;
            if channels > 0 {
                let samples = silence_samples(&m, self.frames);
                w.push_sound(0, &vec![0u8; samples * channels * 3]).map_err(backend)?;
            }
            w.push_anc(&cfa4_mxf::anc_element(&[])).map_err(backend)?;
            self.frames += 1;
            self.filled += 1;
        }
        Ok(())
    }

    fn begin(&mut self, f: &CapturedFrame) -> Result<(), RecordError> {
        let m = f.mode;
        let rate = Rational { num: i32::try_from(m.rate_num).map_err(backend)?, den: i32::try_from(m.rate_den).map_err(backend)? };
        if m.interlaced {
            return Err(RecordError::InvalidJob("interlaced capture is not recorded yet".into()));
        }
        let channels = f.audio.as_ref().map_or(0, |a| a.channels).min(MAX_CHANNELS);
        let mut cfg = WriterConfig::new(Pattern::Op1a, rate, PackageIds::from_seed(&self.target, &self.target));
        let mut pic = PictureDesc::new(PictureCoding::Uncompressed { layout: UncompressedLayout::V210 }, m.width, m.height);
        pic.color = ColorSpace::Rec709;
        cfg.picture = Some(pic);
        if channels > 0 {
            cfg.sound = vec![SoundDesc { sample_rate: f.audio.as_ref().map_or(48_000, |a| a.sample_rate), channels: u32::from(channels), bits: 24 }];
        }
        cfg.anc = true;
        cfg.timecode = f.timecode.map(|t| StartTimecode { frames: timecode_frames(&t, m), rate, drop_frame: t.drop_frame });
        let file = File::create(&self.target).map_err(backend)?;
        self.writer = Some(MxfWriter::new(BufWriter::new(file), cfg).map_err(backend)?);
        self.mode = Some(m);
        self.channels = channels;
        Ok(())
    }
}

/// The side file of a recording: the media file's name with its extension replaced.
fn sidecar(target: &str, extension: &str) -> PathBuf {
    Path::new(target).with_extension(extension)
}

/// Writes `bytes` to `path` through a temporary name in the same folder, so a reader never sees a
/// half-written file and a failed write leaves nothing behind.
fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".part");
    let tmp = PathBuf::from(tmp);
    let result = std::fs::write(&tmp, bytes).and_then(|()| std::fs::rename(&tmp, path));
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Little-endian 24-bit PCM from the block (low `bits` significant bits per sample; 32-bit
/// samples keep their top 24 bits). A frame without audio gives nothing to push.
fn pcm_bytes(a: Option<&PcmBlock>, channels: usize) -> Result<Vec<u8>, RecordError> {
    let Some(a) = a else { return Ok(Vec::new()) };
    if usize::from(a.channels) != channels {
        return Err(RecordError::InvalidJob("the number of audio channels changed during the recording".into()));
    }
    let mut out = Vec::with_capacity(a.interleaved.len().saturating_mul(3));
    for &s in &a.interleaved {
        let v = if a.bits > 24 { s >> (u32::from(a.bits) - 24).min(31) } else { s };
        out.extend_from_slice(&v.to_le_bytes()[..3]);
    }
    Ok(out)
}

/// Samples of frame `n` at 48 kHz in the exact cadence of the mode.
fn silence_samples(m: &VideoMode, n: u64) -> usize {
    let total = |k: u64| (u128::from(k) * 48_000 * u128::from(m.rate_den) / u128::from(m.rate_num.max(1))) as u64;
    usize::try_from(total(n + 1) - total(n)).unwrap_or(0)
}

/// The ANC element of a frame (one per frame, also when empty, so they stay paired with pictures).
fn anc_element(f: &CapturedFrame) -> Vec<u8> {
    let wrapping = if f.mode.interlaced { 0x01 } else { 0x04 };
    let packets: Vec<cfa4_mxf::AncPacket> = f
        .anc
        .iter()
        .map(|p| {
            let payload = p.payload();
            let mut words = vec![p.did, p.sdid, u8::try_from(payload.len()).unwrap_or(u8::MAX)];
            words.extend_from_slice(payload);
            cfa4_mxf::AncPacket { line: p.location.line, wrapping, coding: 4, words }
        })
        .collect();
    cfa4_mxf::anc_element(&packets)
}

/// The frame count of a time code (SMPTE 12M, drop frame at 29.97 and 59.94 Hz).
fn timecode_frames(t: &cfa4_capture::FrameTimecode, m: VideoMode) -> i64 {
    let fps = i64::from(m.rate_num.div_ceil(m.rate_den.max(1)).max(1));
    let minutes = i64::from(t.hours) * 60 + i64::from(t.minutes);
    let mut n = (minutes * 60 + i64::from(t.seconds)) * fps + i64::from(t.frames);
    if t.drop_frame {
        let drop = fps / 15;
        n -= drop * (minutes - minutes / 10);
    }
    n.max(0)
}

#[cfg(test)]
mod tests;
