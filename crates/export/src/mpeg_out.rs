//! MPEG-2 output of the stepped exporter: the MPEG-2 video pictures in a program stream with
//! 16- or 24-bit DVD LPCM, a transport stream (188-byte, or 192-byte BDAV `.m2ts`) with AAC in ADTS,
//! either of them with MPEG-1 Layer II (MP2) audio instead, or a bare elementary stream (`.m2v`,
//! no audio), written with [`cfa4_mpegts::Muxer`].

use std::io::Write;

use cfa4_mpegts::{MuxCodec, MuxFormat, Muxer, VideoBuffers};
use cfa4_time::FrameRate;

use crate::aac_out::AdtsHeader;
use crate::{EncodedPacket, ExportError, ExportSettings, Out, Result};

/// The container of an MPEG-2 export.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mpeg2Container {
    /// MPEG-2 program stream (`.mpg`) with DVD LPCM audio.
    Ps,
    /// MPEG-2 transport stream (`.ts`) with AAC audio.
    Ts,
    /// BDAV transport stream (`.m2ts`): 192-byte packets with arrival timestamps, AAC audio.
    M2ts,
    /// The video elementary stream alone (`.m2v`).
    Es,
    /// A DVD-Video disc folder: the output path is a directory that gets `VIDEO_TS/` with the
    /// IFO, BUP and VOB files (`cfa4-dvd`).
    Dvd,
    /// A Blu-ray Disc folder (`BDMV`): one title, no menu.
    Bdmv,
}

impl Mpeg2Container {
    pub const ALL: [Mpeg2Container; 6] =
        [Mpeg2Container::Ps, Mpeg2Container::Ts, Mpeg2Container::M2ts, Mpeg2Container::Es, Mpeg2Container::Dvd, Mpeg2Container::Bdmv];

    /// From an id (`ps`, `ts`, `m2ts`, `es`) or a file extension.
    pub fn from_name(s: &str) -> Option<Mpeg2Container> {
        Some(match s.trim().trim_start_matches('.').to_ascii_lowercase().as_str() {
            "ps" | "mpg" | "mpeg" | "m2p" | "vob" | "program" => Mpeg2Container::Ps,
            "ts" | "transport" => Mpeg2Container::Ts,
            "m2ts" | "mts" | "bdav" => Mpeg2Container::M2ts,
            "es" | "m2v" | "mpv" | "elementary" => Mpeg2Container::Es,
            "dvd" | "dvdvideo" | "dvd-video" | "video_ts" => Mpeg2Container::Dvd,
            "bdmv" | "bluray" | "blu-ray" | "bd" | "bdrom" | "bd-rom" => Mpeg2Container::Bdmv,
            _ => return None,
        })
    }

    pub fn id(self) -> &'static str {
        match self {
            Mpeg2Container::Ps => "ps",
            Mpeg2Container::Ts => "ts",
            Mpeg2Container::M2ts => "m2ts",
            Mpeg2Container::Es => "es",
            Mpeg2Container::Dvd => "dvd",
            Mpeg2Container::Bdmv => "bdmv",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Mpeg2Container::Ps => "MPEG-2 Program Stream (.mpg)",
            Mpeg2Container::Ts => "MPEG-2 Transport Stream (.ts)",
            Mpeg2Container::M2ts => "BDAV Transport Stream (.m2ts)",
            Mpeg2Container::Es => "Elementary Stream (.m2v, no audio)",
            Mpeg2Container::Dvd => "DVD-Video folder (VIDEO_TS)",
            Mpeg2Container::Bdmv => "Blu-ray Disc folder (BDMV)",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Mpeg2Container::Ps => "mpg",
            Mpeg2Container::Ts => "ts",
            Mpeg2Container::M2ts => "m2ts",
            Mpeg2Container::Es => "m2v",
            // the output is a folder
            Mpeg2Container::Dvd | Mpeg2Container::Bdmv => "",
        }
    }

    /// Whether the container carries audio (as AAC: the transport streams).
    pub fn has_audio(self) -> bool {
        self != Mpeg2Container::Es
    }

    pub fn is_transport(self) -> bool {
        matches!(self, Mpeg2Container::Ts | Mpeg2Container::M2ts)
    }

    /// The container of `settings`: [`ExportSettings::mpeg2_container`], or else the path's
    /// extension, or else a program stream.
    pub fn of(settings: &ExportSettings) -> Mpeg2Container {
        Mpeg2Container::from_name(&settings.mpeg2_container)
            .or_else(|| std::path::Path::new(&settings.path).extension().and_then(|e| e.to_str()).and_then(Mpeg2Container::from_name))
            .unwrap_or(Mpeg2Container::Ps)
    }
}

/// The MPEG-2 frame rates (frame_rate_code 1-8).
pub(crate) const MPEG2_RATES: [(i64, i64); 8] = [(24000, 1001), (24, 1), (25, 1), (30000, 1001), (30, 1), (50, 1), (60000, 1001), (60, 1)];

/// Whether MPEG-2 video can signal `rate`.
pub(crate) fn mpeg2_rate(rate: FrameRate) -> bool {
    MPEG2_RATES.iter().any(|&(n, d)| i128::from(rate.num) * i128::from(d) == i128::from(n) * i128::from(rate.den))
}

/// Peak bit rate of the multiplex for `video_kbps` (peak) and `audio_bps`: twice the video peak
/// leaves room for I pictures, plus 10 % for the packet headers.
pub(crate) fn mux_rate(video_kbps: u32, audio_bps: u64) -> u64 {
    (u64::from(video_kbps) * 2000 + audio_bps) * 11 / 10
}

/// The DVD-Video side of an export: the disc folder, the staged VOB inside it and the title set.
struct DvdStage {
    dir: std::path::PathBuf,
    vob: std::path::PathBuf,
    spec: cfa4_dvd::TitleSetSpec,
    /// The disc menus ([`crate::dvd_menu`]), or none.
    menus: Option<cfa4_dvd::DiscMenus>,
}

/// The Blu-ray side of an export: the disc folder, the staged clip inside it and what the
/// authoring needs to know about it.
struct BdStage {
    dir: std::path::PathBuf,
    m2ts: std::path::PathBuf,
    spec: cfa4_bluray::BdSpec,
}

/// Name of the clip written first and moved to `BDMV/STREAM/00000.m2ts` when the export ends.
const BD_STAGE: &str = ".cfa4-bd-stage.m2ts";

/// Most the video of a Blu-ray Disc carries, kbit/s.
pub(crate) const BD_MAX_VIDEO_KBPS: u32 = 40_000;

/// Name of the VOB written first and authored into `VTS_01_n.VOB` when the export ends.
const DVD_STAGE: &str = ".cfa4-dvd-stage.vob";

/// The DVD aspect flag of `w` x `h` pictures of pixel aspect `par`: 16:9 when the picture is
/// that, else 4:3 (DVD-Video has no other picture aspect ratios).
pub(crate) fn dvd_aspect(w: u32, h: u32, par: Option<(u32, u32)>) -> cfa4_mpeg2v::encode::AspectRatio {
    match crate::mpeg2_aspect(w, h, par) {
        cfa4_mpeg2v::encode::AspectRatio::Dar16x9 => cfa4_mpeg2v::encode::AspectRatio::Dar16x9,
        _ => cfa4_mpeg2v::encode::AspectRatio::Dar4x3,
    }
}

/// The DVD-Video timing and picture size of an export: 25 fps 720/704/352 x 576 (or 352 x 288),
/// or 29.97 fps 720/704/352 x 480 (or 352 x 240).
pub(crate) fn dvd_picture(w: u32, h: u32, rate: FrameRate, soft_pulldown: bool) -> Result<cfa4_dvd::Timing> {
    if soft_pulldown && (rate.num, rate.den) != (24000, 1001) {
        return Err(ExportError::Unsupported(format!("DVD-Video soft pulldown codes 23.976 fps film, not {}: set the frame rate to 23.976", rate.label())));
    }
    let timing = match (rate.num, rate.den) {
        (25, 1) => cfa4_dvd::Timing::Pal,
        (30000, 1001) => cfa4_dvd::Timing::Ntsc,
        // soft pulldown: the disc is NTSC, the pictures are 23.976 fps film
        (24000, 1001) if soft_pulldown => cfa4_dvd::Timing::Ntsc,
        _ => {
            return Err(ExportError::Unsupported(format!("DVD-Video runs at 25 fps (PAL) or 29.97 fps (NTSC), not {}: set the frame rate", rate.label())));
        }
    };
    let (full, half) = if timing == cfa4_dvd::Timing::Pal { (576, 288) } else { (480, 240) };
    if !(matches!(w, 720 | 704 | 352) && h == full || w == 352 && h == half) {
        return Err(ExportError::Unsupported(format!(
            "DVD-Video pictures are 720, 704 or 352 x {full} (or 352 x {half}) at this frame rate, not {w}x{h}: set the frame size"
        )));
    }
    Ok(timing)
}

/// The two-letter parental country code of the settings (validated), `XX` when empty.
fn parental_country(code: &str) -> [u8; 2] {
    match code.as_bytes() {
        [a, b] => [*a, *b],
        _ => *b"XX",
    }
}

/// The title set of a DVD-Video export; `chapters` are 90 kHz offsets of the chapter markers.
pub(crate) fn dvd_spec(
    settings: &ExportSettings,
    w: u32,
    h: u32,
    rate: FrameRate,
    audio: Option<&MpegAudio>,
    channels: usize,
    chapters: &[u64],
) -> Result<cfa4_dvd::TitleSetSpec> {
    let timing = dvd_picture(w, h, rate, settings.dvd_soft_pulldown())?;
    let widescreen = dvd_aspect(w, h, settings.pixel_aspect) == cfa4_mpeg2v::encode::AspectRatio::Dar16x9;
    let bad_rate = |r: u32| ExportError::Unsupported(format!("DVD-Video audio runs at 48 kHz (LPCM also 96 kHz), not {r} Hz"));
    let audio = match audio {
        None => Vec::new(),
        Some(MpegAudio::Lpcm { sample_rate, channels, bits }) => {
            if !matches!(*sample_rate, 48_000 | 96_000) {
                return Err(bad_rate(*sample_rate));
            }
            vec![cfa4_dvd::Audio {
                kind: cfa4_dvd::AudioKind::Lpcm,
                channels: u8::try_from(*channels).unwrap_or(2),
                language: None,
                lpcm_bits: u8::try_from(*bits).unwrap_or(16),
                lpcm_rate: *sample_rate,
            }]
        }
        Some(MpegAudio::Ac3(enc)) => {
            if enc.sample_rate() != 48_000 {
                return Err(bad_rate(enc.sample_rate()));
            }
            vec![cfa4_dvd::Audio { kind: cfa4_dvd::AudioKind::Ac3, channels: u8::try_from(channels).unwrap_or(2), language: None, lpcm_bits: 0, lpcm_rate: 0 }]
        }
        Some(MpegAudio::Mp2 { enc, sample_rate }) => {
            if *sample_rate != 48_000 {
                return Err(bad_rate(*sample_rate));
            }
            let channels = u8::try_from(enc.config().channels).unwrap_or(2);
            vec![cfa4_dvd::Audio { kind: cfa4_dvd::AudioKind::Mpeg, channels, language: None, lpcm_bits: 0, lpcm_rate: 0 }]
        }
        Some(MpegAudio::Aac { .. }) => return Err(ExportError::Unsupported("DVD-Video carries AC-3, MP2 or LPCM audio, not AAC".into())),
    };
    let mut starts = vec![0u64];
    starts.extend(chapters.iter().copied().filter(|c| *c > 0));
    starts.sort_unstable();
    starts.dedup();
    let subtitles = if settings.dvd_subtitles {
        let l = settings.dvd_subtitle_language.trim().as_bytes();
        vec![match l {
            [a, b] => [*a, *b],
            _ => [0, 0],
        }]
    } else {
        Vec::new()
    };
    Ok(cfa4_dvd::TitleSetSpec {
        timing,
        widescreen,
        width: u16::try_from(w).unwrap_or(720),
        audio,
        subtitles,
        chapters: starts,
        region_mask: settings.dvd_region_mask,
        parental_level: settings.dvd_parental_level,
        parental_country: parental_country(&settings.dvd_parental_country),
    })
}

/// The Blu-ray video format and frame rate codes of an export: 1920x1080 at 23.976 / 24 fps
/// (progressive) or 25 / 29.97 fps (interlaced, 50 / 59.94 fields), 1280x720 at 23.976, 24, 50 or
/// 59.94 fps (progressive), 720x480 at 29.97 and 720x576 at 25 fps (interlaced).
pub(crate) fn bd_picture(w: u32, h: u32, rate: FrameRate, interlaced: bool) -> Result<(cfa4_bluray::VideoFormat, cfa4_bluray::FrameRate)> {
    use cfa4_bluray::{FrameRate as R, VideoFormat as F};
    let code = match (rate.num, rate.den) {
        (24000, 1001) => R::F23_976,
        (24, 1) => R::F24,
        (25, 1) => R::F25,
        (30000, 1001) => R::F29_97,
        (50, 1) => R::F50,
        (60000, 1001) => R::F59_94,
        _ => {
            return Err(ExportError::Unsupported(format!(
                "Blu-ray video runs at 23.976, 24, 25, 29.97, 50 or 59.94 fps, not {}: set the frame rate",
                rate.label()
            )));
        }
    };
    let format = match (w, h, code, interlaced) {
        (1920, 1080, R::F23_976 | R::F24, false) => F::P1080,
        (1920, 1080, R::F25 | R::F29_97, true) => F::I1080,
        (1280, 720, R::F23_976 | R::F24 | R::F50 | R::F59_94, false) => F::P720,
        (720, 480, R::F29_97, true) => F::I480,
        (720, 576, R::F25, true) => F::I576,
        _ => {
            return Err(ExportError::Unsupported(format!(
                "Blu-ray has no {w}x{h} {} at {} fps: 1920x1080 is 23.976 / 24p or 25 / 29.97 interlaced, 1280x720 is progressive at 23.976, 24, 50 or 59.94 fps,                  720x480 is 29.97 and 720x576 is 25 fps interlaced (set the frame size, frame rate and field order)",
                if interlaced { "interlaced" } else { "progressive" },
                rate.label()
            )));
        }
    };
    Ok((format, code))
}

/// What the Blu-ray authoring needs of an export; `chapters` are 90 kHz offsets of the chapter
/// markers.
pub(crate) fn bd_spec(
    settings: &ExportSettings,
    w: u32,
    h: u32,
    rate: FrameRate,
    audio: Option<&MpegAudio>,
    channels: usize,
    chapters: &[u64],
) -> Result<cfa4_bluray::BdSpec> {
    let (format, rate) = bd_picture(w, h, rate, settings.field_order != crate::FieldOrder::Progressive)?;
    let aspect = if h >= 720 || dvd_aspect(w, h, settings.pixel_aspect) == cfa4_mpeg2v::encode::AspectRatio::Dar16x9 {
        cfa4_bluray::Aspect::W16x9
    } else {
        cfa4_bluray::Aspect::W4x3
    };
    let audio = match audio {
        None => Vec::new(),
        Some(MpegAudio::Ac3(enc)) => {
            if enc.sample_rate() != 48_000 {
                return Err(ExportError::Unsupported(format!("Blu-ray AC-3 audio runs at 48 kHz, not {} Hz", enc.sample_rate())));
            }
            let layout = match channels {
                1 => cfa4_bluray::AudioLayout::Mono,
                2 => cfa4_bluray::AudioLayout::Stereo,
                6 => cfa4_bluray::AudioLayout::Surround,
                n => return Err(ExportError::Unsupported(format!("Blu-ray AC-3 audio is mono, stereo or 5.1, not {n} channels"))),
            };
            vec![cfa4_bluray::AudioSpec { layout, rate: cfa4_bluray::SampleRate::Hz48, language: *b"und" }]
        }
        Some(_) => return Err(ExportError::Unsupported("a Blu-ray folder carries AC-3 audio here: set the audio codec to AC-3".into())),
    };
    let video = cfa4_bluray::VideoSpec { coding: cfa4_bluray::VideoCoding::Mpeg2, format, rate, aspect };
    let chapters = chapters.iter().filter_map(|&c| i64::try_from(c).ok()).collect();
    let subtitles = if settings.bd_subtitles {
        let l = settings.bd_subtitle_language.trim().as_bytes();
        vec![cfa4_bluray::SubtitleSpec { language: <[u8; 3]>::try_from(l).unwrap_or(*b"und") }]
    } else {
        Vec::new()
    };
    Ok(cfa4_bluray::BdSpec { video, audio, subtitles, chapters })
}

enum Sink {
    Es(Out),
    Mux(Box<Muxer<Out>>),
}

/// The audio of an MPEG-2 export.
pub(crate) enum MpegAudio {
    /// DVD LPCM (program streams) of 16 or 24 bits.
    Lpcm { sample_rate: u32, channels: u32, bits: u32 },
    /// AAC access units with their ADTS header (transport streams); `priming` samples of encoder
    /// delay come before the first output sample.
    Aac { header: AdtsHeader, sample_rate: u32, priming: u32 },
    /// AC-3 syncframes of our encoder (program and transport streams).
    Ac3(Box<cfa4_ac3::Encoder>),
    /// MPEG-1 Layer II frames from our encoder (program and transport streams).
    Mp2 { enc: Box<cfa4_mpa::encode::Encoder>, sample_rate: u32 },
}

impl MpegAudio {
    /// An MP2 encoder for `channels` (1 or 2) at `sample_rate` and the nearest allowed bit rate.
    pub fn mp2(sample_rate: u32, channels: usize, kbps: u32) -> Result<MpegAudio> {
        let rate = crate::settings::mp2_bitrate_kbps(sample_rate, channels, kbps);
        let cfg = cfa4_mpa::encode::Config::new(sample_rate, channels, rate);
        let enc = cfa4_mpa::encode::Encoder::new(cfg).map_err(|e| ExportError::Unsupported(format!("MP2 audio: {e}")))?;
        Ok(MpegAudio::Mp2 { enc: Box::new(enc), sample_rate })
    }
}

/// The AC-3 bit rates (ATSC A/52 Table 5.18), kb/s.
pub const AC3_BITRATES: [u32; 19] = [32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 384, 448, 512, 576, 640];

/// AC-3 output lags the input by this many samples (the transform overlap).
const AC3_DELAY: i64 = 256;

/// An MPEG-2 export in progress.
pub(crate) struct MpegMux {
    sink: Sink,
    rate: FrameRate,
    audio: Option<MpegAudio>,
    /// Pictures and audio samples written so far.
    pictures: i64,
    samples: i64,
    /// Decode time of the first picture in frames: before 0 when B pictures delay the display.
    dts_base: i64,
    /// 20- and 24-bit LPCM goes in groups of two sample frames: an odd frame waits here
    /// (interleaved samples).
    pending: Vec<i32>,
    dvd: Option<DvdStage>,
    /// Soft 3:2 pulldown: picture times follow the field cadence, not the picture number.
    pulldown: bool,
    bd: Option<BdStage>,
    /// The muxer stream of the DVD subtitles, when there are any.
    subtitle_stream: Option<usize>,
}

fn mux_err(e: cfa4_mpegts::MuxError) -> ExportError {
    match e {
        cfa4_mpegts::MuxError::Io(e) => ExportError::Io(e.to_string()),
        cfa4_mpegts::MuxError::Unsupported(m) => ExportError::Unsupported(m),
    }
}

/// The time in 90 kHz ticks at which film picture `n` of a soft-pulldown stream is shown: the
/// pictures last 3, 2, 3, 2 fields of 1501.5 ticks (see `cfa4_mpeg2v::encode::pulldown_flags`),
/// so four pictures take 15015 ticks and every picture starts on a field.
pub(crate) fn pulldown_ticks(n: i64) -> i64 {
    let fields = 10 * n.div_euclid(4) + [0, 3, 5, 8][n.rem_euclid(4) as usize];
    (fields * 3003 + 1).div_euclid(2)
}

/// `n` ticks of a `num / den` clock in 90 kHz units, rounded down (also before 0, so that units
/// keep their spacing across it).
fn to_90k(n: i64, num: i64, den: i64) -> i64 {
    let t = (i128::from(n) * 90_000 * i128::from(den)).div_euclid(i128::from(num.max(1)));
    i64::try_from(t).unwrap_or(i64::MAX)
}

impl MpegMux {
    /// `dvd` is the title set of a DVD-Video export ([`dvd_spec`]), required for
    /// [`Mpeg2Container::Dvd`] and unused otherwise. `video` are the encoder's parameters: its VBV
    /// is the video buffer of the transport stream (T-STD) and of a program stream (P-STD).
    pub fn new(
        settings: &ExportSettings,
        rate: FrameRate,
        audio: Option<MpegAudio>,
        mux_rate: u64,
        dvd: Option<cfa4_dvd::TitleSetSpec>,
        bd: Option<cfa4_bluray::BdSpec>,
        video: Option<crate::MpegVideoInfo>,
    ) -> Result<Self> {
        let container = Mpeg2Container::of(settings);
        let mut stage = None;
        let mut bd_stage = None;
        let mut subtitle_streams = 0;
        let mut bd_subtitles = false;
        let out = if container == Mpeg2Container::Bdmv {
            let spec = bd.ok_or_else(|| ExportError::Encode("internal: a Blu-ray export needs its spec".into()))?;
            if settings.sink.is_some() || settings.output_file.is_some() {
                return Err(ExportError::Unsupported("a Blu-ray folder is written to disk, not to a stream or a sink".into()));
            }
            let dir = std::path::PathBuf::from(&settings.path);
            std::fs::create_dir_all(&dir).map_err(|e| ExportError::Io(format!("{}: {e}", settings.path)))?;
            let m2ts = dir.join(BD_STAGE);
            let out = Out::create_path(settings, &m2ts.to_string_lossy())?;
            bd_subtitles = !spec.subtitles.is_empty();
            bd_stage = Some(BdStage { dir, m2ts, spec });
            out
        } else if container == Mpeg2Container::Dvd {
            let spec = dvd.ok_or_else(|| ExportError::Encode("internal: a DVD-Video export needs its title set".into()))?;
            subtitle_streams = spec.subtitles.len();
            if settings.sink.is_some() || settings.output_file.is_some() {
                return Err(ExportError::Unsupported("a DVD-Video folder is written to disk, not to a stream or a sink".into()));
            }
            let dir = std::path::PathBuf::from(&settings.path);
            std::fs::create_dir_all(&dir).map_err(|e| ExportError::Io(format!("{}: {e}", settings.path)))?;
            // a title of a multi-title disc has its own staging file and no menu of its own
            let vob = dir.join(if settings.dvd_title > 0 { crate::dvd_titles::stage_name(settings.dvd_title) } else { DVD_STAGE.to_string() });
            let out = Out::create_path(settings, &vob.to_string_lossy())?;
            let menus = if settings.dvd_title > 0 { None } else { settings.dvd_menu.as_ref().map(|m| crate::dvd_menu::build(m, &spec)).transpose()? };
            stage = Some(DvdStage { dir, vob, spec, menus });
            out
        } else {
            Out::create(settings)?
        };
        let mut subtitle_first = None;
        let sink = match container {
            Mpeg2Container::Es => Sink::Es(out),
            Mpeg2Container::Bdmv => {
                let mut streams = vec![MuxCodec::Mpeg2Video];
                if matches!(audio, Some(MpegAudio::Ac3(_))) {
                    streams.push(MuxCodec::Ac3);
                }
                if bd_subtitles {
                    subtitle_first = Some(streams.len());
                    streams.push(MuxCodec::BdPresentationGraphics);
                }
                let mut mux = Muxer::new_bd(out, &streams, mux_rate.min(cfa4_mpegts::BD_MAX_MUX_RATE)).map_err(mux_err)?;
                if let Some(b) = video.and_then(|v| VideoBuffers::mpeg2(v.profile_and_level, v.vbv_buffer_bits, v.bit_rate)) {
                    mux.set_video_buffers(b);
                }
                Sink::Mux(Box::new(mux))
            }
            Mpeg2Container::Dvd => {
                let mut streams = vec![MuxCodec::Mpeg2Video];
                match &audio {
                    Some(MpegAudio::Lpcm { sample_rate, channels, bits }) => {
                        streams.push(MuxCodec::LpcmDvd { sample_rate: *sample_rate, channels: *channels, bits: *bits })
                    }
                    Some(MpegAudio::Ac3(_)) => streams.push(MuxCodec::Ac3),
                    Some(MpegAudio::Mp2 { .. }) => streams.push(MuxCodec::MpegAudio),
                    _ => {}
                }
                let subtitle_stream = streams.len();
                streams.extend(std::iter::repeat_n(MuxCodec::DvdSubpicture, subtitle_streams));
                subtitle_first = (subtitle_streams > 0).then_some(subtitle_stream);
                Sink::Mux(Box::new(Muxer::new_dvd(out, &streams).map_err(mux_err)?))
            }
            c => {
                let mut streams = vec![MuxCodec::Mpeg2Video];
                match &audio {
                    Some(MpegAudio::Lpcm { sample_rate, channels, bits }) => {
                        streams.push(MuxCodec::LpcmDvd { sample_rate: *sample_rate, channels: *channels, bits: *bits })
                    }
                    Some(MpegAudio::Aac { .. }) => streams.push(MuxCodec::AacAdts),
                    Some(MpegAudio::Ac3(_)) => streams.push(MuxCodec::Ac3),
                    Some(MpegAudio::Mp2 { .. }) => streams.push(MuxCodec::MpegAudio),
                    None => {}
                }
                let format = match c {
                    Mpeg2Container::Ts => MuxFormat::Ts,
                    Mpeg2Container::M2ts => MuxFormat::M2ts,
                    _ => MuxFormat::Ps,
                };
                let mut mux = Muxer::new(out, format, &streams, mux_rate).map_err(mux_err)?;
                if let Some(v) = video {
                    match format {
                        // the P-STD buffer is at least the VBV and the muxer's default
                        MuxFormat::Ps => {
                            mux.set_video_buffer(usize::try_from(v.vbv_buffer_bits / 8).unwrap_or(usize::MAX).max(Muxer::<Out>::DEFAULT_VIDEO_BUFFER))
                        }
                        _ => {
                            if let Some(b) = VideoBuffers::mpeg2(v.profile_and_level, v.vbv_buffer_bits, v.bit_rate) {
                                mux.set_video_buffers(b);
                            }
                        }
                    }
                }
                if let Some(MpegAudio::Aac { header, .. }) = &audio {
                    mux.set_audio_channels(1, header.channels());
                }
                Sink::Mux(Box::new(mux))
            }
        };
        let audio = if container.has_audio() { audio } else { None };
        Ok(MpegMux {
            sink,
            rate,
            audio,
            pictures: 0,
            samples: 0,
            dts_base: 0,
            pending: Vec::new(),
            dvd: stage,
            bd: bd_stage,
            subtitle_stream: subtitle_first,
            pulldown: container == Mpeg2Container::Dvd && settings.dvd_soft_pulldown(),
        })
    }

    /// Queue the DVD subtitle units (all of them: their times are known from the start).
    pub(crate) fn write_subtitles(&mut self, units: &[crate::dvd_subtitle::SubtitleUnit]) -> Result<()> {
        let (Some(stream), Sink::Mux(m)) = (self.subtitle_stream, &mut self.sink) else { return Ok(()) };
        for u in units {
            m.write(stream, &u.data, u.pts, Some(u.dts), true).map_err(mux_err)?;
        }
        Ok(())
    }

    /// Queue the Blu-ray subtitle segments (all of them: their times are known from the start).
    pub(crate) fn write_bd_subtitles(&mut self, segments: &[cfa4_bluray::pgs::Segment]) -> Result<()> {
        let (Some(stream), Sink::Mux(m)) = (self.subtitle_stream, &mut self.sink) else { return Ok(()) };
        for s in segments {
            m.write(stream, &s.data, s.pts, Some(s.dts), false).map_err(mux_err)?;
        }
        Ok(())
    }

    pub fn write_video(&mut self, packets: Vec<EncodedPacket>) -> Result<()> {
        for p in packets {
            match &mut self.sink {
                Sink::Es(out) => out.write_all(&p.data).map_err(|e| ExportError::Io(e.to_string()))?,
                Sink::Mux(m) => {
                    // decode order; the composition offset (in 1/num s) is how much later the
                    // picture is shown, and the first one is shown at 0
                    let offset = i64::from(p.composition_offset) / self.rate.den.max(1);
                    if self.pictures == 0 {
                        self.dts_base = -offset;
                    }
                    let dts = self.pictures + self.dts_base;
                    let (num, den) = (self.rate.num, self.rate.den);
                    let time = |n: i64| if self.pulldown { pulldown_ticks(n) } else { to_90k(n, num, den) };
                    m.write(0, &p.data, time(dts + offset), Some(time(dts)), p.key).map_err(mux_err)?;
                }
            }
            self.pictures += 1;
        }
        Ok(())
    }

    /// Planar samples of an LPCM, AC-3 or MP2 export.
    pub fn write_pcm(&mut self, planar: &[Vec<f32>]) -> Result<()> {
        if let (Some(MpegAudio::Ac3(enc)), Sink::Mux(_)) = (&mut self.audio, &self.sink) {
            let refs: Vec<&[f32]> = planar.iter().map(Vec::as_slice).collect();
            let frames = enc.encode(&refs).map_err(|e| ExportError::Encode(format!("AC-3: {e}")))?;
            return self.write_ac3(frames);
        }
        if let (Some(MpegAudio::Mp2 { enc, .. }), Sink::Mux(_)) = (&mut self.audio, &self.sink) {
            let ch = enc.config().channels;
            let n = planar.first().map_or(0, Vec::len);
            let silent = vec![0f32; n];
            let slices: Vec<&[f32]> = (0..ch).map(|c| planar.get(c).filter(|p| p.len() == n).map_or(&silent[..], |p| &p[..])).collect();
            let frames = enc.encode(&slices).map_err(|e| ExportError::Encode(format!("MP2: {e}")))?;
            return self.write_mp2(frames);
        }
        let (Some(MpegAudio::Lpcm { sample_rate, channels, bits }), Sink::Mux(m)) = (&self.audio, &mut self.sink) else { return Ok(()) };
        let n = planar.first().map_or(0, Vec::len);
        if n == 0 {
            return Ok(());
        }
        let (ch, bits) = (*channels as usize, *bits);
        // the samples quantised like a WAV export's, interleaved, after a frame held back last time
        let format = if bits == 24 { crate::SampleFormat::Int24 } else { crate::SampleFormat::Int16 };
        let held = self.pending.len() / ch.max(1);
        let mut frames = std::mem::take(&mut self.pending);
        frames.reserve(n * ch);
        for i in 0..n {
            for c in 0..ch {
                let v = planar.get(c).and_then(|p| p.get(i)).copied().unwrap_or(0.0);
                frames.push(format.quantise(v));
            }
        }
        if bits != 16 && (frames.len() / ch.max(1)) % 2 == 1 {
            self.pending = frames.split_off(frames.len() - ch);
        }
        let data = pack_dvd_lpcm(&frames, ch, bits);
        // the packet starts with the held frame, which is one sample period earlier
        let pts = to_90k(self.samples - held as i64, i64::from(*sample_rate), 1);
        if !data.is_empty() {
            m.write(1, &data, pts, None, true).map_err(mux_err)?;
        }
        self.samples += n as i64;
        Ok(())
    }

    /// AC-3 syncframes of 1536 samples, each shown [`AC3_DELAY`] samples before its input.
    fn write_ac3(&mut self, frames: Vec<Vec<u8>>) -> Result<()> {
        let (Some(MpegAudio::Ac3(enc)), Sink::Mux(m)) = (&self.audio, &mut self.sink) else { return Ok(()) };
        let rate = i64::from(enc.sample_rate());
        for f in frames {
            m.write(1, &f, to_90k(self.samples - AC3_DELAY, rate, 1), None, true).map_err(mux_err)?;
            self.samples += 1536;
        }
        Ok(())
    }

    /// The AC-3 encoder's last syncframes (the input it still holds, padded with silence).
    pub fn flush_ac3(&mut self) -> Result<()> {
        let Some(MpegAudio::Ac3(enc)) = &mut self.audio else { return Ok(()) };
        let frames = enc.flush().map_err(|e| ExportError::Encode(format!("AC-3: {e}")))?;
        self.write_ac3(frames)
    }

    /// AAC access units of `frame` samples each.
    pub fn write_aac(&mut self, units: Vec<Vec<u8>>, frame: u32) -> Result<()> {
        let (Some(MpegAudio::Aac { header, sample_rate, priming }), Sink::Mux(m)) = (&self.audio, &mut self.sink) else { return Ok(()) };
        for au in units {
            let mut data = header.bytes(au.len())?.to_vec();
            data.extend_from_slice(&au);
            let pts = to_90k(self.samples - i64::from(*priming), i64::from(*sample_rate), 1);
            m.write(1, &data, pts, None, true).map_err(mux_err)?;
            self.samples += i64::from(frame);
        }
        Ok(())
    }

    /// MP2 frames of 1152 samples; the first sample of the stream is the encoder's delay before
    /// the first input sample.
    fn write_mp2(&mut self, frames: Vec<Vec<u8>>) -> Result<()> {
        let (Some(MpegAudio::Mp2 { sample_rate, .. }), Sink::Mux(m)) = (&self.audio, &mut self.sink) else { return Ok(()) };
        for f in frames {
            let pts = to_90k(self.samples - cfa4_mpa::encode::DELAY as i64, i64::from(*sample_rate), 1);
            m.write(1, &f, pts, None, true).map_err(mux_err)?;
            self.samples += cfa4_mpa::encode::FRAME_SAMPLES as i64;
        }
        Ok(())
    }

    /// End the video with a sequence end code and finish the file; returns its size.
    pub fn finish(mut self, settings: &ExportSettings) -> Result<u64> {
        if let Some(MpegAudio::Mp2 { enc, .. }) = &mut self.audio {
            let rest = enc.flush();
            self.write_mp2(rest)?;
        }
        const SEQUENCE_END: [u8; 4] = [0, 0, 1, 0xB7];
        let io = |e: std::io::Error| ExportError::Io(e.to_string());
        let stage = self.dvd.take();
        let bd_stage = self.bd.take();
        let out = match self.sink {
            Sink::Es(mut out) => {
                out.write_all(&SEQUENCE_END).map_err(io)?;
                out
            }
            Sink::Mux(mut m) => {
                // a 20- / 24-bit group still missing its second frame: completed with silence
                if let Some(MpegAudio::Lpcm { sample_rate, channels, bits }) = &self.audio
                    && !self.pending.is_empty()
                {
                    let ch = *channels as usize;
                    let mut frames = self.pending.clone();
                    frames.resize(2 * ch, 0);
                    let pts = to_90k(self.samples - 1, i64::from(*sample_rate), 1);
                    m.write(1, &pack_dvd_lpcm(&frames, ch, *bits), pts, None, true).map_err(mux_err)?;
                }
                // the last picture is still queued; were it not, the stream merely lacks its end code
                if self.pictures > 0 {
                    m.append_to_last(0, &SEQUENCE_END).ok();
                }
                m.finish().map_err(mux_err)?
            }
        };
        if let Some(stage) = bd_stage {
            let clip = stage.m2ts.to_string_lossy().into_owned();
            out.publish(&clip)?;
            let authored =
                cfa4_bluray::write_disc_file(&stage.dir, &stage.m2ts, &stage.spec).map_err(|e| ExportError::Encode(format!("Blu-ray authoring: {e}")));
            // the staged clip is gone whether or not authoring worked
            let _ = std::fs::remove_file(&stage.m2ts);
            authored?;
            return Ok(dir_bytes(&stage.dir.join("BDMV")));
        }
        let Some(stage) = stage else { return out.finish(settings) };
        let vob = stage.vob.to_string_lossy().into_owned();
        out.publish(&vob)?;
        if settings.dvd_title > 0 {
            // a title of a multi-title disc: the disc is written when all titles are staged
            let bytes = std::fs::metadata(&stage.vob).map_err(|e| ExportError::Io(format!("{vob}: {e}")))?.len();
            settings.dvd_collect.push(settings.dvd_title, crate::dvd_titles::StagedTitle { vob: stage.vob, spec: stage.spec });
            return Ok(bytes);
        }
        let authored = match &stage.menus {
            Some(menus) => cfa4_dvd::write_disc_with_menus(&stage.dir, &stage.vob, &stage.spec, menus).map(drop),
            None => cfa4_dvd::write_disc(&stage.dir, &stage.vob, &stage.spec).map(drop),
        }
        .map_err(|e| ExportError::Encode(format!("DVD-Video authoring: {e}")));
        // the staged VOB is gone whether or not authoring worked
        let removed = std::fs::remove_file(&stage.vob);
        authored?;
        removed.map_err(|e| ExportError::Io(format!("{vob}: {e}")))?;
        let mut bytes = 0;
        for f in std::fs::read_dir(stage.dir.join("VIDEO_TS")).map_err(|e| ExportError::Io(e.to_string()))? {
            bytes += f.and_then(|f| f.metadata()).map(|m| m.len()).unwrap_or(0);
        }
        Ok(bytes)
    }
}

/// Interleaved samples (`ch` channels, whole frames; 20 and 24 bits: an even number of them) as
/// big-endian DVD LPCM: 16-bit samples one after the other; 20- and 24-bit ones in groups of two
/// frames, the upper 16 bits of the group's samples first, then their low 4 bits (two to a byte)
/// or low 8 bits.
pub(crate) fn pack_dvd_lpcm(frames: &[i32], ch: usize, bits: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(frames.len() * 3);
    if bits == 16 || ch == 0 {
        for &v in frames {
            out.extend_from_slice(&(v as i16).to_be_bytes());
        }
        return out;
    }
    let low = bits - 16;
    for group in frames.chunks_exact(2 * ch) {
        for &v in group {
            out.extend_from_slice(&((v >> low) as i16).to_be_bytes());
        }
        if low == 8 {
            out.extend(group.iter().map(|&v| v as u8));
        } else {
            for pair in group.chunks(2) {
                let nib = |k: usize| pair.get(k).map_or(0, |&v| (v & 0xF) as u8);
                out.push(nib(0) << 4 | nib(1));
            }
        }
    }
    out
}

/// Bytes of the files under `dir`.
fn dir_bytes(dir: &std::path::Path) -> u64 {
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    rd.flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => dir_bytes(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}
