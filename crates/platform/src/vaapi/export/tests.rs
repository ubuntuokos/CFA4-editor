use super::*;
use cfa4_export::{EncodedPacket, EncoderFrame};

/// An encoder that is never asked to encode: the factory tests only look at what was decided.
struct Idle;

impl VideoEncoder for Idle {
    fn sample_entry(&self) -> cfa4_isobmff::SampleEntry {
        unreachable!("not asked")
    }
    fn timescale(&self) -> u32 {
        24
    }
    fn encode(&mut self, _frame: &EncoderFrame<'_>) -> Result<Vec<EncodedPacket>> {
        Ok(Vec::new())
    }
    fn flush(&mut self) -> Result<Vec<EncodedPacket>> {
        Ok(Vec::new())
    }
}

fn auto() -> ExportSettings {
    ExportSettings { hardware_encoding: HardwareEncoding::Auto, ..Default::default() }
}

#[test]
fn off_and_unsupported_settings_never_open_the_driver() {
    let declined = |format, w, h, s: &ExportSettings| {
        assert!(factory_with(format, w, h, FrameRate::FPS_24, s, |_| panic!("must not open the driver")).is_none());
    };
    // hardware encoding is opt-in (ADR 0004 decision 7)
    declined(Format::H264, 640, 360, &ExportSettings { hardware_encoding: HardwareEncoding::Off, ..Default::default() });
    let s = auto();
    declined(Format::ProRes, 640, 360, &s);
    declined(Format::H264, 641, 360, &s);
    declined(Format::H264, 640, 361, &s);
    declined(Format::H264, 0, 360, &s);
    declined(Format::H264, 70_000, 360, &s);
    declined(Format::H264, 640, 360, &ExportSettings { h264_pass: H264Pass::First, ..auto() });
    declined(Format::H264, 640, 360, &ExportSettings { bitrate_mode: BitrateMode::Crf, ..auto() });
    declined(Format::H264, 640, 360, &ExportSettings { field_order: FieldOrder::UpperFirst, ..auto() });
    declined(Format::H264, 640, 360, &ExportSettings { signal: ColorSignal::PQ, ..auto() });
}

#[test]
fn a_rejecting_driver_declines_for_the_software_fallback() {
    let mut attempted = false;
    let taken = factory_with(Format::H264, 640, 360, FrameRate::FPS_24, &auto(), |cfg| {
        attempted = true;
        assert_eq!((cfg.width, cfg.height, cfg.fps), (640, 360, (24, 1)));
        Err("no VA-API encode entry point".into())
    });
    assert!(taken.is_none());
    assert!(attempted);
}

#[test]
fn accepted_settings_open_one_encoder_with_the_mapped_configuration() {
    let s = ExportSettings {
        bitrate_kbps: 8000,
        bitrate_mode: BitrateMode::Cbr,
        h264_profile: H264Profile::Main,
        h264_level: Some(41),
        keyframe_distance: Some(48),
        pixel_aspect: Some((4, 3)),
        ..auto()
    };
    let mut seen = None;
    let taken = factory_with(Format::H264, 1280, 720, FrameRate::FPS_24, &s, |cfg| {
        seen = Some(cfg.clone());
        Ok(Box::new(Idle))
    });
    assert!(matches!(taken, Some(Ok(_))));
    let c = seen.expect("the driver was asked");
    assert_eq!((c.bitrate_kbps, c.max_bitrate_kbps, c.cbr, c.keyint), (8000, 12_000, true, 48));
    assert_eq!((c.profile, c.level, c.sar, c.colour), (Profile::Main, Some(41), Some((4, 3)), (1, 1, 1)));
}

#[test]
fn defaults_and_hostile_numbers_stay_inside_their_bounds() {
    let c = config(Format::H264, 640, 360, FrameRate::FPS_24, &ExportSettings { bitrate_kbps: 0, ..auto() }).unwrap();
    assert_eq!(c.bitrate_kbps, 100, "a zero bitrate is raised, never passed on");
    assert_eq!(c.keyint, 48, "two seconds without a requested distance");
    assert_eq!(c.sar, None);
    // a bitrate near the top does not wrap when the ceiling is derived
    let huge = ExportSettings { bitrate_kbps: u32::MAX, ..auto() };
    assert_eq!(config(Format::H264, 640, 360, FrameRate::FPS_24, &huge).unwrap().max_bitrate_kbps, u32::MAX);
    // a ceiling below the target is ignored
    let low = ExportSettings { bitrate_kbps: 4000, max_bitrate_kbps: Some(1000), ..auto() };
    assert_eq!(config(Format::H264, 640, 360, FrameRate::FPS_24, &low).unwrap().max_bitrate_kbps, 6000);
    // a square pixel aspect is not a "non-square" one
    let square = ExportSettings { pixel_aspect: Some((1, 1)), ..auto() };
    assert_eq!(config(Format::H264, 640, 360, FrameRate::FPS_24, &square).unwrap().sar, None);
    // 29.97: the timescale is the numerator
    let c = config(Format::H264, 640, 360, FrameRate::FPS_29_97, &auto()).unwrap();
    assert_eq!((c.fps, c.keyint), ((30_000, 1001), 60));
}
