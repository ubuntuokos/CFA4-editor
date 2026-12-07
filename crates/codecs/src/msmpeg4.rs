//! Our pure-Rust Microsoft MPEG-4 v3 decoder (`cfa4-msmpeg4`) in AVI and Matroska (VfW FourCCs
//! `MP43`, `DIV3`, `DIV4`, ..., and `V_MPEG4/MS/V3`).

use std::sync::Arc;

use cfa4_frame::{Chroma, PixelData, VideoFrame};
use cfa4_isobmff::{CodecConfig, FourCc, SampleEntry};

use crate::video::{DecodedFrame, VideoDecoder};
use crate::{CodecError, Result};

/// The sample entry format of an MS MPEG-4 v3 stream (every FourCC maps to it).
pub const MP43: FourCc = FourCc(*b"MP43");

/// Whether `fourcc` is one of MS MPEG-4 v3's (ffmpeg's `msmpeg4v3` tags).
pub fn is_msmpeg4v3(fourcc: &[u8; 4]) -> bool {
    [b"MP43", b"DIV3", b"DIV4", b"DIV5", b"DIV6", b"AP41", b"COL0", b"COL1", b"MPG3", b"DVX3"].iter().any(|t| fourcc.eq_ignore_ascii_case(*t))
}

/// A sample entry for an MS MPEG-4 v3 stream of `w` x `h`.
pub fn sample_entry(w: u16, h: u16) -> SampleEntry {
    SampleEntry::video(MP43, CodecConfig::Unknown { fourcc: MP43, raw: Vec::new() }, w, h)
}

fn to_frame(p: cfa4_msmpeg4::Picture) -> Result<VideoFrame> {
    let mut it = p.planes.into_iter();
    let (y, u, v) = match (it.next(), it.next(), it.next()) {
        (Some(y), Some(u), Some(v)) => (y, u, v),
        _ => return Err(CodecError::Decode("MS MPEG-4 v3 picture without planes".into())),
    };
    let color = crate::stream_color::resolve(p.width, p.height, &[]);
    let data = PixelData::Yuv8 { planes: [Arc::new(y), Arc::new(u), Arc::new(v)], chroma: Chroma::C420, alpha: None };
    Ok(VideoFrame { width: p.width, height: p.height, data, color, par: (1, 1), pts: cfa4_time::Tick::ZERO, layout: Default::default() })
}

pub struct Msmpeg4Decoder {
    dec: cfa4_msmpeg4::Decoder,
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
        "CFA4 MS MPEG-4 v3"
    }
    // AVI marks every sample as a sync sample: only a key picture can start a run
    fn is_random_access(&self, sample: &[u8]) -> Option<bool> {
        cfa4_msmpeg4::is_key_frame(sample)
    }
    // key and predicted pictures
    fn intra_only(&self) -> bool {
        false
    }
}

pub fn msmpeg4_factory(e: &SampleEntry) -> Option<Result<Box<dyn VideoDecoder>>> {
    if e.format != MP43 {
        return None;
    }
    let (w, h) = e.video.as_ref().map_or((0, 0), |v| (u32::from(v.width), u32::from(v.height)));
    Some(cfa4_msmpeg4::Decoder::new(w, h).map(|dec| Box::new(Msmpeg4Decoder { dec }) as Box<dyn VideoDecoder>).map_err(|e| CodecError::Decode(e.to_string())))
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
}
