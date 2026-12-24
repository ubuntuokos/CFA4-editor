//! Blu-ray Disc video and audio profile checks (CFA4-BLURAY-001, B2).
//!
//! The table follows the BD-ROM Part 3 application profile: a clip outside it is rejected before any
//! file is written.

use crate::{Aspect, AudioLayout, BdSpec, Error, FrameRate, Result, SampleRate, VideoFormat};

/// Most subtitle (presentation graphics) streams one clip may carry.
pub const MAX_SUBTITLE_STREAMS: usize = 32;
/// Most audio streams one clip may carry.
pub const MAX_AUDIO_STREAMS: usize = 32;

/// The frame rates a video format may use.
pub fn allowed_rates(format: VideoFormat) -> &'static [FrameRate] {
    match format {
        VideoFormat::P1080 => &[FrameRate::F23_976, FrameRate::F24],
        VideoFormat::I1080 => &[FrameRate::F25, FrameRate::F29_97],
        VideoFormat::P720 => &[FrameRate::F23_976, FrameRate::F24, FrameRate::F50, FrameRate::F59_94],
        VideoFormat::I480 => &[FrameRate::F29_97],
        VideoFormat::I576 => &[FrameRate::F25],
        // progressive SD is not a disc format
        VideoFormat::P480 | VideoFormat::P576 => &[],
    }
}

fn is_hd(format: VideoFormat) -> bool {
    matches!(format, VideoFormat::P1080 | VideoFormat::I1080 | VideoFormat::P720)
}

/// Check that `spec` is a combination a Blu-ray player must accept.
pub fn validate(spec: &BdSpec) -> Result<()> {
    let v = &spec.video;
    if !allowed_rates(v.format).contains(&v.rate) {
        return Err(Error::Spec(format!("frame rate {:?} is not allowed with video format {:?} on a Blu-ray disc", v.rate, v.format)));
    }
    if is_hd(v.format) && v.aspect != Aspect::W16x9 {
        return Err(Error::Spec("HD video on a Blu-ray disc must be 16:9".into()));
    }
    if spec.subtitles.len() > MAX_SUBTITLE_STREAMS {
        return Err(Error::Spec(format!("at most {MAX_SUBTITLE_STREAMS} subtitle streams")));
    }
    for (i, g) in spec.subtitles.iter().enumerate() {
        if !g.language.iter().all(u8::is_ascii_lowercase) {
            return Err(Error::Spec(format!("subtitle stream {}: language must be three lower-case letters", i + 1)));
        }
    }
    if spec.audio.len() > MAX_AUDIO_STREAMS {
        return Err(Error::Spec(format!("at most {MAX_AUDIO_STREAMS} audio streams")));
    }
    for (i, a) in spec.audio.iter().enumerate() {
        if a.rate != SampleRate::Hz48 {
            return Err(Error::Spec(format!("audio stream {}: AC-3 is 48 kHz on a Blu-ray disc", i + 1)));
        }
        if !matches!(a.layout, AudioLayout::Mono | AudioLayout::Stereo | AudioLayout::Surround) {
            return Err(Error::Spec(format!("audio stream {}: unsupported layout", i + 1)));
        }
        if !a.language.iter().all(u8::is_ascii_lowercase) {
            return Err(Error::Spec(format!("audio stream {}: language must be three lower-case letters", i + 1)));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AudioSpec, VideoCoding, VideoSpec};

    fn spec(format: VideoFormat, rate: FrameRate, aspect: Aspect) -> BdSpec {
        BdSpec {
            video: VideoSpec { coding: VideoCoding::Mpeg2, format, rate, aspect },
            audio: vec![AudioSpec { layout: AudioLayout::Stereo, rate: SampleRate::Hz48, language: *b"eng" }],
            subtitles: vec![],
            chapters: vec![],
        }
    }

    #[test]
    fn accepts_the_profile_table() {
        for f in [VideoFormat::P1080, VideoFormat::I1080, VideoFormat::P720, VideoFormat::I480, VideoFormat::I576] {
            for &r in allowed_rates(f) {
                let a = if is_hd(f) { Aspect::W16x9 } else { Aspect::W4x3 };
                assert!(validate(&spec(f, r, a)).is_ok(), "{f:?} {r:?}");
            }
        }
    }

    #[test]
    fn rejects_1080p25_and_progressive_sd() {
        assert!(validate(&spec(VideoFormat::P1080, FrameRate::F25, Aspect::W16x9)).is_err());
        assert!(validate(&spec(VideoFormat::P1080, FrameRate::F50, Aspect::W16x9)).is_err());
        assert!(validate(&spec(VideoFormat::P576, FrameRate::F25, Aspect::W16x9)).is_err());
        assert!(validate(&spec(VideoFormat::I576, FrameRate::F29_97, Aspect::W16x9)).is_err());
    }

    #[test]
    fn hd_must_be_16x9() {
        assert!(validate(&spec(VideoFormat::P1080, FrameRate::F24, Aspect::W4x3)).is_err());
        assert!(validate(&spec(VideoFormat::I576, FrameRate::F25, Aspect::W4x3)).is_ok());
    }

    #[test]
    fn audio_limits() {
        let mut s = spec(VideoFormat::P1080, FrameRate::F24, Aspect::W16x9);
        s.audio[0].rate = SampleRate::Hz96;
        assert!(validate(&s).is_err());
        s.audio[0].rate = SampleRate::Hz48;
        s.audio[0].language = *b"En1";
        assert!(validate(&s).is_err());
        s.audio[0].language = *b"eng";
        s.audio = vec![s.audio[0]; MAX_AUDIO_STREAMS + 1];
        assert!(validate(&s).is_err());
        s.audio.truncate(MAX_AUDIO_STREAMS);
        assert!(validate(&s).is_ok());
    }
}
