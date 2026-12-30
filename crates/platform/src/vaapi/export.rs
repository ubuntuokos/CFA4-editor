//! VA-API as an Export encoder (ADR 0004 phase 3, CFA4-ACCEL-G5-REMAINING-001 R2.4, R2.5): [`factory`]
//! is registered next to the NVENC one (`cfa4_export::register_encoder`). **Experimental**: the
//! encoders have not been tried on real AMD or Intel hardware yet (R2.6 lists the physical test).
//!
//! It takes an H.264 export only when Export ▸ Hardware encoding is Auto (off by default, ADR 0004
//! decision 7), the compute router sends H.264 encoding to `vaapi` on this machine, and the driver
//! can do what the settings ask. H.265 (Main, SDR) is a hardware-only format like with NVENC: it is
//! taken whenever the router sends `video.encode.hevc` to `vaapi`, and offered only then
//! ([`hevc_available`]). Everything else (two-pass, CRF, HDR, interlaced, other colour
//! signals, sizes beyond the driver's limits, a driver that fails to open) is counted as declined
//! and the factory returns `None`: the software encoder takes the export, exactly as before.
//!
//! A hardware encoder that fails in the middle of an export ends the export with an error naming
//! it; the two encoders write different streams, so it cannot be replayed in software.

use cfa4_export::{BitrateMode, ColorSignal, ExportSettings, FieldOrder, Format, H264Pass, H264Profile, HardwareEncoding, Result, VideoEncoder};
use cfa4_time::FrameRate;

use super::encode::{self, EncodeConfig, H264Encoder, Profile};
use super::encode_hevc::HevcEncoder;

/// Whether VA-API encodes H.264 on this machine (`Ok`: which profile), the probe of the `vaapi`
/// encode route: some profile has an encode entry point with rate control and the packed headers.
/// The display probe has succeeded before this is asked.
pub fn probe_encode() -> std::result::Result<String, String> {
    probe_profiles("H.264", &[(Profile::High.va(), "High"), (Profile::Main.va(), "Main"), (Profile::Baseline.va(), "Baseline")])
}

/// The same for HEVC Main (8-bit), the probe of the `video.encode.hevc` route.
pub fn probe_encode_hevc() -> std::result::Result<String, String> {
    probe_profiles("HEVC", &[(super::ffi::VAProfileHEVCMain, "Main")])
}

fn probe_profiles(codec: &str, profiles: &[(super::ffi::VAProfile, &str)]) -> std::result::Result<String, String> {
    let mut why = format!("no {codec} profile");
    for (profile, name) in profiles {
        let tried = super::va::encode_capabilities(*profile)
            .and_then(|caps| encode::check_caps(&caps, (16, 16), false).or_else(|_| encode::check_caps(&caps, (16, 16), true)));
        match tried {
            Ok(()) => return Ok(format!("VA-API {codec} encoding ({name})")),
            Err(e) => why = format!("{name}: {e}"),
        }
    }
    Err(why)
}

/// Whether H.265 export is offered through VA-API: the router sends `video.encode.hevc` to `vaapi`
/// (its probe has found the Main profile with an encode entry point).
pub fn hevc_available() -> bool {
    crate::routes::current().is_some_and(|r| r.hevc_encoder() == "vaapi")
}

fn config(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> std::result::Result<EncodeConfig, String> {
    if !matches!(format, Format::H264 | Format::Hevc) || s.format.is_mxf() {
        return Err("only MP4 / MOV H.264 and H.265 exports".into());
    }
    if s.signal != ColorSignal::default() {
        return Err(format!("the colour signal {:?} (H.264 here is BT.709 SDR)", s.signal));
    }
    if !matches!(s.h264_pass, H264Pass::Single) || s.bitrate_mode == BitrateMode::Vbr2Pass {
        return Err("two-pass VBR".into());
    }
    if s.bitrate_mode == BitrateMode::Crf {
        return Err("CRF (constant quality)".into());
    }
    if format == Format::H264 && s.h264_profile == H264Profile::High10 {
        return Err("High 10 profile".into());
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
            H264Profile::High10 => return Err("High 10 profile".into()),
        },
        level: s.h264_level,
        sar: s.pixel_aspect.filter(|(n, d)| n != d),
        colour: (1, 1, 1),
    })
}

/// The Export encoder factory (see the module documentation).
pub fn factory(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Option<Result<Box<dyn VideoEncoder>>> {
    if !wanted(format, s) {
        return None;
    }
    // the compute router decides whether VA-API is the route on this machine (ADR 0004); when it
    // chose another encoder, that one's factory counts the export as its own
    let routed = if format == Format::Hevc { crate::routes::vaapi_hevc_allowed() } else { crate::routes::vaapi_encode_allowed() };
    if let Err(why) = routed {
        log::debug!("VA-API encoding not routed: {why}");
        return None;
    }
    factory_with(format, w, h, rate, s, open)
}

/// H.264 only when hardware encoding is asked for; H.265 has no software encoder here to choose.
fn wanted(format: Format, s: &ExportSettings) -> bool {
    match format {
        Format::H264 => s.hardware_encoding == HardwareEncoding::Auto,
        Format::Hevc => true,
        _ => false,
    }
}

/// Open the encoder for `cfg`: the driver's configuration, surfaces and context, and the host side
/// on top of them.
fn open(format: Format, cfg: &EncodeConfig) -> std::result::Result<Box<dyn VideoEncoder>, String> {
    if format == Format::Hevc {
        let session = super::va::EncodeSession::new(super::ffi::VAProfileHEVCMain, cfg.aligned(), cfg.cbr)?;
        log::info!("VA-API HEVC encoding (experimental) on {}", session.vendor());
        return Ok(Box::new(HevcEncoder::new(session, cfg.clone())?));
    }
    let session = super::va::EncodeSession::new(cfg.profile.va(), cfg.aligned(), cfg.cbr)?;
    log::info!("VA-API H.264 encoding (experimental) on {}", session.vendor());
    Ok(Box::new(H264Encoder::new(session, cfg.clone())?))
}

/// [`factory`] with the driver call (`open`) passed in, so tests can stand in for it.
fn factory_with(
    format: Format,
    w: u32,
    h: u32,
    rate: FrameRate,
    s: &ExportSettings,
    open: impl FnOnce(Format, &EncodeConfig) -> std::result::Result<Box<dyn VideoEncoder>, String>,
) -> Option<Result<Box<dyn VideoEncoder>>> {
    if !wanted(format, s) {
        return None;
    }
    let declined = |why: &str| {
        log::info!("VA-API hardware {} encoding declined: {why}", if format == Format::Hevc { "H.265" } else { "H.264" });
        cfa4_export::note_hw_encode_declined();
        None
    };
    let cfg = match config(format, w, h, rate, s) {
        Ok(c) => c,
        Err(why) => return declined(&why),
    };
    match open(format, &cfg) {
        Ok(enc) => {
            cfa4_export::note_hw_encode_session();
            Some(Ok(enc))
        }
        Err(why) => declined(&why),
    }
}

#[cfg(test)]
mod tests;
