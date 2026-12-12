//! FFmpeg as the second opinion of Media QC (plan `MEDIA-QC-FFMPEG-KERESZTELLENORZES`, X2).
//!
//! `cfa4-qc` (layer L3) defines the [`cfa4_qc::crosscheck::CrossCheck`] trait and does not know
//! FFmpeg; this crate (L5) implements it and [`crate::register`] hands it over, so the callers of
//! the media-backend registration need no second call (ADR 0005). The router names the work
//! `qc.crosscheck` ([`TASK_ID`]; `routing.toml`), and FFmpeg takes it only when it is compiled in,
//! registered and switched on.
//!
//! The engine only *reads*: it lists the streams it finds, decodes the first video stream to
//! count the pictures, and decodes the first audio stream into CFA4's own loudness meter
//! (`cfa4_audio_dsp`), so a difference between the two numbers is a difference between the
//! decoders. Every call into FFmpeg runs under `catch_unwind` (`crate::guarded`).

use std::path::Path;
use std::sync::atomic::AtomicBool;

use cfa4_media::SharedReader;
use cfa4_qc::crosscheck::{CrossCheck, ForeignFacts, ForeignKind, ForeignStream};

use crate::{MediaInfo, StreamKind};

/// The router task of this work (`[compute.task."qc.crosscheck"]` in `routing.toml`).
pub const TASK_ID: &str = "qc.crosscheck";

/// FFmpeg, registered with `cfa4_qc::crosscheck::register` by [`crate::register`].
#[derive(Debug, Default, Clone, Copy)]
pub struct FfmpegCrossCheck;

impl CrossCheck for FfmpegCrossCheck {
    fn version(&self) -> String {
        crate::probe().map(|s| s.version).unwrap_or_default()
    }

    fn unavailable(&self) -> Option<String> {
        if !crate::compiled_in() {
            return Some("this build of CFA4 was made without the FFmpeg backend".into());
        }
        if !crate::registered() {
            return Some(format!("no usable FFmpeg (GPL-3 build, {} or later) was found", crate::min_version_text()));
        }
        if !crate::enabled() {
            return Some("the FFmpeg backend is switched off in Settings ▸ Media Backends".into());
        }
        None
    }

    fn analyse(&self, path: &str, _reader: SharedReader, cancel: &AtomicBool) -> Result<ForeignFacts, String> {
        analyse_path(Path::new(path), cancel).map_err(|e| e.to_string())
    }
}

/// Reads `path` through FFmpeg: streams, duration, decoded pictures and loudness.
pub fn analyse_path(path: &Path, cancel: &AtomicBool) -> Result<ForeignFacts, crate::Error> {
    if !crate::enabled() {
        return Err(crate::Error::Disabled);
    }
    // without the `ffmpeg` feature `discover` reports that, and nothing is read
    let info = crate::discover(path)?;
    #[cfg_attr(not(feature = "ffmpeg"), allow(unused_mut))]
    let mut facts = facts_from(&info);
    #[cfg(feature = "ffmpeg")]
    {
        let has_video = info.streams.iter().any(|s| matches!(s.kind, StreamKind::Video { .. }));
        let audio = info.streams.iter().find_map(|s| match s.kind {
            StreamKind::Audio { channels, sample_rate } => Some((channels, sample_rate)),
            _ => None,
        });
        let path = crate::checked_path(path)?;
        if has_video {
            let p = path.clone();
            facts.video_frames = crate::guarded(move || scan::count_pictures(&p, cancel))?;
        }
        if let Some((channels, rate)) = audio {
            let p = path.clone();
            facts.integrated_lufs = crate::guarded(move || scan::loudness(&p, channels, rate, cancel))?;
        }
    }
    #[cfg(not(feature = "ffmpeg"))]
    let _ = cancel;
    Ok(facts)
}

/// The streams and duration of a [`MediaInfo`] as the QC reads them.
fn facts_from(info: &MediaInfo) -> ForeignFacts {
    let streams = info
        .streams
        .iter()
        .map(|s| match &s.kind {
            StreamKind::Video { width, height, .. } => ForeignStream {
                kind: ForeignKind::Video,
                codec: s.codec.clone(),
                width: Some(*width),
                height: Some(*height),
                channels: None,
                sample_rate: None,
            },
            StreamKind::Audio { channels, sample_rate } => ForeignStream {
                kind: ForeignKind::Audio,
                codec: s.codec.clone(),
                width: None,
                height: None,
                channels: Some(*channels),
                sample_rate: Some(*sample_rate),
            },
            StreamKind::Subtitle => {
                ForeignStream { kind: ForeignKind::Subtitle, codec: s.codec.clone(), width: None, height: None, channels: None, sample_rate: None }
            }
            StreamKind::Other => {
                ForeignStream { kind: ForeignKind::Other, codec: s.codec.clone(), width: None, height: None, channels: None, sample_rate: None }
            }
        })
        .collect();
    ForeignFacts { streams, duration_ms: info.duration.map(|d| d.seconds() * 1000.0), video_frames: None, integrated_lufs: None }
}

#[cfg(feature = "ffmpeg")]
mod scan {
    use std::path::Path;
    use std::sync::atomic::{AtomicBool, Ordering};

    use cfa4_audio_dsp::loudness::LoudnessMeter;
    use rsmedia::{DecoderBuilder, MediaType, PixelFormat, SampleFormat};

    use crate::{Error, backend};

    fn media(context: &str, e: impl std::fmt::Display) -> Error {
        Error::Media(format!("{context}: {e}"))
    }

    /// Pictures FFmpeg's decoder delivers for the first video stream (sequential decode, no
    /// seeking). `None` when the run was cancelled.
    pub(super) fn count_pictures(path: &Path, cancel: &AtomicBool) -> Result<Option<u64>, Error> {
        let mut reader = backend::open_reader(path)?;
        // gray: the picture itself is not looked at, only that it was decoded
        let mut decoder =
            DecoderBuilder::new(MediaType::VIDEO).with_pix_fmt(PixelFormat::GRAY8).build_from_reader(&reader).map_err(|e| media("video decoder", e))?;
        let mut count = 0u64;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            match decoder.decode::<u8>(&mut reader).map_err(|e| media("video decoding", e))? {
                Some(_) => count = count.saturating_add(1),
                None => return Ok(Some(count)),
            }
        }
    }

    /// Integrated loudness (LUFS) of the first audio stream, decoded by FFmpeg and measured by
    /// CFA4's meter; −∞ when nothing passed the gate. `None` when the run was cancelled.
    pub(super) fn loudness(path: &Path, channels: u32, rate: u32, cancel: &AtomicBool) -> Result<Option<f64>, Error> {
        let channels = channels.clamp(1, 32);
        let rate = if (1..=768_000).contains(&rate) { rate } else { 48_000 };
        let mut reader = backend::open_reader(path)?;
        let mut decoder = DecoderBuilder::new(MediaType::AUDIO)
            .with_sample_fmt(SampleFormat::FLTP)
            .with_filters(vec![rsmedia::filter::audio::resample(channels, rate, SampleFormat::FLTP)])
            .build_from_reader(&reader)
            .map_err(|e| media("audio decoder", e))?;
        let mut meter = LoudnessMeter::new(f64::from(rate), channels as usize);
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let Some(frame) = decoder.decode::<f32>(&mut reader).map_err(|e| media("audio decoding", e))? else { break };
            let planes = frame.data.as_planes().ok_or_else(|| Error::Media("FFmpeg audio frame is not planar".into()))?;
            let slices: Vec<Vec<f32>> = planes.iter().take(channels as usize).map(|p| p.iter().copied().collect()).collect();
            if slices.len() == channels as usize {
                let refs: Vec<&[f32]> = slices.iter().map(Vec::as_slice).collect();
                meter.process(&refs);
            }
        }
        Ok(Some(meter.integrated()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_time::Tick;

    #[test]
    fn streams_and_duration_become_facts() {
        let info = MediaInfo {
            container: "mov,mp4,m4a,3gp,3g2,mj2".into(),
            duration: Some(Tick::from_units(2, 1)),
            streams: vec![
                crate::StreamInfo {
                    index: 0,
                    kind: StreamKind::Video { width: 320, height: 180, pixel_format: "yuv420p".into(), frame_rate: Some((25, 1)) },
                    codec: "h264".into(),
                },
                crate::StreamInfo { index: 1, kind: StreamKind::Audio { channels: 2, sample_rate: 48_000 }, codec: "aac".into() },
                crate::StreamInfo { index: 2, kind: StreamKind::Other, codec: "bin_data".into() },
            ],
        };
        let f = facts_from(&info);
        assert_eq!(f.duration_ms, Some(2000.0));
        assert_eq!(f.streams.len(), 3);
        assert_eq!((f.streams[0].kind, f.streams[0].width, f.streams[0].height), (ForeignKind::Video, Some(320), Some(180)));
        assert_eq!((f.streams[1].kind, f.streams[1].channels, f.streams[1].sample_rate), (ForeignKind::Audio, Some(2), Some(48_000)));
        assert_eq!(f.streams[2].kind, ForeignKind::Other);
        assert!(f.video_frames.is_none() && f.integrated_lufs.is_none());
    }

    #[test]
    fn without_the_backend_the_engine_says_why_and_never_panics() {
        let cancel = AtomicBool::new(false);
        let r = analyse_path(Path::new("/nonexistent/file.mp4"), &cancel);
        assert!(r.is_err(), "no file, no facts");
        let engine = FfmpegCrossCheck;
        let reader: SharedReader = std::sync::Arc::new(cfa4_media::reader::MemReader(Vec::new().into()));
        let e = engine.analyse("/nonexistent/file.mp4", reader, &cancel).err().unwrap_or_default();
        assert!(!e.is_empty());
    }
}
