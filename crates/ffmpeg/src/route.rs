//! The `ffmpeg` backend of the compute router (`cfa4-route`, ADR 0004 / ADR 0005).
//!
//! FFmpeg decodes on the CPU in this first step; its hardware paths (VA-API, Vulkan) come with
//! measurements later. It takes codec decoding when it is compiled in, registered (a GPL-3
//! FFmpeg >= `MIN_VERSION` was found) and switched on; encoding through FFmpeg is not wired yet.

use std::sync::Arc;

use cfa4_route::{Backend, BackendId, Device, DeviceKind, Family, Inventory, Task};

/// The router id of this backend, as `routing.toml` names it.
pub const ROUTE_ID: &str = "ffmpeg";

struct FfmpegRoute {
    id: BackendId,
}

impl Backend for FfmpegRoute {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        inventory.devices().iter().filter(|d| d.kind == DeviceKind::Cpu).collect()
    }

    fn accepts(&self, task: &Task, _device: &Device) -> Result<(), String> {
        let crosscheck = task.family == Family::Compute && task.id.as_str() == crate::CROSSCHECK_TASK_ID;
        if task.family != Family::CodecDecode && !crosscheck {
            return Err("FFmpeg only decodes, and reads files for Media QC's second opinion, in this version of CFA4".into());
        }
        if !crate::compiled_in() {
            return Err("this build of CFA4 was made without the FFmpeg backend".into());
        }
        if !crate::registered() {
            return Err(format!("no usable FFmpeg (GPL-3 build, {} or later) was found", crate::min_version_text()));
        }
        if !crate::enabled() {
            return Err("the FFmpeg backend is switched off in Settings ▸ Media Backends".into());
        }
        Ok(())
    }
}

/// The backend to register with the router (`Router::register`). `None` only if the shipped id
/// were invalid, which a test rules out.
pub fn route_backend() -> Option<Arc<dyn Backend>> {
    let id = BackendId::new(ROUTE_ID).ok()?;
    Some(Arc::new(FfmpegRoute { id }))
}

/// The `ffmpeg-amf` route: codec decoding on an AMD GPU through FFmpeg's AMF decoders
/// ([`crate::amf`], FFmpeg upgrade plan F2e-1). It needs everything the `ffmpeg` route needs,
/// plus a ready AMF status; otherwise the router passes over it with the reason.
struct AmfRoute {
    id: BackendId,
}

impl Backend for AmfRoute {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        inventory.gpus().filter(|d| d.vendor == cfa4_route::Vendor::Amd).collect()
    }

    fn accepts(&self, task: &Task, device: &Device) -> Result<(), String> {
        if task.family != Family::CodecDecode {
            return Err("AMF hardware encoding is not wired yet (FFmpeg upgrade plan F2e-2)".into());
        }
        FfmpegRoute { id: self.id.clone() }.accepts(task, device)?;
        if !cfa4_codecs::hw::hardware_decoding() {
            return Err("Hardware decoding is Off in Settings ▸ Playback".into());
        }
        match crate::amf::status().problem {
            None => Ok(()),
            Some(why) => Err(why),
        }
    }

    fn serves(&self, family: Family) -> bool {
        family == Family::CodecDecode
    }
}

/// The AMF route to register with the router. `None` only if the shipped id were invalid, which a
/// test rules out.
pub fn amf_route_backend() -> Option<Arc<dyn Backend>> {
    let id = BackendId::new(crate::amf::ROUTE_ID).ok()?;
    Some(Arc::new(AmfRoute { id }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_route::{Preferences, Router, Table};

    #[test]
    fn the_route_id_is_valid_and_in_the_shipped_table() {
        let Some(backend) = route_backend() else { panic!("route id must be valid") };
        assert_eq!(backend.id().as_str(), ROUTE_ID);
        let table = Table::builtin().unwrap_or_else(|e| panic!("{e}"));
        let text = format!("{table:?}");
        assert!(text.contains("\"ffmpeg\""), "routing.toml must name the ffmpeg backend");
    }

    #[test]
    fn declines_encoding_and_explains_why_it_declines_decoding() {
        let Some(backend) = route_backend() else { panic!("route id must be valid") };
        let cpu = Device::cpu();
        let encode = Task::new("video.encode.h264", Family::CodecEncode).unwrap_or_else(|e| panic!("{e}"));
        assert!(backend.accepts(&encode, &cpu).is_err());
        let decode = Task::new("video.decode.h264.422.10bit", Family::CodecDecode).unwrap_or_else(|e| panic!("{e}"));
        // nothing registered FFmpeg in this test process: declined with a reason, never a panic
        let reason = backend.accepts(&decode, &cpu).err().unwrap_or_default();
        assert!(!reason.is_empty());
    }

    #[test]
    fn takes_the_qc_second_opinion_when_it_is_usable_and_says_why_when_it_is_not() {
        let Some(backend) = route_backend() else { panic!("route id must be valid") };
        let cpu = Device::cpu();
        let task = Task::new(crate::CROSSCHECK_TASK_ID, Family::Compute).unwrap_or_else(|e| panic!("{e}"));
        let reason = backend.accepts(&task, &cpu).err().unwrap_or_default();
        assert!(!reason.is_empty(), "nothing registered FFmpeg here: declined with a reason");
        let other = Task::new("audio.denoise", Family::Compute).unwrap_or_else(|e| panic!("{e}"));
        assert!(backend.accepts(&other, &cpu).is_err(), "other compute work stays off FFmpeg");
    }

    #[test]
    fn the_shipped_table_routes_the_second_opinion_to_ffmpeg_only() {
        let table = Table::builtin().unwrap_or_else(|e| panic!("{e}"));
        let task = Task::new(crate::CROSSCHECK_TASK_ID, Family::Compute).unwrap_or_else(|e| panic!("{e}"));
        let order: Vec<&str> = table.order(&task.id, Family::Compute).iter().map(|b| b.as_str()).collect();
        assert_eq!(order, ["ffmpeg"]);
    }

    #[test]
    fn the_amf_route_is_in_the_shipped_table_and_takes_only_amd_gpus() {
        let Some(backend) = amf_route_backend() else { panic!("route id must be valid") };
        assert_eq!(backend.id().as_str(), crate::amf::ROUTE_ID);
        let table = Table::builtin().unwrap_or_else(|e| panic!("{e}"));
        assert!(format!("{table:?}").contains("\"ffmpeg-amf\""), "routing.toml must name the ffmpeg-amf backend");
        assert!(backend.serves(Family::CodecDecode) && !backend.serves(Family::CodecEncode));
        let gpu = |id: &str, vendor| Device {
            id: cfa4_route::DeviceId::new(id).unwrap_or_else(|e| panic!("{e}")),
            kind: DeviceKind::Gpu,
            vendor,
            name: id.into(),
            driver: None,
            pci_device: None,
            free_memory_mb: None,
        };
        let inv = Inventory::new([gpu("renderd128", cfa4_route::Vendor::Nvidia), gpu("renderd129", cfa4_route::Vendor::Amd)]);
        let devices: Vec<_> = backend.devices(&inv).iter().map(|d| d.name.clone()).collect();
        assert_eq!(devices, ["renderd129"]);
        // nothing registered FFmpeg here and there is no AMF runtime: declined with a reason
        let decode = Task::new("video.decode.av1", Family::CodecDecode).unwrap_or_else(|e| panic!("{e}"));
        let amd = gpu("renderd130", cfa4_route::Vendor::Amd);
        assert!(!backend.accepts(&decode, &amd).err().unwrap_or_default().is_empty());
        let encode = Task::new("video.encode.h264", Family::CodecEncode).unwrap_or_else(|e| panic!("{e}"));
        assert!(backend.accepts(&encode, &amd).err().unwrap_or_default().contains("F2e-2"));
    }

    #[test]
    fn the_router_passes_over_an_unregistered_ffmpeg_with_a_reason() {
        let Some(backend) = route_backend() else { panic!("route id must be valid") };
        let table = Table::builtin().unwrap_or_else(|e| panic!("{e}"));
        let mut router = Router::new(table, Inventory::new([Device::cpu()]), Preferences::default());
        router.register(backend);
        let task = Task::new("video.decode.hevc.422.10bit", Family::CodecDecode).unwrap_or_else(|e| panic!("{e}"));
        let chain = router.chain(&task);
        let text = format!("{chain:?}");
        assert!(text.contains("ffmpeg"), "{text}");
    }
}
