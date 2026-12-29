//! VA-API as an Export encoder (CFA4-ACCEL-G5-REMAINING-001 R2.4): [`factory`] is registered in
//! front of the software H.264 encoder (`cfa4_export::register_encoder`).
//!
//! It takes an export only when Export ▸ Hardware encoding is Auto, the compute router chose
//! `vaapi` for `video.encode.h264` on this machine (NVIDIA's NVENC comes first in the shipped
//! order), and the driver can do what the settings ask. Otherwise it returns `None` and the next
//! encoder runs, the software one last, exactly as before. A refusal at the start (no profile, no
//! entry point, a picture beyond the driver's limits, a failed `vaCreate*`) is counted as declined;
//! a failure in the middle of an export ends the export with an error naming VA-API (a half-written
//! stream cannot be replayed into the software encoder: the two write different streams).
//!
//! The encoding is experimental: it is the same on every driver by construction (CFA4 writes the
//! headers, IDR + P, one reference), but no driver of the maintainers has run it yet
//! (`deferred-physical-tests.md`).

use cfa4_export::{BitrateMode, ColorSignal, ExportSettings, FieldOrder, Format, H264Pass, H264Profile, HardwareEncoding, Result, VideoEncoder};
use cfa4_time::FrameRate;

use super::encode::{EncodeConfig, Profile};

/// Why VA-API does not take this export (the software encoder does), or the encoder's configuration.
pub fn config(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> std::result::Result<EncodeConfig, String> {
    if format != Format::H264 || s.format.is_mxf() {
        return Err("only MP4 / MOV H.264 exports".into());
    }
    if s.signal.is_hdr() {
        return Err("HDR (8-bit H.264 here carries it with software signalling)".into());
    }
    // the picture is converted with BT.709 limited range, so that is the signal it can carry
    if s.signal != ColorSignal::default() {
        return Err(format!("the colour signal {:?} (VA-API H.264 here is BT.709)", s.signal));
    }
    if !matches!(s.h264_pass, H264Pass::Single) {
        return Err("two-pass VBR".into());
    }
    if s.bitrate_mode == BitrateMode::Crf || s.bitrate_mode == BitrateMode::Vbr2Pass {
        return Err("CRF (constant quality) and two-pass rates are software only".into());
    }
    if s.field_order != FieldOrder::Progressive {
        return Err("interlaced output".into());
    }
    if w == 0 || h == 0 || !w.is_multiple_of(2) || !h.is_multiple_of(2) {
        return Err("VA-API needs nonzero even dimensions".into());
    }
    if w > u32::from(u16::MAX) || h > u32::from(u16::MAX) {
        return Err(format!("{w}x{h} does not fit an MP4 sample entry"));
    }
    let (Ok(num), Ok(den)) = (u32::try_from(rate.num), u32::try_from(rate.den)) else {
        return Err("frame rate".into());
    };
    if num == 0 || den == 0 {
        return Err("frame rate".into());
    }
    let kbps = s.bitrate_kbps.max(100);
    Ok(EncodeConfig {
        width: w,
        height: h,
        fps: (num, den),
        bitrate_kbps: kbps,
        max_bitrate_kbps: s.max_bitrate_kbps.filter(|m| *m >= kbps).unwrap_or_else(|| kbps.saturating_add(kbps / 2)),
        cbr: s.bitrate_mode == BitrateMode::Cbr,
        keyint: s.keyframe_distance.filter(|k| *k > 0).unwrap_or_else(|| (f64::from(num) / f64::from(den) * 2.0).round().max(1.0) as u32),
        profile: match s.h264_profile {
            H264Profile::Baseline => Profile::Baseline,
            H264Profile::Main => Profile::Main,
            H264Profile::High => Profile::High,
        },
        level: s.h264_level,
        sar: s.pixel_aspect.filter(|(n, d)| n != d),
        colour: (s.signal.primaries, s.signal.transfer, s.signal.matrix),
    })
}

/// The Export encoder factory (see the module documentation).
#[cfg(target_os = "linux")]
pub fn factory(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
    factory_with(format, w, h, rate, s, crate::routes::vaapi_allowed, |cfg| {
        let session = super::va::EncodeSession::new(cfg.profile.va(), cfg.aligned(), cfg.cbr)?;
        let encoder = super::encode::H264Encoder::new(session, cfg.clone())?;
        Ok(Box::new(encoder) as Box<dyn VideoEncoder>)
    })
}

/// [`factory`] with the router's decision and the driver call passed in, so tests can stand in for both.
pub fn factory_with(
    format: Format,
    w: u32,
    h: u32,
    rate: FrameRate,
    s: &ExportSettings,
    allowed: impl FnOnce() -> std::result::Result<(), String>,
    open: impl FnOnce(&EncodeConfig) -> std::result::Result<Box<dyn VideoEncoder>, String>,
) -> Option<Result<Box<dyn VideoEncoder>>> {
    if s.hardware_encoding != HardwareEncoding::Auto || format != Format::H264 {
        return None;
    }
    // not the router's choice (NVENC is, or there is no GPU): not a VA-API attempt at all
    if let Err(why) = allowed() {
        log::debug!("VA-API encoding not chosen: {why}");
        return None;
    }
    let declined = |why: &str| {
        log::info!("hardware encoding (VA-API) declined: {why}");
        cfa4_export::note_hw_encode_declined();
        None
    };
    let cfg = match config(format, w, h, rate, s) {
        Ok(c) => c,
        Err(why) => return declined(&why),
    };
    match open(&cfg) {
        Ok(enc) => {
            cfa4_export::note_hw_encode_session();
            Some(Ok(enc))
        }
        Err(why) => declined(&why),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn auto() -> ExportSettings {
        ExportSettings { hardware_encoding: HardwareEncoding::Auto, ..Default::default() }
    }

    fn never_open(_: &EncodeConfig) -> std::result::Result<Box<dyn VideoEncoder>, String> {
        Err("must not open the driver".into())
    }

    #[test]
    fn off_unrouted_and_unsupported_exports_never_open_the_driver() {
        let called = std::cell::Cell::new(false);
        let open = |_: &EncodeConfig| {
            called.set(true);
            Err("no".to_string())
        };
        let mut off = auto();
        off.hardware_encoding = HardwareEncoding::Off;
        assert!(factory_with(Format::H264, 640, 360, FrameRate::FPS_24, &off, || Ok(()), open).is_none());
        // NVENC (or nothing) is the router's choice
        assert!(factory_with(Format::H264, 640, 360, FrameRate::FPS_24, &auto(), || Err("nvenc".into()), open).is_none());
        // formats and settings it does not do
        assert!(factory_with(Format::ProRes, 640, 360, FrameRate::FPS_24, &auto(), || Ok(()), open).is_none());
        assert!(factory_with(Format::Hevc, 640, 360, FrameRate::FPS_24, &auto(), || Ok(()), open).is_none());
        for (w, h) in [(641, 360), (0, 360), (640, 0)] {
            assert!(factory_with(Format::H264, w, h, FrameRate::FPS_24, &auto(), || Ok(()), open).is_none());
        }
        for edit in [
            (|s: &mut ExportSettings| s.h264_pass = H264Pass::First) as fn(&mut ExportSettings),
            |s| s.field_order = FieldOrder::UpperFirst,
            |s| s.bitrate_mode = BitrateMode::Crf,
            |s| s.signal = ColorSignal::PQ,
            |s| s.signal = ColorSignal { primaries: 5, transfer: 6, matrix: 5 },
        ] {
            let mut s = auto();
            edit(&mut s);
            assert!(factory_with(Format::H264, 640, 360, FrameRate::FPS_24, &s, || Ok(()), open).is_none());
        }
        assert!(!called.get(), "the driver was never asked");
    }

    #[test]
    fn a_driver_that_refuses_is_a_decline_not_an_error() {
        assert!(factory_with(Format::H264, 1920, 1080, FrameRate::FPS_24, &auto(), || Ok(()), never_open).is_none());
    }

    #[test]
    fn the_settings_become_the_encoder_configuration() {
        let mut s = auto();
        s.bitrate_kbps = 8000;
        s.bitrate_mode = BitrateMode::Cbr;
        s.keyframe_distance = Some(48);
        s.h264_profile = H264Profile::High;
        s.pixel_aspect = Some((4, 3));
        let c = config(Format::H264, 1920, 1080, FrameRate::FPS_24, &s).unwrap();
        assert_eq!((c.width, c.height, c.fps, c.bitrate_kbps, c.cbr, c.keyint), (1920, 1080, (24, 1), 8000, true, 48));
        assert_eq!((c.profile, c.sar, c.colour), (Profile::High, Some((4, 3)), (1, 1, 1)));
        assert_eq!(c.max_bitrate_kbps, 12000);
        // square pixels write no aspect ratio; the default keyframe distance is two seconds
        s.pixel_aspect = Some((1, 1));
        s.keyframe_distance = None;
        let c = config(Format::H264, 1280, 720, FrameRate::FPS_24, &s).unwrap();
        assert_eq!((c.sar, c.keyint), (None, 48));
        // a bad frame rate never reaches the driver
        let zero = FrameRate { num: 0, den: 1 };
        assert!(config(Format::H264, 1280, 720, zero, &s).is_err());
        let negative = FrameRate { num: -24, den: 1 };
        assert!(config(Format::H264, 1280, 720, negative, &s).is_err());
    }
}
