//! AMD AMF hardware encoding in Export, through the FFmpeg backend (FFmpeg upgrade plan, part
//! F2e-2; decisions D2 and D8 of `docs/plans/CFA4-FFMPEG-9.1-001.md`).
//!
//! With File ▸ Export ▸ Media ▸ "Use hardware encoding when available" on (Hardware encoding
//! Auto), an H.264, H.265 or AV1 export on an AMD GPU with AMD's AMF runtime is encoded by FFmpeg's
//! AMF encoders (`h264_amf`, `hevc_amf`, `av1_amf`). Everything else goes to CFA4's own encoders,
//! exactly as before:
//!
//! - Hardware encoding is Off by default, so an export is the same bytes on every machine; AMF,
//!   like NVENC, is opt-in;
//! - the FFmpeg backend must be compiled in, accepted and switched on (Settings ▸ Media Backends);
//! - an export AMF cannot do as asked (HDR, interlaced, two-pass, CRF, non-square pixels, odd
//!   sizes…) is counted as declined and the software encoder takes it;
//! - an AMF encoder that does not start is also declined.
//!
//! An encoder that fails in the middle of an export ends it with an error that names it, as NVENC
//! does: the two encoders write different streams, so the rest cannot be handed over.
//!
//! The FFmpeg side (`crate::encoder`) is a generic FFmpeg video encoder; what is specific to a codec
//! lives here as plain functions over bytes: the Annex B or OBU packets turned into MP4 samples and
//! the `avcC` / `hvcC` / `av1C` records built from the parameter sets, which CFA4's own parsers
//! check. The tests run the same code path with the FFmpeg software encoders the build has.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use cfa4_export::{BitrateMode, ColorSignal, ExportSettings, FieldOrder, Format, H264Pass, H264Profile, HardwareEncoding};
use cfa4_isobmff::{Av1Config, AvcConfig, HevcConfig, HevcNalArray, SampleEntry};
use cfa4_time::FrameRate;
use serde::Serialize;

/// The router id of the AMF encoding route, as `routing.toml` names it (the same backend as the
/// AMF decoding route, in the `codec_encode` family).
pub const ROUTE_ID: &str = crate::amf::ROUTE_ID;

/// The router task of an AMF export, by bitstream.
pub fn route_task(b: Bitstream) -> &'static str {
    match b {
        Bitstream::H264 => "video.encode.h264",
        Bitstream::Hevc => "video.encode.hevc",
        Bitstream::Av1 => "video.encode.av1",
    }
}

/// Whether a routing order lets AMF encode: `ffmpeg-amf` is in it, ahead of CFA4's `software`
/// encoder when that is listed too.
pub fn amf_ahead_of_software(order: &[cfa4_route::BackendId]) -> bool {
    let at = |id: &str| order.iter().position(|b| b.as_str() == id);
    match (at(ROUTE_ID), at("software")) {
        (Some(amf), Some(sw)) => amf < sw,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// The routing table this process uses (the shipped one with the user's file on top), read once.
fn routing_table() -> Option<&'static cfa4_route::Table> {
    static TABLE: OnceLock<Option<cfa4_route::Table>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            let table = match cfa4_route::Table::user_file_path() {
                Some(path) => cfa4_route::Table::builtin_with_user_file(&path).map(|(t, warning)| {
                    if let Some(w) = warning {
                        log::warn!("routing table: {w}; using the shipped table");
                    }
                    t
                }),
                None => cfa4_route::Table::builtin(),
            };
            table.map_err(|e| log::warn!("routing table: {e}")).ok()
        })
        .as_ref()
}

/// Whether the routing table sends this export's encode task to AMF before the software encoder.
fn routed(b: Bitstream) -> bool {
    let Some(table) = routing_table() else { return false };
    let Ok(task) = cfa4_route::TaskId::new(route_task(b)) else { return false };
    amf_ahead_of_software(table.order(&task, cfa4_route::Family::CodecEncode))
}

/// Export formats and the AMF encoder FFmpeg has for each.
pub const ENCODERS: &[(Format, &str)] = &[(Format::H264, "h264_amf"), (Format::Hevc, "hevc_amf"), (Format::Av1, "av1_amf")];

/// The AMF encoder of an export format, if there is one.
pub fn encoder_for(format: Format) -> Option<&'static str> {
    ENCODERS.iter().find(|(f, _)| *f == format).map(|(_, e)| *e)
}

/// The bitstream an encoder writes, which decides how its packets become MP4 samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bitstream {
    /// H.264 in Annex B byte stream format (`avc1`).
    H264,
    /// H.265 in Annex B byte stream format (`hvc1`).
    Hevc,
    /// AV1 low-overhead OBUs (`av01`).
    Av1,
}

impl Bitstream {
    /// The bitstream of an export format, if the FFmpeg path writes it.
    pub fn of(format: Format) -> Option<Self> {
        match format {
            Format::H264 => Some(Self::H264),
            Format::Hevc => Some(Self::Hevc),
            Format::Av1 => Some(Self::Av1),
            _ => None,
        }
    }
}

/// Whether AMF encoding can be used on this machine, and why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EncodeStatus {
    /// AMF encoders the linked FFmpeg has.
    pub encoders: Vec<&'static str>,
    /// The AMD GPU found (its name), if any.
    pub gpu: Option<String>,
    /// Why AMF encoding is not used; `None` when it is ready.
    pub problem: Option<String>,
}

impl EncodeStatus {
    /// Whether AMF encoding is ready.
    pub fn ready(&self) -> bool {
        self.problem.is_none()
    }

    /// One line for Settings ▸ Media Backends and the Export window.
    pub fn summary(&self) -> String {
        match (&self.problem, &self.gpu) {
            (None, Some(gpu)) => format!("AMD AMF hardware encoding: ready on {gpu} ({})", self.encoders.join(", ")),
            (None, None) => format!("AMD AMF hardware encoding: ready ({})", self.encoders.join(", ")),
            (Some(why), _) => format!("AMD AMF hardware encoding: not used ({why})"),
        }
    }
}

/// Judges the facts in order (separate from the probing so it can be tested): the build's
/// encoders, an AMD GPU, then whether the AMF encoder starts.
#[cfg(any(feature = "ffmpeg", test))]
fn judge(encoders: Vec<&'static str>, gpu: Option<String>, starts: impl FnOnce() -> Result<(), String>) -> EncodeStatus {
    let problem = if encoders.is_empty() {
        Some("this FFmpeg was built without AMF (configure --enable-amf)".to_string())
    } else if gpu.is_none() {
        Some("no AMD GPU was found".to_string())
    } else {
        starts().err().map(|e| format!("the AMF encoder did not start ({e}); AMD's AMF runtime {} comes with AMD's proprietary driver", crate::amf::RUNTIME))
    };
    EncodeStatus { encoders, gpu, problem }
}

/// This process's AMF encoding status, probed once. Without the `ffmpeg` feature AMF is never used.
pub fn status() -> EncodeStatus {
    static STATUS: OnceLock<EncodeStatus> = OnceLock::new();
    STATUS.get_or_init(probe).clone()
}

#[cfg(feature = "ffmpeg")]
fn probe() -> EncodeStatus {
    let encoders: Vec<&'static str> = ENCODERS.iter().map(|(_, e)| *e).filter(|e| crate::encoder::has_encoder(e)).collect();
    let starts = || shielded(|| crate::encoder::try_open("h264_amf"));
    let status = judge(encoders, crate::amf::amd_gpu(), starts);
    log::info!("{}", status.summary());
    status
}

#[cfg(not(feature = "ffmpeg"))]
fn probe() -> EncodeStatus {
    EncodeStatus { encoders: Vec::new(), gpu: crate::amf::amd_gpu(), problem: Some("this build of CFA4 was made without the `ffmpeg` feature".into()) }
}

/// What the Export window says about AMF (`cfa4_export::register_hw_encoder_report`).
pub fn report() -> cfa4_export::HwEncoderReport {
    let s = status();
    let problem = s
        .problem
        .clone()
        .or_else(|| (!crate::registered()).then(|| "the FFmpeg backend is not registered".into()))
        .or_else(|| (!crate::enabled()).then(|| "the FFmpeg backend is switched off in Settings ▸ Media & Playback ▸ Media Backends".into()));
    cfa4_export::HwEncoderReport {
        name: "AMF".into(),
        formats: s.encoders.iter().filter_map(|e| ENCODERS.iter().find(|(_, x)| x == e).map(|(f, _)| f.label().to_string())).collect(),
        problem,
    }
}

static FORCE: std::sync::Mutex<Option<&'static str>> = std::sync::Mutex::new(None);
static FORCE_AMF: AtomicBool = AtomicBool::new(false);

/// Tests only: let the factory try the AMF encoder whatever [`status`] says, so the decline and
/// the software fallback can be exercised on machines without AMD hardware.
#[doc(hidden)]
pub fn force_attempt(on: bool) {
    FORCE_AMF.store(on, Ordering::Relaxed);
}

/// Tests only: have the factory open this FFmpeg encoder instead of the AMF one (a software
/// encoder of the same codec, or `h264_nvenc` on the reference machine), so the whole FFmpeg
/// export path runs where there is no AMD GPU. `None` restores AMF.
#[doc(hidden)]
pub fn force_encoder(name: Option<&'static str>) {
    *FORCE.lock().unwrap_or_else(|e| e.into_inner()) = name;
}

fn forced_encoder() -> Option<&'static str> {
    *FORCE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Tests only: whether the linked FFmpeg has the encoder `name` and it starts on this machine.
#[doc(hidden)]
pub fn encoder_starts(name: &str) -> Result<(), String> {
    #[cfg(feature = "ffmpeg")]
    {
        if !crate::encoder::has_encoder(name) {
            return Err(format!("this FFmpeg has no {name}"));
        }
        shielded(|| crate::encoder::try_open(name))
    }
    #[cfg(not(feature = "ffmpeg"))]
    {
        Err(format!("this build of CFA4 was made without the `ffmpeg` feature ({name})"))
    }
}

/// How the FFmpeg encoder is set up for one export.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub bitstream: Bitstream,
    pub width: u32,
    pub height: u32,
    /// Frames per second as a fraction.
    pub fps: (u32, u32),
    /// Target bitrate (the encoder's own rate control decides the peak).
    pub bitrate_kbps: u32,
    /// Frames between keyframes.
    pub keyint: u32,
}

/// Why AMF does not take this export (the software encoder does), or the encoder's configuration.
pub fn config(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Result<Config, String> {
    let Some(bitstream) = Bitstream::of(format) else {
        return Err("only H.264, H.265 and AV1 exports".into());
    };
    if s.format.is_mxf() {
        return Err("only MP4 / MOV exports".into());
    }
    if s.signal != ColorSignal::default() {
        return Err(format!("the colour signal {:?} (this path writes BT.709 SDR)", s.signal));
    }
    if !matches!(s.h264_pass, H264Pass::Single) || s.bitrate_mode == BitrateMode::Vbr2Pass {
        return Err("two-pass VBR".into());
    }
    if s.bitrate_mode == BitrateMode::Crf {
        return Err("CRF (constant quality)".into());
    }
    // what only an FFmpeg encoder option sets (see `crate::encoder`): the encoder chooses its own
    // rate control, level and Main / High profile
    if s.bitrate_mode == BitrateMode::Cbr {
        return Err("constant bitrate (this path sets a target bitrate only)".into());
    }
    if s.h264_level.is_some() && bitstream == Bitstream::H264 {
        return Err("a fixed H.264 level (the encoder chooses the level)".into());
    }
    if s.h264_profile != H264Profile::High && bitstream == Bitstream::H264 {
        return Err(format!("the {} profile (the encoder chooses Main or High, so only High is guaranteed)", s.h264_profile.label()));
    }
    if s.max_bitrate_kbps.is_some() {
        return Err("a maximum bitrate (this path sets a target bitrate only)".into());
    }
    if s.pixel_aspect.is_some_and(|(n, d)| n != d) {
        return Err("non-square pixels".into());
    }
    if s.field_order != FieldOrder::Progressive {
        return Err("interlaced output".into());
    }
    if w == 0 || h == 0 || !w.is_multiple_of(2) || !h.is_multiple_of(2) {
        return Err("the encoder needs nonzero even dimensions".into());
    }
    if w > u32::from(u16::MAX) || h > u32::from(u16::MAX) {
        return Err(format!("{w}x{h} does not fit an MP4 sample entry"));
    }
    let (Ok(num), Ok(den)) = (u32::try_from(rate.num), u32::try_from(rate.den)) else {
        return Err("frame rate".into());
    };
    if num == 0 || den == 0 || i32::try_from(num).is_err() || i32::try_from(den).is_err() {
        return Err("frame rate".into());
    }
    let kbps = s.bitrate_kbps.max(100);
    Ok(Config {
        bitstream,
        width: w,
        height: h,
        fps: (num, den),
        bitrate_kbps: kbps,
        keyint: s.keyframe_distance.filter(|k| *k > 0).unwrap_or_else(|| (f64::from(num) / f64::from(den) * 2.0).round().max(1.0) as u32),
    })
}

/// The Export encoder factory (`cfa4_export::register_encoder`; see the module documentation).
pub fn factory(format: Format, w: u32, h: u32, rate: FrameRate, s: &ExportSettings) -> Option<cfa4_export::Result<Box<dyn cfa4_export::VideoEncoder>>> {
    if s.hardware_encoding != HardwareEncoding::Auto {
        return None;
    }
    let forced = forced_encoder();
    let name = forced.or_else(|| encoder_for(format))?;
    // a machine without AMF, or with the backend off, is not a hardware attempt: the NVENC factory
    // or the software encoder runs, and nothing is counted
    if forced.is_none() && !FORCE_AMF.load(Ordering::Relaxed) && (!status().ready() || !crate::registered() || !crate::enabled()) {
        return None;
    }
    // the routing table decides whether AMF comes before CFA4's software encoder (ADR 0004); a
    // table that puts `software` first, or leaves `ffmpeg-amf` out, keeps AMF closed
    if forced.is_none() && !Bitstream::of(format).is_some_and(routed) {
        return None;
    }
    let declined = |why: &str| {
        log::info!("hardware encoding ({name}) declined: {why}");
        cfa4_export::note_hw_encode_declined();
        None
    };
    let cfg = match config(format, w, h, rate, s) {
        Ok(c) => c,
        Err(why) => return declined(&why),
    };
    match open(name, &cfg) {
        Ok(enc) => {
            log::info!("hardware encoding: {name} takes the {} export", format.label());
            cfa4_export::note_hw_encode_session();
            Some(Ok(enc))
        }
        Err(why) => declined(&why),
    }
}

#[cfg(feature = "ffmpeg")]
fn open(name: &'static str, cfg: &Config) -> Result<Box<dyn cfa4_export::VideoEncoder>, String> {
    shielded(|| crate::encoder::FfmpegEncoder::open(name, cfg)).map(|e| Box::new(e) as Box<dyn cfa4_export::VideoEncoder>)
}

/// Runs `f` with a panic in the bindings turned into an error (`crate::guarded`).
#[cfg(feature = "ffmpeg")]
fn shielded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    crate::guarded(|| Ok(f())).unwrap_or_else(|e| Err(e.to_string()))
}

#[cfg(not(feature = "ffmpeg"))]
fn open(_: &'static str, _: &Config) -> Result<Box<dyn cfa4_export::VideoEncoder>, String> {
    Err("this build of CFA4 was made without the `ffmpeg` feature".into())
}

// ---- bitstream → MP4 -------------------------------------------------------------------------

/// The NAL units of an Annex B byte stream (start codes and trailing zero bytes removed).
pub fn annex_b_units(data: &[u8]) -> Vec<&[u8]> {
    let mut starts = Vec::new();
    let mut i = 0;
    while i + 3 <= data.len() {
        if data[i] == 0 && data[i + 1] == 0 && data[i + 2] == 1 {
            starts.push(i + 3);
            i += 3;
        } else {
            i += 1;
        }
    }
    let mut units = Vec::with_capacity(starts.len());
    for (k, &s) in starts.iter().enumerate() {
        let end = starts.get(k + 1).map_or(data.len(), |n| n - 3);
        let mut unit = &data[s..end.max(s)];
        // the zero byte of a 4-byte start code and trailing_zero_8bits belong to no unit
        while let [rest @ .., 0] = unit {
            unit = rest;
        }
        if !unit.is_empty() {
            units.push(unit);
        }
    }
    units
}

/// The NAL unit type of an H.264 or H.265 NAL unit.
pub fn nal_type(b: Bitstream, nal: &[u8]) -> Option<u8> {
    match b {
        Bitstream::H264 => nal.first().map(|x| x & 0x1f),
        Bitstream::Hevc => nal.first().filter(|_| nal.len() >= 2).map(|x| (x >> 1) & 0x3f),
        Bitstream::Av1 => None,
    }
}

/// Parameter sets met in a stream, each once, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ParameterSets {
    pub vps: Vec<Vec<u8>>,
    pub sps: Vec<Vec<u8>>,
    pub pps: Vec<Vec<u8>>,
    /// AV1: the sequence header OBU (with its header).
    pub sequence_header: Option<Vec<u8>>,
}

impl ParameterSets {
    /// Whether the sets a sample entry needs are all there.
    pub fn complete(&self, b: Bitstream) -> bool {
        match b {
            Bitstream::H264 => !self.sps.is_empty() && !self.pps.is_empty(),
            Bitstream::Hevc => !self.vps.is_empty() && !self.sps.is_empty() && !self.pps.is_empty(),
            Bitstream::Av1 => self.sequence_header.is_some(),
        }
    }

    fn add(list: &mut Vec<Vec<u8>>, nal: &[u8]) {
        if !list.iter().any(|x| x == nal) {
            list.push(nal.to_vec());
        }
    }

    /// Takes the parameter sets of encoder extradata: Annex B, or an `avcC` / `hvcC` / `av1C`
    /// record, or (AV1) bare OBUs.
    pub fn from_extradata(b: Bitstream, data: &[u8]) -> Result<Self, String> {
        let mut p = Self::default();
        match b {
            Bitstream::H264 if data.first() == Some(&1) => {
                let c = AvcConfig::parse(data).map_err(|e| format!("unreadable avcC extradata: {e}"))?;
                p.sps = c.sps;
                p.pps = c.pps;
            }
            Bitstream::Hevc if data.first() == Some(&1) => {
                let c = HevcConfig::parse(data).map_err(|e| format!("unreadable hvcC extradata: {e}"))?;
                for a in c.arrays {
                    let list = match a.nal_type {
                        32 => &mut p.vps,
                        33 => &mut p.sps,
                        34 => &mut p.pps,
                        _ => continue,
                    };
                    for n in &a.nalus {
                        Self::add(list, n);
                    }
                }
            }
            Bitstream::H264 | Bitstream::Hevc => {
                p.collect(b, data);
            }
            Bitstream::Av1 if data.first().is_some_and(|m| m & 0x80 != 0) => {
                let c = Av1Config::parse(data).map_err(|e| format!("unreadable av1C extradata: {e}"))?;
                p.collect(b, &c.config_obus);
            }
            Bitstream::Av1 => p.collect(b, data),
        }
        Ok(p)
    }

    /// Adds the parameter sets in one packet (H.264 / H.265 Annex B, AV1 OBUs).
    pub fn collect(&mut self, b: Bitstream, data: &[u8]) {
        match b {
            Bitstream::Av1 => {
                for obu in obus(data) {
                    if obu.kind == OBU_SEQUENCE_HEADER && self.sequence_header.is_none() {
                        self.sequence_header = Some(obu.bytes.to_vec());
                    }
                }
            }
            _ => {
                for nal in annex_b_units(data) {
                    match (b, nal_type(b, nal)) {
                        (Bitstream::H264, Some(7)) => Self::add(&mut self.sps, nal),
                        (Bitstream::H264, Some(8)) => Self::add(&mut self.pps, nal),
                        (Bitstream::Hevc, Some(32)) => Self::add(&mut self.vps, nal),
                        (Bitstream::Hevc, Some(33)) => Self::add(&mut self.sps, nal),
                        (Bitstream::Hevc, Some(34)) => Self::add(&mut self.pps, nal),
                        _ => {}
                    }
                }
            }
        }
    }

    /// The MP4 sample entry of a `w`×`h` stream with these parameter sets.
    pub fn sample_entry(&self, b: Bitstream, w: u32, h: u32) -> Result<SampleEntry, String> {
        let (ew, eh) = (u16::try_from(w).map_err(|_| "width")?, u16::try_from(h).map_err(|_| "height")?);
        if !self.complete(b) {
            return Err("the encoder wrote no parameter sets".into());
        }
        match b {
            Bitstream::H264 => {
                for n in self.sps.iter().chain(&self.pps) {
                    if u16::try_from(n.len()).is_err() {
                        return Err("an H.264 parameter set is too long for an avcC record".into());
                    }
                }
                if self.sps.first().is_none_or(|s| s.len() < 4) {
                    return Err("the encoder's H.264 SPS is truncated".into());
                }
                Ok(SampleEntry::avc(AvcConfig::new(self.sps.clone(), self.pps.clone(), 4), ew, eh))
            }
            Bitstream::Hevc => Ok(SampleEntry::hevc(hevc_config(&self.vps, &self.sps, &self.pps, (w, h))?, ew, eh)),
            Bitstream::Av1 => Ok(SampleEntry::av1(av1_config(self.sequence_header.as_deref().unwrap_or_default())?, ew, eh)),
        }
    }
}

/// Bytes of the H.265 SPS RBSP before the general profile / tier / level record.
const PTL_START: usize = 1;
/// General profile space / tier / profile (1 byte), compatibility flags (4), constraint flags (6), level (1).
const PTL_LEN: usize = 12;

/// The `hvcC` record of a stream of `size` pictures whose parameter sets are these (NAL units with
/// their headers). Nothing is invented: profile, tier, flags, level, chroma format, bit depths and
/// temporal layers come from the first SPS (parsed with `cfa4_hevc`). This path writes HEVC Main
/// (8-bit 4:2:0); a stream that says otherwise is refused.
pub fn hevc_config(vps: &[Vec<u8>], sps: &[Vec<u8>], pps: &[Vec<u8>], size: (u32, u32)) -> Result<HevcConfig, String> {
    for (list, name) in [(vps, "VPS"), (sps, "SPS"), (pps, "PPS")] {
        for nal in list {
            if nal.len() <= 2 || u16::try_from(nal.len()).is_err() {
                return Err(format!("the encoder's H.265 {name} cannot go in an hvcC record"));
            }
        }
    }
    let first = sps.first().ok_or("the encoder wrote no H.265 SPS")?;
    let rbsp = cfa4_bitstream::unescape_rbsp(first.get(2..).unwrap_or_default());
    let parsed = cfa4_hevc::params::Sps::parse(&rbsp).map_err(|e| format!("unreadable H.265 SPS: {e}"))?;
    let ptl_bytes = rbsp.get(PTL_START..PTL_START + PTL_LEN).ok_or("the H.265 SPS is truncated before its profile / tier / level")?;
    let constraints = ptl_bytes.get(5..11).ok_or("the H.265 SPS is truncated before its constraint flags")?;
    let general_constraint_indicator_flags = constraints.iter().fold(0u64, |acc, b| (acc << 8) | u64::from(*b));
    let temporal_id_nested = rbsp.first().is_some_and(|b| b & 1 != 0);
    let ptl = &parsed.ptl;
    if ptl.profile_space != 0 || ptl.profile_idc != 1 {
        return Err(format!("the encoder wrote H.265 profile {} (space {}), not Main", ptl.profile_idc, ptl.profile_space));
    }
    if parsed.chroma_format_idc != 1 || parsed.bit_depth_luma != 8 || parsed.bit_depth_chroma != 8 {
        return Err(format!(
            "the encoder wrote chroma format {} at {}/{} bits, not 8-bit 4:2:0",
            parsed.chroma_format_idc, parsed.bit_depth_luma, parsed.bit_depth_chroma
        ));
    }
    let (_, _, w, h) = parsed.crop_rect();
    if (w, h) != size {
        return Err(format!("the encoder wrote {w}x{h} pictures for a {}x{} export", size.0, size.1));
    }
    let array = |nal_type: u8, list: &[Vec<u8>]| HevcNalArray { completeness: true, nal_type, nalus: list.to_vec() };
    Ok(HevcConfig {
        general_profile_space: ptl.profile_space,
        general_tier_flag: ptl.tier,
        general_profile_idc: ptl.profile_idc,
        general_profile_compatibility_flags: ptl.compatibility,
        general_constraint_indicator_flags,
        general_level_idc: ptl.level_idc,
        min_spatial_segmentation_idc: 0,
        parallelism_type: 0,
        chroma_format_idc: 1,
        bit_depth_luma: 8,
        bit_depth_chroma: 8,
        avg_frame_rate: 0,
        constant_frame_rate: 0,
        num_temporal_layers: u8::try_from(parsed.max_sub_layers_minus1.saturating_add(1)).map_err(|_| "temporal layers".to_string())?,
        temporal_id_nested,
        length_size: 4,
        arrays: vec![array(32, vps), array(33, sps), array(34, pps)],
    })
}

/// AV1 OBU types (AV1 spec 6.2.2).
const OBU_SEQUENCE_HEADER: u8 = 1;
const OBU_TEMPORAL_DELIMITER: u8 = 2;
const OBU_PADDING: u8 = 15;

/// One OBU of a packet: its type, whole bytes (header included) and payload.
#[derive(Clone, Copy, Debug)]
pub struct Obu<'a> {
    pub kind: u8,
    pub bytes: &'a [u8],
    pub payload: &'a [u8],
}

/// Reads a LEB128 value (AV1 spec 4.10.5) at `data[at..]`: the value and the bytes it took.
fn leb128(data: &[u8], at: usize) -> Option<(u64, usize)> {
    let mut v = 0u64;
    for i in 0..8 {
        let b = *data.get(at + i)?;
        v |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Some((v, i + 1));
        }
    }
    None
}

/// The OBUs of an AV1 packet (low-overhead format). A damaged OBU ends the list.
pub fn obus(data: &[u8]) -> Vec<Obu<'_>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at < data.len() {
        let h = data[at];
        let kind = (h >> 3) & 0x0f;
        let ext = h & 0x04 != 0;
        let has_size = h & 0x02 != 0;
        let mut p = at + 1 + usize::from(ext);
        let end = if has_size {
            let Some((size, n)) = leb128(data, p) else { break };
            p += n;
            match usize::try_from(size).ok().and_then(|s| p.checked_add(s)) {
                Some(e) if e <= data.len() => e,
                _ => break,
            }
        } else {
            data.len()
        };
        if p > end {
            break;
        }
        out.push(Obu { kind, bytes: &data[at..end], payload: &data[p..end] });
        at = end;
    }
    out
}

/// The `av1C` record of a stream whose sequence header OBU is `seq_obu` (header included).
pub fn av1_config(seq_obu: &[u8]) -> Result<Av1Config, String> {
    let obu = obus(seq_obu).into_iter().find(|o| o.kind == OBU_SEQUENCE_HEADER).ok_or("the encoder wrote no AV1 sequence header")?;
    let s = cfa4_av1::header::SequenceHeader::parse(obu.payload).map_err(|e| format!("unreadable AV1 sequence header: {e}"))?;
    let c = &s.color;
    // the record wants the OBU with its size field (AV1-ISOBMFF 2.3.4)
    let config_obus = if obu.bytes[0] & 0x02 != 0 { obu.bytes.to_vec() } else { with_size_field(obu) };
    Ok(Av1Config {
        seq_profile: s.profile,
        seq_level_idx_0: s.seq_level_idx[0],
        seq_tier_0: s.seq_tier[0],
        high_bitdepth: c.bit_depth > 8,
        twelve_bit: c.bit_depth == 12,
        monochrome: c.mono_chrome,
        chroma_subsampling_x: c.subsampling_x != 0,
        chroma_subsampling_y: c.subsampling_y != 0,
        chroma_sample_position: c.chroma_sample_position,
        initial_presentation_delay_minus_one: None,
        config_obus,
    })
}

fn with_size_field(obu: Obu<'_>) -> Vec<u8> {
    let header_len = obu.bytes.len() - obu.payload.len();
    let mut out = obu.bytes[..header_len].to_vec();
    out[0] |= 0x02;
    let mut n = obu.payload.len() as u64;
    loop {
        let b = (n & 0x7f) as u8;
        n >>= 7;
        out.push(if n > 0 { b | 0x80 } else { b });
        if n == 0 {
            break;
        }
    }
    out.extend_from_slice(obu.payload);
    out
}

/// One encoder packet as an MP4 sample: H.264 / H.265 NAL units with 4-byte length prefixes and
/// without parameter sets, access unit delimiters or end-of-sequence / end-of-stream markers (the
/// parameter sets are in the sample entry); AV1 OBUs without temporal delimiters and padding.
pub fn to_sample(b: Bitstream, data: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(data.len() + 16);
    match b {
        Bitstream::Av1 => {
            let list = obus(data);
            let used: usize = list.iter().map(|o| o.bytes.len()).sum();
            if used != data.len() {
                return Err("the encoder wrote a damaged AV1 packet".into());
            }
            for o in list {
                if o.kind == OBU_TEMPORAL_DELIMITER || o.kind == OBU_PADDING {
                    continue;
                }
                if o.bytes[0] & 0x02 == 0 {
                    out.extend(with_size_field(o));
                } else {
                    out.extend_from_slice(o.bytes);
                }
            }
        }
        _ => {
            for nal in annex_b_units(data) {
                let t = nal_type(b, nal).ok_or("an empty NAL unit")?;
                let dropped = match b {
                    Bitstream::H264 => matches!(t, 7..=11),
                    _ => matches!(t, 32..=37),
                };
                if dropped {
                    continue;
                }
                let n = u32::try_from(nal.len()).map_err(|_| "a NAL unit over 4 GiB")?;
                out.extend_from_slice(&n.to_be_bytes());
                out.extend_from_slice(nal);
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "encode_tests.rs"]
mod tests;
