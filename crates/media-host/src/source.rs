//! [`MediaSource`] that decodes in `cfa4-media-host`. A host crash is [`MediaError::Decode`].

use std::path::Path;
use std::sync::{Arc, Mutex};

use cfa4_frame::{AudioBuffer, VideoFrame};
use cfa4_media::{FrameRequest, MediaError, MediaInfo, MediaSource, Result, SharedSource};
use cfa4_time::Tick;

use crate::client::{Host, locate};

/// Opens `path` in a new confined media host.
pub fn open_isolated(path: &Path) -> Result<SharedSource> {
    let program = locate().ok_or_else(|| MediaError::Unsupported("cfa4-media-host was not found".into()))?;
    let mut host = Host::spawn(&program).map_err(|e| MediaError::Decode(e.to_string()))?;
    let reply = host.open(path).map_err(|e| MediaError::Decode(e.to_string()))?;
    let info: MediaInfo = serde_json::from_value(reply.info.unwrap_or(serde_json::Value::Null)).map_err(|e| MediaError::Decode(format!("host info: {e}")))?;
    Ok(Arc::new(RemoteSource { info, host: Mutex::new(host) }))
}

/// Registers an isolated fallback under `id` (`ffmpeg` or `gstreamer`) so a C parser crash stays
/// in the host. The built-in openers still run first.
pub fn register_isolated_fallback(id: &'static str, name: &'static str, video: &'static [&'static str], audio: &'static [&'static str]) {
    if locate().is_none() {
        return;
    }
    cfa4_media::fallback::register_fallback(cfa4_media::Fallback { id, name, video_extensions: video, audio_extensions: audio, open: fallback_open });
}

fn fallback_open(path: &Path) -> Result<SharedSource> {
    open_isolated(path)
}

struct RemoteSource {
    info: MediaInfo,
    host: Mutex<Host>,
}

impl MediaSource for RemoteSource {
    fn info(&self) -> &MediaInfo {
        &self.info
    }

    fn video_frame(&self, req: FrameRequest) -> Result<Arc<VideoFrame>> {
        let mut host = self.host.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        host.frame(req.time.0).map(Arc::new).map_err(|e| MediaError::Decode(e.to_string()))
    }

    fn audio(&self, start: i64, frames: usize, sample_rate: u32) -> Result<AudioBuffer> {
        let frames = u32::try_from(frames).map_err(|_| MediaError::Decode("audio request is too large".into()))?;
        let mut host = self.host.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        host.audio(start, frames, sample_rate).map_err(|e| MediaError::Decode(e.to_string()))
    }
}

// Tick is used through req.time.0; keep the import honest if FrameRequest changes.
const _: fn(Tick) -> i64 = |t| t.0;
