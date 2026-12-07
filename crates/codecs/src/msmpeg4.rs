//! Our pure-Rust Microsoft MPEG-4 v1 / v2 / v3 decoder (`cfa4-msmpeg4`) in AVI and Matroska (VfW
//! FourCCs `MPG4`, `MP41`, `DIV1` (v1), `MP42`, `DIV2` (v2), `MP43`, `DIV3`, `DIV4`, ... (v3), and
//! `V_MPEG4/MS/V3`).

use std::sync::Arc;

use cfa4_frame::{Chroma, PixelData, VideoFrame};
use cfa4_isobmff::{CodecConfig, FourCc, SampleEntry};
use cfa4_msmpeg4::Version;

use crate::video::{DecodedFrame, VideoDecoder};
use crate::{CodecError, Result};

/// The sample entry format of an MS MPEG-4 v3 stream (every v3 FourCC maps to it).
pub const MP43: FourCc = FourCc(*b"MP43");
/// The sample entry format of an MS MPEG-4 v2 stream.
pub const MP42: FourCc = FourCc(*b"MP42");
/// The sample entry format of an MS MPEG-4 v1 stream.
pub const MP41: FourCc = FourCc(*b"MP41");

fn entry_format(version: Version) -> FourCc {
    match version {
        Version::V1 => MP41,
        Version::V2 => MP42,
        Version::V3 => MP43,
    }
}

/// The MS MPEG-4 version of a VfW FourCC (ffmpeg's `msmpeg4v1` / `v2` / `v3` tags).
pub fn version_of(fourcc: &[u8; 4]) -> Option<Version> {
    let is = |tags: &[&[u8; 4]]| tags.iter().any(|t| fourcc.eq_ignore_ascii_case(*t));
    if is(&[b"MPG4", b"MP41", b"DIV1"]) {
        Some(Version::V1)
    } else if is(&[b"MP42", b"DIV2"]) {
        Some(Version::V2)
    } else if is_msmpeg4v3(fourcc) {
        Some(Version::V3)
    } else {
        None
    }
}

/// Whether `fourcc` is one of MS MPEG-4 v1's or v2's.
pub fn is_msmpeg4v12(fourcc: &[u8; 4]) -> bool {
    matches!(version_of(fourcc), Some(Version::V1 | Version::V2))
}

/// The stream label of a version.
pub fn label(version: Version) -> &'static str {
    match version {
        Version::V1 => "Microsoft MPEG-4 v1",
        Version::V2 => "Microsoft MPEG-4 v2",
        Version::V3 => "Microsoft MPEG-4 v3",
    }
}

/// Whether `fourcc` is one of MS MPEG-4 v3's (ffmpeg's `msmpeg4v3` tags).
pub fn is_msmpeg4v3(fourcc: &[u8; 4]) -> bool {
    [b"MP43", b"DIV3", b"DIV4", b"DIV5", b"DIV6", b"AP41", b"COL0", b"COL1", b"MPG3", b"DVX3"].iter().any(|t| fourcc.eq_ignore_ascii_case(*t))
}

/// A sample entry for an MS MPEG-4 v3 stream of `w` x `h`.
pub fn sample_entry(w: u16, h: u16) -> SampleEntry {
    sample_entry_version(Version::V3, w, h)
}

/// A sample entry for an MS MPEG-4 stream of `version`, `w` x `h`.
pub fn sample_entry_version(version: Version, w: u16, h: u16) -> SampleEntry {
    let f = entry_format(version);
    SampleEntry::video(f, CodecConfig::Unknown { fourcc: f, raw: Vec::new() }, w, h)
}

fn to_frame(p: cfa4_msmpeg4::Picture) -> Result<VideoFrame> {
    let mut it = p.planes.into_iter();
    let (y, u, v) = match (it.next(), it.next(), it.next()) {
        (Some(y), Some(u), Some(v)) => (y, u, v),
        _ => return Err(CodecError::Decode("MS MPEG-4 picture without planes".into())),
    };
    let color = crate::stream_color::resolve(p.width, p.height, &[]);
    let data = PixelData::Yuv8 { planes: [Arc::new(y), Arc::new(u), Arc::new(v)], chroma: Chroma::C420, alpha: None };
    Ok(VideoFrame { width: p.width, height: p.height, data, color, par: (1, 1), pts: cfa4_time::Tick::ZERO, layout: Default::default() })
}

pub struct Msmpeg4Decoder {
    dec: cfa4_msmpeg4::Decoder,
    version: Version,
}

impl VideoDecoder for Msmpeg4Decoder {
    fn decode(&mut self, sample: &[u8], pts: i64) -> Result<Vec<DecodedFrame>> {
        let pic = self.dec.decode(sample).map_err(|e| CodecError::Decode(e.to_string()))?;
        Ok(vec![DecodedFrame { pts, frame: to_frame(pic)?, draft: false }])
    }
    fn flush(&mut self) -> Vec<DecodedFrame> {
        Vec::new()
    }
    fn reset(&mut self) {
        self.dec.reset();
    }
    fn name(&self) -> &str {
        match self.version {
            Version::V1 => "CFA4 MS MPEG-4 v1",
            Version::V2 => "CFA4 MS MPEG-4 v2",
            Version::V3 => "CFA4 MS MPEG-4 v3",
        }
    }
    // AVI marks every sample as a sync sample: only a key picture can start a run
    fn is_random_access(&self, sample: &[u8]) -> Option<bool> {
        cfa4_msmpeg4::is_key_frame_version(self.version, sample)
    }
    // key and predicted pictures
    fn intra_only(&self) -> bool {
        false
    }
}

pub fn msmpeg4_factory(e: &SampleEntry) -> Option<Result<Box<dyn VideoDecoder>>> {
    let version = [Version::V1, Version::V2, Version::V3].into_iter().find(|&v| entry_format(v) == e.format)?;
    let (w, h) = e.video.as_ref().map_or((0, 0), |v| (u32::from(v.width), u32::from(v.height)));
    Some(
        cfa4_msmpeg4::Decoder::with_version(version, w, h)
            .map(|dec| Box::new(Msmpeg4Decoder { dec, version }) as Box<dyn VideoDecoder>)
            .map_err(|e| CodecError::Decode(e.to_string())),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fourcc_and_short_frame() {
        assert!(is_msmpeg4v3(b"DIV3") && is_msmpeg4v3(b"mp43") && is_msmpeg4v3(b"COL1") && !is_msmpeg4v3(b"MP42") && !is_msmpeg4v3(b"DIV2"));
        let mut d = msmpeg4_factory(&sample_entry(16, 16)).unwrap().unwrap();
        assert!(d.decode(&[0; 1], 0).is_err());
        assert!(msmpeg4_factory(&sample_entry(0, 0)).unwrap().is_err());
    }

    #[test]
    fn versions_by_fourcc() {
        assert_eq!(version_of(b"MPG4"), Some(Version::V1));
        assert_eq!(version_of(b"mp41"), Some(Version::V1));
        assert_eq!(version_of(b"DIV1"), Some(Version::V1));
        assert_eq!(version_of(b"MP42"), Some(Version::V2));
        assert_eq!(version_of(b"div2"), Some(Version::V2));
        assert_eq!(version_of(b"DIV3"), Some(Version::V3));
        assert_eq!(version_of(b"XVID"), None);
        assert!(is_msmpeg4v12(b"DIV2") && !is_msmpeg4v12(b"DIV3"));
        for v in [Version::V1, Version::V2, Version::V3] {
            let mut d = msmpeg4_factory(&sample_entry_version(v, 16, 16)).unwrap().unwrap();
            assert!(d.decode(&[0; 1], 0).is_err());
            assert!(d.name().ends_with(&label(v)[label(v).len() - 2..]));
        }
    }
}
