//! H.266/VVC in the media pool (ADR 0013, VVC-02): recognition of VVC MP4 entries and raw Annex B
//! files, and the answer when nothing can decode them.
//!
//! Decoding runs in the `cfa4-vvc-decode` helper (VVdeC), shipped in the `cfa4-restricted-extras`
//! package, behind the `vvc-external` cargo feature and the `CFA4_VVC_DECODER` environment
//! variable ([`crate::vvc_external`]). Without them a VVC file is recognised and answered with a
//! message that names the package, never a crash and never a wrong decoder (a VVC stream is never
//! given to another codec's decoder).

use std::path::PathBuf;

use cfa4_isobmff::{CodecConfig, SampleEntry};
use cfa4_media::{MediaError, SharedSource};

use crate::CodecError;
use crate::Result;
use crate::video::VideoDecoder;

/// Where the `cfa4-restricted-extras` package installs the helper (`packaging/linux/stage-vvc.sh`);
/// used when [`DECODER_ENV`] is not set.
pub const DEFAULT_HELPER: &str = "/opt/cfa4/vvc/bin/cfa4-vvc-decode";

/// The environment variable naming the helper executable.
pub const DECODER_ENV: &str = "CFA4_VVC_DECODER";

/// How the VVC video is framed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Framing {
    AnnexB,
    Mp4,
}

impl Framing {
    pub fn label(self) -> &'static str {
        match self {
            Framing::AnnexB => "Annex B",
            Framing::Mp4 => "MP4",
        }
    }
}

/// The package name in messages.
pub const EXTRAS_PACKAGE: &str = "cfa4-restricted-extras";

/// The user-facing answer for a VVC file nothing can decode: recognised, with the way to get it.
pub fn unsupported_message(framing: Framing) -> String {
    format!("H.266/VVC video ({}) is recognised, but its decoder is not installed: it comes with the {EXTRAS_PACKAGE} package", framing.label())
}

/// The state of the VVC decoder, for the settings page and the media pool (VVC-TEST-022).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VvcStatus {
    /// A helper started and said hello.
    pub available: bool,
    /// The helper that was tried.
    pub helper: Option<PathBuf>,
    /// The decoder library version the helper reported.
    pub version: Option<String>,
    /// One line for the user.
    pub message: String,
}

/// Whether VVC can be decoded here. Starts the helper once (and stops it); never panics.
pub fn status() -> VvcStatus {
    #[cfg(feature = "vvc-external")]
    {
        crate::vvc_external::status()
    }
    #[cfg(not(feature = "vvc-external"))]
    {
        VvcStatus { available: false, helper: None, version: None, message: format!("VVdeC decoder: not installed ({EXTRAS_PACKAGE} package)") }
    }
}

/// Id of the VVC decoder in Settings ▸ Media Backends.
pub const BACKEND_ID: &str = "vvdec";

/// The report for Settings ▸ Media Backends: cheap (no helper is started), and visible whether or
/// not the `cfa4-restricted-extras` package is there (VVC-TEST-022).
pub fn report() -> cfa4_media::BackendReport {
    let compiled_in = cfg!(feature = "vvc-external");
    #[cfg(feature = "vvc-external")]
    let helper = crate::vvc_external::configured_helper();
    #[cfg(not(feature = "vvc-external"))]
    let helper: Option<PathBuf> = None;
    let available = compiled_in && helper.as_ref().is_some_and(|p| p.is_file());
    let problem = if !compiled_in {
        Some(format!("this build has no VVC decoder; it comes with the {EXTRAS_PACKAGE} package"))
    } else if helper.is_none() {
        Some(format!("the VVdeC decoder is not installed ({EXTRAS_PACKAGE} package; {DECODER_ENV} is not set)"))
    } else if !available {
        Some(format!("the VVdeC decoder {} does not exist", helper.as_ref().map(|p| p.display().to_string()).unwrap_or_default()))
    } else {
        None
    };
    cfa4_media::BackendReport {
        id: BACKEND_ID.into(),
        name: "VVdeC".into(),
        role: "H.266/VVC decoding (separate process)".into(),
        compiled_in,
        available,
        enabled: cfa4_media::backend_enabled(BACKEND_ID),
        license: Some("BSD-3-Clause-Clear".into()),
        location: helper.map(|p| p.display().to_string()),
        problem,
        restricted: vec![cfa4_media::RestrictedItem {
            id: "vvdec".into(),
            name: "VVdeC decoder".into(),
            purpose: "H.266/VVC decoding (VVdeC)".into(),
            available,
        }],
        restricted_package: Some(EXTRAS_PACKAGE.into()),
        ..Default::default()
    }
}

/// Registers [`report`] for Settings ▸ Media Backends. The apps call it at startup.
pub fn register_status() {
    cfa4_media::register_backend(cfa4_media::BackendEntry { id: BACKEND_ID, report });
}

/// Decoder factory for VVC MP4 entries (`vvc1`, `vvi1`): the external decoder when configured,
/// otherwise the "not installed" answer. Takes no other codec's entries.
pub fn vvc_factory(e: &SampleEntry) -> Option<Result<Box<dyn VideoDecoder>>> {
    let CodecConfig::Vvc { vvcc } = &e.codec else { return None };
    #[cfg(feature = "vvc-external")]
    {
        crate::vvc_external::mp4_decoder(vvcc)
    }
    #[cfg(not(feature = "vvc-external"))]
    {
        let _ = vvcc;
        Some(Err(CodecError::Unsupported(unsupported_message(Framing::Mp4))))
    }
}

/// Decoder for access units in Annex B framing, as MPEG-TS carries them (parameter sets in the
/// stream): the external decoder when it is configured, otherwise the "not installed" answer.
pub fn annexb_decoder() -> Result<Box<dyn VideoDecoder>> {
    #[cfg(feature = "vvc-external")]
    {
        match crate::vvc_external::configured_helper() {
            Some(helper) => Ok(Box::new(crate::vvc_external::ExternalVvcDecoder::new(&helper, 0)?)),
            None => Err(CodecError::Unsupported(format!(
                "H.266/VVC video (MPEG-TS) is recognised, but its decoder is not available: {DECODER_ENV} names no helper ({EXTRAS_PACKAGE} package)"
            ))),
        }
    }
    #[cfg(not(feature = "vvc-external"))]
    {
        Err(CodecError::Unsupported(unsupported_message(Framing::AnnexB)))
    }
}

/// The VVC decoder as a backend of the compute router (`cfa4-route`, ADR 0004 / ADR 0013): it
/// takes `video.decode.vvc…` tasks on the CPU when the helper is installed and the backend is
/// switched on, and says why it does not otherwise. Any other task is declined, so a VVC stream is
/// never given to another codec's decoder and no other stream to this one.
struct VvdecRoute {
    id: cfa4_route::BackendId,
}

impl cfa4_route::Backend for VvdecRoute {
    fn id(&self) -> &cfa4_route::BackendId {
        &self.id
    }

    fn devices<'a>(&self, inventory: &'a cfa4_route::Inventory) -> Vec<&'a cfa4_route::Device> {
        inventory.devices().iter().filter(|d| d.kind == cfa4_route::DeviceKind::Cpu).collect()
    }

    fn accepts(&self, task: &cfa4_route::Task, _device: &cfa4_route::Device) -> std::result::Result<(), String> {
        if task.family != cfa4_route::Family::CodecDecode || !task.id.as_str().starts_with("video.decode.vvc") {
            return Err("VVdeC only decodes H.266/VVC".into());
        }
        let r = report();
        if !r.enabled {
            return Err("the VVdeC decoder is switched off in Settings ▸ Media Backends".into());
        }
        match r.problem {
            Some(problem) => Err(problem),
            None => Ok(()),
        }
    }
}

/// The backend to register with the router (`Router::register`). `None` only if the shipped id
/// were invalid, which a test rules out.
pub fn route_backend() -> Option<std::sync::Arc<dyn cfa4_route::Backend>> {
    let id = cfa4_route::BackendId::new(BACKEND_ID).ok()?;
    Some(std::sync::Arc::new(VvdecRoute { id }))
}

fn answer(name: &str, head: &[u8]) -> Option<std::result::Result<SharedSource, MediaError>> {
    if !cfa4_vvc::detect_annexb(head) {
        return None;
    }
    Some(Err(MediaError::Unsupported(format!("{name}: {}", unsupported_message(Framing::AnnexB)))))
}

#[cfg(feature = "vvc-external")]
fn external(name: &str, head: &[u8], reader: &cfa4_media::SharedReader) -> Option<std::result::Result<SharedSource, MediaError>> {
    if !cfa4_vvc::detect_annexb(head) {
        return None;
    }
    let helper = crate::vvc_external::configured_helper()?;
    Some(crate::vvc_external::VvcAnnexBSource::open(name, reader.clone(), helper).map(|s| std::sync::Arc::new(s) as SharedSource).map_err(Into::into))
}

#[cfg(not(feature = "vvc-external"))]
fn external(_name: &str, _head: &[u8], _reader: &cfa4_media::SharedReader) -> Option<std::result::Result<SharedSource, MediaError>> {
    None
}

/// Byte opener: a VVC Annex B file opens through the external decoder when it is configured,
/// otherwise it is answered with `Unsupported`.
pub fn opener(name: &str, bytes: std::sync::Arc<[u8]>) -> Option<std::result::Result<SharedSource, MediaError>> {
    let reader: cfa4_media::SharedReader = std::sync::Arc::new(cfa4_media::reader::MemReader(bytes.clone()));
    external(name, &bytes, &reader).or_else(|| answer(name, &bytes))
}

/// Reader opener: like [`opener`], from the sniffed head only (the file is never read whole).
pub fn reader_opener(name: &str, head: &[u8], reader: &cfa4_media::SharedReader) -> Option<std::result::Result<SharedSource, MediaError>> {
    external(name, head, reader).or_else(|| answer(name, head))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unrelated_data_is_not_vvc() {
        assert!(opener("x", std::sync::Arc::from(vec![0u8; 100])).is_none());
        assert!(opener("x", std::sync::Arc::from(Vec::new())).is_none());
    }

    #[test]
    fn vvc_entries_are_answered_never_given_to_another_codec() {
        let entry = SampleEntry::vvc(Vec::new(), 64, 48);
        assert!(vvc_factory(&entry).is_some());
        let hevc = SampleEntry::hevc(Default::default(), 64, 48);
        assert!(vvc_factory(&hevc).is_none());
        for f in crate::BUILTIN_FACTORIES.iter().filter(|f| !std::ptr::fn_addr_eq(**f, vvc_factory as crate::VideoDecoderFactory)) {
            assert!(f(&entry).is_none(), "another factory takes vvc1");
        }
    }

    #[test]
    fn the_router_sends_vvc_to_vvdec_then_ffmpeg_and_nothing_else_to_vvdec() {
        use cfa4_route::{Device, Family, Table, Task};
        let backend = route_backend().unwrap_or_else(|| panic!("the route id must be valid"));
        assert_eq!(backend.id().as_str(), BACKEND_ID);
        let table = Table::builtin().unwrap_or_else(|e| panic!("{e}"));
        let task = Task::new("video.decode.vvc", Family::CodecDecode).unwrap_or_else(|e| panic!("{e}"));
        let order: Vec<&str> = table.order(&task.id, Family::CodecDecode).iter().map(|b| b.as_str()).collect();
        assert_eq!(order, ["vvdec", "ffmpeg"]);
        let cpu = Device::cpu();
        let hevc = Task::new("video.decode.hevc", Family::CodecDecode).unwrap_or_else(|e| panic!("{e}"));
        assert!(backend.accepts(&hevc, &cpu).is_err());
        let encode = Task::new("video.decode.vvc", Family::CodecEncode).unwrap_or_else(|e| panic!("{e}"));
        assert!(backend.accepts(&encode, &cpu).is_err());
        // a VVC task is declined with a reason when the package is not there, accepted when it is
        match backend.accepts(&task, &cpu) {
            Ok(()) => assert!(report().available),
            Err(why) => assert!(!why.is_empty()),
        }
    }

    #[test]
    fn a_missing_package_is_a_visible_disabled_state() {
        let r = report();
        assert_eq!(r.id, BACKEND_ID);
        assert_eq!(r.restricted.len(), 1);
        assert_eq!(r.restricted_package.as_deref(), Some(EXTRAS_PACKAGE));
        if !r.available {
            assert!(r.problem.as_deref().is_some_and(|p| p.contains(EXTRAS_PACKAGE) || p.contains("VVdeC")), "{:?}", r.problem);
        }
        register_status();
        assert!(cfa4_media::backend_reports().iter().any(|b| b.id == BACKEND_ID));
    }

    #[cfg(not(feature = "vvc-external"))]
    #[test]
    fn without_the_extras_vvc_is_a_clear_error() {
        let entry = SampleEntry::vvc(Vec::new(), 64, 48);
        match vvc_factory(&entry) {
            Some(Err(CodecError::Unsupported(m))) => assert!(m.contains(EXTRAS_PACKAGE), "{m}"),
            _ => panic!("expected Unsupported"),
        }
        let s = status();
        assert!(!s.available && s.message.contains(EXTRAS_PACKAGE));
    }
}
