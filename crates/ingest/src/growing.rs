//! A growing file as the editor reads it (plan CFA4-TV-INGEST-RUNDOWN-001, IN-2): a media source
//! that refuses what the recorder has not durably written yet with a controlled
//! [`MediaError::NotYet`], never a made-up picture, a hang or a crash.

use std::sync::Arc;

use cfa4_frame::{AudioBuffer, VideoFrame};
use cfa4_media::{FrameRequest, MediaError, MediaInfo, MediaSource, ObjectAudio, Result, SharedSource};
use cfa4_time::Tick;

use crate::contract::SharedExtent;

/// A [`SharedSource`] as a concrete type, so [`GrowingSource`] can wrap what the media pool holds.
pub struct Shared(pub SharedSource);

impl MediaSource for Shared {
    fn info(&self) -> &MediaInfo {
        self.0.info()
    }
    fn video_frame(&self, req: FrameRequest) -> Result<Arc<VideoFrame>> {
        self.0.video_frame(req)
    }
    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> Result<AudioBuffer> {
        self.0.audio(start, frames, sample_rate)
    }
    fn audio_stream(&self, stream: usize, start: i64, frames: usize, sample_rate: u32) -> Result<AudioBuffer> {
        self.0.audio_stream(stream, start, frames, sample_rate)
    }
    fn carrier(&self) -> Option<SharedSource> {
        self.0.carrier()
    }
    fn set_dnx_conventions(&self, ffmpeg: Option<bool>) {
        self.0.set_dnx_conventions(ffmpeg);
    }
    fn dnx_ffmpeg_detected(&self) -> Option<bool> {
        self.0.dnx_ffmpeg_detected()
    }
    fn missing_keys(&self) -> Vec<String> {
        self.0.missing_keys()
    }
    fn object_audio(&self, start: i64, frames: usize) -> Option<Result<ObjectAudio>> {
        self.0.object_audio(start, frames)
    }
}

/// `src` limited to what `extent` says is durable, as a source the media pool can hold.
pub fn guard(src: SharedSource, extent: SharedExtent) -> SharedSource {
    Arc::new(GrowingSource::new(Shared(src), extent))
}

/// `inner` limited to what `extent` says is durable.
pub struct GrowingSource<S: MediaSource> {
    inner: S,
    extent: SharedExtent,
}

impl<S: MediaSource> GrowingSource<S> {
    pub fn new(inner: S, extent: SharedExtent) -> Self {
        GrowingSource { inner, extent }
    }
}

impl<S: MediaSource> MediaSource for GrowingSource<S> {
    fn info(&self) -> &MediaInfo {
        self.inner.info()
    }

    fn video_frame(&self, req: FrameRequest) -> Result<Arc<VideoFrame>> {
        let ext = self.extent.view();
        if !ext.covers(req.time) {
            return Err(MediaError::NotYet(format!("picture at {} ticks, recorded up to {}", req.time.0, ext.available().0)));
        }
        self.inner.video_frame(req)
    }

    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> Result<AudioBuffer> {
        self.audio_stream(0, start, frames, sample_rate)
    }

    fn audio_stream(&self, stream: usize, start: i64, frames: usize, sample_rate: u32) -> Result<AudioBuffer> {
        if sample_rate > 0 {
            let end = start.saturating_add(i64::try_from(frames).unwrap_or(i64::MAX));
            let end = Tick::from_units(end, i64::from(sample_rate));
            let ext = self.extent.view();
            if end > ext.available() {
                return Err(MediaError::NotYet(format!("audio to {} ticks, recorded up to {}", end.0, ext.available().0)));
            }
        }
        self.inner.audio_stream(stream, start, frames, sample_rate)
    }

    /// The Auro-3D carrier is the same file, so it is held to the same boundary.
    fn carrier(&self) -> Option<SharedSource> {
        self.inner.carrier().map(|c| guard(c, self.extent.clone()))
    }
    fn set_dnx_conventions(&self, ffmpeg: Option<bool>) {
        self.inner.set_dnx_conventions(ffmpeg);
    }
    fn dnx_ffmpeg_detected(&self) -> Option<bool> {
        self.inner.dnx_ffmpeg_detected()
    }
    fn missing_keys(&self) -> Vec<String> {
        self.inner.missing_keys()
    }
    fn object_audio(&self, start: i64, frames: usize) -> Option<Result<ObjectAudio>> {
        self.inner.object_audio(start, frames)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_media::MediaInfo;

    struct Fake(MediaInfo);

    impl MediaSource for Fake {
        fn info(&self) -> &MediaInfo {
            &self.0
        }
        fn video_frame(&self, _: FrameRequest) -> Result<Arc<VideoFrame>> {
            Ok(Arc::new(VideoFrame::rgba8(2, 2, vec![0; 16])))
        }
        fn audio(&self, _: i64, frames: usize, sr: u32) -> Result<AudioBuffer> {
            Ok(AudioBuffer::silence(sr, 1, frames))
        }
    }

    fn fake() -> Fake {
        Fake(
            serde_json::from_value(serde_json::json!({
                "name": "x", "kind": "Movie", "duration": 0, "video": null, "audio": null, "container": "mkv", "start_timecode": null
            }))
            .unwrap_or_else(|_| panic!("fixture")),
        )
    }

    #[test]
    fn reads_past_the_boundary_are_not_yet_and_inside_are_served() {
        let ext = SharedExtent::new();
        let g = GrowingSource::new(fake(), ext.clone());
        assert!(matches!(g.video_frame(FrameRequest::full(Tick(10))), Err(MediaError::NotYet(_))));
        ext.publish(Tick(cfa4_time::TICKS_PER_SECOND), 25);
        assert!(g.video_frame(FrameRequest::full(Tick(10))).is_ok());
        assert!(matches!(g.video_frame(FrameRequest::full(Tick(cfa4_time::TICKS_PER_SECOND))), Err(MediaError::NotYet(_))));
        assert!(g.audio(0, 48_000, 48_000).is_ok(), "exactly one second is inside");
        assert!(matches!(g.audio(0, 48_001, 48_000), Err(MediaError::NotYet(_))));
        ext.publish(Tick(1), 1);
        assert_eq!(g.extent.view().available(), Tick(cfa4_time::TICKS_PER_SECOND), "never moves back");
    }
}
