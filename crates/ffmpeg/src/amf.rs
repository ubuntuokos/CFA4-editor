//! AMD AMF hardware decoding in the FFmpeg backend (FFmpeg upgrade plan, part F2e-1; decisions
//! D2 and D8 of `docs/plans/CFA4-FFMPEG-9.1-001.md`).
//!
//! On an AMD GPU with AMD's AMF runtime installed, the FFmpeg backend decodes H.264, HEVC, AV1
//! and VP9 with FFmpeg's AMF decoders (`h264_amf`, `hevc_amf`, `av1_amf`, `vp9_amf`) instead of
//! its software decoders. The runtime (`libamfrt64.so.1`) belongs to AMD's proprietary driver
//! package and is loaded by FFmpeg at run time, the way NVENC loads NVIDIA's driver; with the open
//! `amdgpu` + Mesa stack alone it is missing, and the software decoder runs (the engine's own
//! VA-API path serves those machines for the codecs it supports).
//!
//! The software decoder stays the reference and the fallback: AMF is used only when Settings ▸
//! Playback ▸ Hardware decoding is Auto, the build has the decoder, an AMD GPU is present and the
//! AMF decoder starts. A decoder that does not start, or fails later, gives way to the software
//! decoder for that source; the switch is counted in `perf.stats` (hardware fallbacks).
//! H.264, HEVC, AV1 and VP9 decoding is exactly specified, so a working hardware decoder yields
//! the same pictures as the software one.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Serialize;

/// The router id of the AMF decoding route, as `routing.toml` names it.
pub const ROUTE_ID: &str = "ffmpeg-amf";

/// The AMF runtime FFmpeg loads (part of AMD's proprietary driver package).
pub const RUNTIME: &str = "libamfrt64.so.1";

/// FFmpeg codec names and the AMF decoder FFmpeg has for each.
pub const DECODERS: &[(&str, &str)] = &[("h264", "h264_amf"), ("hevc", "hevc_amf"), ("av1", "av1_amf"), ("vp9", "vp9_amf")];

/// The AMF decoder for the FFmpeg codec `codec` (as `avcodec_get_name` names it), if there is one.
pub fn decoder_for(codec: &str) -> Option<&'static str> {
    DECODERS.iter().find(|(c, _)| *c == codec).map(|(_, d)| *d)
}

/// Whether AMF decoding can be used on this machine, and why not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AmfStatus {
    /// AMF decoders the linked FFmpeg has.
    pub decoders: Vec<&'static str>,
    /// The AMD GPU found (its name), if any.
    pub gpu: Option<String>,
    /// Why AMF decoding is not used; `None` when it is ready.
    pub problem: Option<String>,
}

impl AmfStatus {
    /// Whether AMF decoding is ready.
    pub fn ready(&self) -> bool {
        self.problem.is_none()
    }

    /// One line for Settings ▸ Media Backends.
    pub fn summary(&self) -> String {
        match (&self.problem, &self.gpu) {
            (None, Some(gpu)) => format!("AMD AMF hardware decoding: ready on {gpu} ({})", self.decoders.join(", ")),
            (None, None) => format!("AMD AMF hardware decoding: ready ({})", self.decoders.join(", ")),
            (Some(why), _) => format!("AMD AMF hardware decoding: not used ({why})"),
        }
    }
}

/// Judges the facts in order (separate from the probing so it can be tested): the build's
/// decoders, an AMD GPU, then whether the AMF decoder starts.
#[cfg(any(feature = "ffmpeg", test))]
fn judge(decoders: Vec<&'static str>, gpu: Option<String>, starts: impl FnOnce() -> Result<(), String>) -> AmfStatus {
    let problem = if decoders.is_empty() {
        Some("this FFmpeg was built without AMF (configure --enable-amf)".to_string())
    } else if gpu.is_none() {
        Some("no AMD GPU was found".to_string())
    } else {
        starts().err().map(|e| format!("the AMF decoder did not start ({e}); AMD's AMF runtime {RUNTIME} comes with AMD's proprietary driver"))
    };
    AmfStatus { decoders, gpu, problem }
}

/// The AMD GPU of this machine's device inventory (`/sys/class/drm` render nodes), by name.
fn amd_gpu() -> Option<String> {
    let inventory = cfa4_route::probe::probe(std::path::Path::new("/"));
    inventory.gpus().find(|d| d.vendor == cfa4_route::Vendor::Amd).map(|d| d.name.clone())
}

/// This process's AMF status, probed once. Without the `ffmpeg` feature AMF is never used.
pub fn status() -> AmfStatus {
    static STATUS: OnceLock<AmfStatus> = OnceLock::new();
    STATUS.get_or_init(probe).clone()
}

#[cfg(feature = "ffmpeg")]
fn probe() -> AmfStatus {
    let decoders: Vec<&'static str> = DECODERS.iter().map(|(_, d)| *d).filter(|d| crate::backend::has_decoder(d)).collect();
    let open = |d: &str| crate::guarded(|| crate::backend::open_decoder(d).map_err(crate::Error::Media)).map_err(|e| e.to_string());
    let status = judge_each(decoders, amd_gpu(), open);
    log::info!("{}", status.summary());
    status
}

/// Judges every AMF decoder of the build on its own: the status keeps only the decoders that
/// start, so one that fails (or is missing) leaves its codec in software and not the others.
/// Not ready only when none starts. Decoders are opened only when an AMD GPU is present.
#[cfg(any(feature = "ffmpeg", test))]
fn judge_each(decoders: Vec<&'static str>, gpu: Option<String>, open: impl Fn(&str) -> Result<(), String>) -> AmfStatus {
    let mut working = Vec::new();
    let mut failed = Vec::new();
    let starts = || {
        for d in &decoders {
            match open(d) {
                Ok(()) => working.push(*d),
                Err(e) => failed.push(format!("{d}: {e}")),
            }
        }
        if working.is_empty() { Err(failed.join("; ")) } else { Ok(()) }
    };
    let mut status = judge(decoders.clone(), gpu, starts);
    if status.ready() {
        status.decoders = working;
    }
    status
}

#[cfg(not(feature = "ffmpeg"))]
fn probe() -> AmfStatus {
    AmfStatus { decoders: Vec::new(), gpu: amd_gpu(), problem: Some("this build of CFA4 was made without the `ffmpeg` feature".into()) }
}

static FORCE: AtomicBool = AtomicBool::new(false);

/// Tests only: try the AMF decoder whatever [`status`] says, so the fallback to the software
/// decoder can be exercised on machines without AMD hardware.
#[doc(hidden)]
pub fn force_attempt(on: bool) {
    FORCE.store(on, Ordering::Relaxed);
}

/// Whether `first` comes before `other` in a routing order: `first` must be listed, `other` may
/// be missing.
pub fn ahead_of(order: &[cfa4_route::BackendId], first: &str, other: &str) -> bool {
    let at = |id: &str| order.iter().position(|b| b.as_str() == id);
    match (at(first), at(other)) {
        (Some(a), Some(b)) => a < b,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

/// The routing table this process uses (the shipped one with the user's file on top), read once.
pub(crate) fn routing_table() -> Option<&'static cfa4_route::Table> {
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

/// The router task of decoding `codec` (an FFmpeg codec name).
pub fn decode_task(codec: &str) -> String {
    format!("video.decode.{codec}")
}

/// Whether the routing order for decoding `codec` puts `ffmpeg-amf` ahead of the FFmpeg backend's
/// software decoders (`ffmpeg`): a table that leaves AMF out, or puts it later, keeps it closed.
pub fn decode_routed_in(table: &cfa4_route::Table, codec: &str) -> bool {
    cfa4_route::TaskId::new(decode_task(codec))
        .is_ok_and(|task| ahead_of(table.order(&task, cfa4_route::Family::CodecDecode), ROUTE_ID, crate::route::ROUTE_ID))
}

/// The AMF decoder a new video decoder of `codec` should try, if any.
#[cfg_attr(not(feature = "ffmpeg"), allow(dead_code))]
pub(crate) fn decoder_to_try(codec: &str) -> Option<&'static str> {
    let decoder = decoder_for(codec)?;
    if !cfa4_codecs::hw::hardware_decoding() {
        return None;
    }
    if FORCE.load(Ordering::Relaxed) {
        return Some(decoder);
    }
    // the routing table decides whether AMF comes before FFmpeg's software decoders (ADR 0004)
    let routed = routing_table().is_some_and(|t| decode_routed_in(t, codec));
    // only a decoder this build has: a missing one keeps its codec in software, not the others
    let status = status();
    (routed && status.ready() && status.decoders.contains(&decoder)).then_some(decoder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_routing_order_decides_whether_amf_may_decode() {
        let ids = |names: &[&str]| names.iter().map(|n| cfa4_route::BackendId::new(*n).unwrap()).collect::<Vec<_>>();
        assert!(ahead_of(&ids(&["software", "ffmpeg-amf", "ffmpeg"]), "ffmpeg-amf", "ffmpeg"));
        assert!(!ahead_of(&ids(&["software", "ffmpeg", "ffmpeg-amf"]), "ffmpeg-amf", "ffmpeg"));
        assert!(!ahead_of(&ids(&["software", "ffmpeg"]), "ffmpeg-amf", "ffmpeg"));
        assert!(ahead_of(&ids(&["ffmpeg-amf"]), "ffmpeg-amf", "ffmpeg"));
        let table = cfa4_route::Table::builtin().unwrap();
        for codec in ["h264", "hevc", "av1", "vp9"] {
            assert!(decode_routed_in(&table, codec), "{codec}: the shipped table routes AMF");
        }
        let user = cfa4_route::Table::parse("[compute.default]\ncodec_decode = [\"software\", \"ffmpeg\"]\n").unwrap();
        assert!(!decode_routed_in(&table.merged(user), "h264"), "a user table without ffmpeg-amf keeps AMF closed");
    }

    #[test]
    fn maps_the_four_codecs() {
        assert_eq!(decoder_for("h264"), Some("h264_amf"));
        assert_eq!(decoder_for("hevc"), Some("hevc_amf"));
        assert_eq!(decoder_for("av1"), Some("av1_amf"));
        assert_eq!(decoder_for("vp9"), Some("vp9_amf"));
        assert_eq!(decoder_for("mpeg2video"), None);
        assert_eq!(decoder_for("libdav1d"), None);
    }

    #[test]
    fn judges_in_order_and_names_the_runtime() {
        let all = vec!["h264_amf", "hevc_amf"];
        let s = judge(Vec::new(), Some("Radeon".into()), || Ok(()));
        assert!(s.problem.as_deref().unwrap_or_default().contains("--enable-amf"), "{s:?}");
        let s = judge(all.clone(), None, || panic!("not tried without a GPU"));
        assert_eq!(s.problem.as_deref(), Some("no AMD GPU was found"));
        let s = judge(all.clone(), Some("Radeon".into()), || Err("Unknown error occurred".into()));
        let why = s.problem.clone().unwrap_or_default();
        assert!(why.contains(RUNTIME) && why.contains("Unknown error occurred"), "{why}");
        assert!(s.summary().contains("not used"), "{}", s.summary());
        let s = judge(all, Some("Radeon RX 7600".into()), || Ok(()));
        assert!(s.ready());
        assert_eq!(s.summary(), "AMD AMF hardware decoding: ready on Radeon RX 7600 (h264_amf, hevc_amf)");
    }

    #[test]
    fn one_decoder_failing_leaves_the_others_usable() {
        let all = vec!["h264_amf", "hevc_amf", "av1_amf"];
        let s = judge_each(all.clone(), Some("Radeon".into()), |d| if d == "h264_amf" { Err("no session".into()) } else { Ok(()) });
        assert!(s.ready(), "{s:?}");
        assert_eq!(s.decoders, ["hevc_amf", "av1_amf"]);
        let s = judge_each(all.clone(), Some("Radeon".into()), |_| Err("no runtime".into()));
        assert!(!s.ready());
        assert!(s.problem.unwrap_or_default().contains("h264_amf: no runtime"));
        let s = judge_each(all, None, |_| panic!("not opened without an AMD GPU"));
        assert_eq!(s.problem.as_deref(), Some("no AMD GPU was found"));
    }

    #[test]
    fn hardware_decoding_off_means_no_amf() {
        force_attempt(true);
        cfa4_codecs::hw::set_hardware_decoding(false);
        assert_eq!(decoder_to_try("h264"), None);
        cfa4_codecs::hw::set_hardware_decoding(true);
        assert_eq!(decoder_to_try("h264"), Some("h264_amf"));
        assert_eq!(decoder_to_try("prores"), None);
        force_attempt(false);
    }
}
