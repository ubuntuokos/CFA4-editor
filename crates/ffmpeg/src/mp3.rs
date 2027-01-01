//! MP3 writing through FFmpeg's `libmp3lame` (CFA4-CREATIVE-AI-WORKFLOW-001 29.4; owner decision
//! 2027-01-01: MP3 through the FFmpeg backend, WAV and FLAC stay CFA4's own). Registered as
//! [`cfa4_export::Mp3Writer`]; it works in this process only on samples CFA4 itself decoded.

use std::path::Path;

/// The router task of MP3 encoding (`routing.toml`): a table that leaves `ffmpeg` out of its order
/// switches MP3 writing off.
pub const MP3_TASK: &str = "audio.encode.mp3";

/// Registers the MP3 writer (idempotent). It answers "not available" in a build without FFmpeg.
pub fn register() {
    cfa4_export::register_mp3_writer(cfa4_export::Mp3Writer { available, write });
}

/// Whether the routing order of [`MP3_TASK`] names the FFmpeg backend.
pub fn routed_in(table: &cfa4_route::Table) -> bool {
    cfa4_route::TaskId::new(MP3_TASK).is_ok_and(|task| table.order(&task, cfa4_route::Family::CodecEncode).iter().any(|b| b.as_str() == crate::ROUTE_ID))
}

/// Whether the linked FFmpeg is usable, switched on, routed and has `libmp3lame`.
pub fn available() -> bool {
    #[cfg(feature = "ffmpeg")]
    {
        static HAS: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        crate::enabled()
            && crate::amf::routing_table().is_some_and(routed_in)
            && *HAS.get_or_init(|| crate::probe().is_ok_and(|s| s.refusal().is_none()) && crate::backend::has_encoder(ENCODER))
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        false
    }
}

#[cfg(feature = "ffmpeg")]
const ENCODER: &str = "libmp3lame";

/// Writes `pcm` (interleaved, 1 or 2 channels, 32, 44.1 or 48 kHz) as a constant bit rate MP3.
pub fn write(pcm: &[f32], channels: u16, rate: u32, kbps: u32, path: &Path) -> Result<(), String> {
    if !(1..=2).contains(&channels) || ![32_000, 44_100, 48_000].contains(&rate) {
        return Err(format!("MP3: {channels} channels at {rate} Hz (mono or stereo at 32, 44.1 or 48 kHz)"));
    }
    if !(32..=320).contains(&kbps) {
        return Err(format!("MP3: {kbps} kbit/s (32 to 320)"));
    }
    if pcm.is_empty() || !pcm.len().is_multiple_of(usize::from(channels)) {
        return Err("MP3: there are no whole frames of audio".into());
    }
    if !available() {
        return Err("MP3 needs the FFmpeg backend with libmp3lame".into());
    }
    #[cfg(feature = "ffmpeg")]
    {
        encode(pcm, channels, rate, kbps, path).map_err(|e| format!("MP3: {e}"))
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        let _ = path;
        Err("MP3 needs the FFmpeg backend with libmp3lame".into())
    }
}

#[cfg(feature = "ffmpeg")]
fn encode(pcm: &[f32], channels: u16, rate: u32, kbps: u32, path: &Path) -> Result<(), crate::Error> {
    use rsmedia::mux::Muxer;
    use rsmedia::pcm::{PcmSink, PcmSpec};
    use rsmedia::{EncoderBuilder, SampleFormat};

    let fail = |e: rsmedia::error::RsmediaError| crate::Error::Media(e.to_string());
    let sample_rate = i32::try_from(rate).map_err(|_| crate::Error::InvalidInput("sample rate".into()))?;
    crate::guarded(|| {
        let encoder = EncoderBuilder::new_audio(i64::from(kbps) * 1000, i32::from(channels), sample_rate, SampleFormat::FLTP)
            .with_codec_name(ENCODER.to_string())
            .build()
            .map_err(fail)?;
        let mut muxer = Muxer::new(path.to_path_buf()).map_err(fail)?;
        let stream = muxer.add_encoder(encoder).map_err(fail)?;
        let mut sink = PcmSink::new(muxer, stream, PcmSpec::new(rate, channels)).map_err(fail)?;
        for chunk in pcm.chunks(4096 * usize::from(channels)) {
            sink.write_f32(chunk).map_err(fail)?;
        }
        sink.finish().map_err(fail)?;
        Ok(())
    })
}
