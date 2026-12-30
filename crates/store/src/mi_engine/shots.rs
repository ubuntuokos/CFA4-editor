//! The shot detector of the index (CFA4-MEDIA-INTELLIGENCE-001 F2, plan L7): an adapter from
//! `cfa4_render::scene` (frame signatures and cut rules) to [`cfa4_mi::ShotDetector`].
//!
//! The file is opened with the CFA4 readers, every frame is decoded at reduced size and compared
//! with the previous one, exactly like `clip.sceneEditDetection` does for a timeline clip; the
//! render crate and that command stay unchanged. The result is the media time of the first frame
//! of each new shot. Everything a file reports is hostile until checked: the frame count is
//! bounded, a frame that cannot be decoded ends the scan with an error, and the cancel flag is
//! read before every frame.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_frame::VideoFrame;
use cfa4_media::{FrameRequest, MediaKind};
use cfa4_mi::{MiError, ShotDetector};
use cfa4_render::scene::{SceneDetector, SceneOptions};
use cfa4_time::Tick;

/// The longest side of the analysed frames, in pixels (speed; the measure needs no detail).
const ANALYSIS_WIDTH: f64 = 256.0;
/// A file with more frames than this is not scanned (two hours at 60 fps is about 430 000).
pub const MAX_FRAMES: i64 = 2_000_000;

/// Finds the shots of a media file with the CFA4 readers and the render crate's scene detector.
#[derive(Clone, Copy, Debug, Default)]
pub struct RenderShotDetector {
    options: SceneOptions,
}

impl RenderShotDetector {
    /// With the default sensitivity (50) and shortest shot (6 frames), as the editor command.
    pub fn new() -> Self {
        Self::default()
    }
}

impl ShotDetector for RenderShotDetector {
    fn cuts(&self, path: &str, cancel: &AtomicBool) -> Result<Vec<Tick>, MiError> {
        let source = cfa4_media::open_path(Path::new(path), &[]).map_err(|e| MiError::Unavailable(format!("{path}: {e}")))?;
        let info = source.info();
        let Some(video) = info.video.as_ref().filter(|_| info.kind != MediaKind::Still) else {
            return Ok(Vec::new());
        };
        let scale = (ANALYSIS_WIDTH / f64::from(video.width.max(1))).min(1.0) as f32;
        let mut fetch =
            |time: Tick| source.video_frame(FrameRequest { time, scale }).map_err(|e| MiError::Unavailable(format!("{path}: decoding at {}: {e}", time.0)));
        scan(info.duration, video.frame_rate.frame_duration(), &self.options, cancel, &mut fetch)
    }
}

/// Compare consecutive frames of `[0, duration)` and return the media time of the first frame of
/// every new shot. `fetch` returns the frame shown at a media time.
fn scan(
    duration: Tick,
    frame: Tick,
    options: &SceneOptions,
    cancel: &AtomicBool,
    fetch: &mut dyn FnMut(Tick) -> Result<Arc<VideoFrame>, MiError>,
) -> Result<Vec<Tick>, MiError> {
    if duration.0 <= 0 || frame.0 <= 0 {
        return Ok(Vec::new());
    }
    let count = duration.0 / frame.0 + i64::from(duration.0 % frame.0 != 0);
    if count > MAX_FRAMES {
        return Err(MiError::BadFacts("the file has too many frames to scan"));
    }
    let mut detector = SceneDetector::new();
    let mut times = Vec::with_capacity(usize::try_from(count).unwrap_or(0));
    for k in 0..count {
        if cancel.load(Ordering::Relaxed) {
            return Err(MiError::Cancelled);
        }
        // `k < count <= MAX_FRAMES` and `frame` is a real frame length: the product stays below
        // `duration + frame`, but is saturated anyway
        let time = Tick(k.saturating_mul(frame.0));
        let picture = fetch(time)?;
        detector.push_rgba(&picture.to_rgba8(), picture.width as usize, picture.height as usize);
        times.push(time);
    }
    Ok(detector.cuts(options).into_iter().filter_map(|i| times.get(i).copied()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(rgb: [u8; 3]) -> Arc<VideoFrame> {
        let px: Vec<u8> = (0..16 * 16).flat_map(|_| [rgb[0], rgb[1], rgb[2], 255]).collect();
        Arc::new(VideoFrame::rgba8(16, 16, px))
    }

    const FRAME: Tick = Tick(10);

    /// Frames of 12 each: red, then blue from frame 12, then green from frame 24.
    fn film(time: Tick) -> Result<Arc<VideoFrame>, MiError> {
        Ok(match time.0 / FRAME.0 {
            0..=11 => solid([200, 20, 20]),
            12..=23 => solid([20, 20, 200]),
            _ => solid([20, 200, 20]),
        })
    }

    #[test]
    fn the_cuts_are_the_first_frames_of_the_new_shots_in_media_time() {
        let opt = SceneOptions::default();
        let cuts = scan(Tick(360), FRAME, &opt, &AtomicBool::new(false), &mut film).expect("scan");
        assert_eq!(cuts, vec![Tick(120), Tick(240)]);
    }

    #[test]
    fn a_still_or_empty_file_has_no_cuts_and_a_huge_one_is_refused() {
        let opt = SceneOptions::default();
        let none = AtomicBool::new(false);
        assert!(scan(Tick(0), FRAME, &opt, &none, &mut film).expect("empty").is_empty());
        assert!(scan(Tick(100), Tick(0), &opt, &none, &mut film).expect("no frame length").is_empty());
        assert!(scan(Tick(-5), FRAME, &opt, &none, &mut film).expect("negative").is_empty());
        assert!(scan(Tick(i64::MAX), Tick(1), &opt, &none, &mut film).is_err(), "too many frames");
    }

    #[test]
    fn a_frame_that_cannot_be_decoded_and_a_cancel_stop_the_scan() {
        let opt = SceneOptions::default();
        let mut broken = |t: Tick| if t.0 >= 50 { Err(MiError::Unavailable("bad frame".into())) } else { film(t) };
        assert!(matches!(scan(Tick(360), FRAME, &opt, &AtomicBool::new(false), &mut broken), Err(MiError::Unavailable(_))));
        assert!(matches!(scan(Tick(360), FRAME, &opt, &AtomicBool::new(true), &mut film), Err(MiError::Cancelled)));
    }

    #[test]
    fn a_missing_file_is_an_error_not_a_panic() {
        assert!(RenderShotDetector::new().cuts("/nonexistent/cfa4-test-file.mov", &AtomicBool::new(false)).is_err());
    }
}
