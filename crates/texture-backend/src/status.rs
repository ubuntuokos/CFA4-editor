use cfa4_texture_model::{BackendKind, ChannelSemantic};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GpuVendor {
    Intel,
    Nvidia,
    Amd,
    /// Software or an unrecognised device: never in `verified_on`, so never `Supported`.
    Other,
}

/// How the backend may reach a user (R3.2, R3.4; plan D10).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Distribution {
    /// Linked or shipped with CFA4 (GPL-3-compatible licence).
    Bundled,
    /// Separate download, own sandboxed process (R3.2 AGPL exception).
    SeparateDownload,
    /// Must not be distributed or linked (for example the NVIDIA RTX SDK licence against GPL).
    Prohibited,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LicenceInfo {
    /// SPDX expression or the licence name.
    pub spdx: String,
    pub distribution: Distribution,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Maturity {
    Experimental,
    Stable,
}

/// What a backend declares about itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackendDescriptor {
    /// Same pattern as the manifest `backend_id`.
    pub id: String,
    pub version: String,
    pub kind: BackendKind,
    pub maturity: Maturity,
    pub licence: LicenceInfo,
    /// Channel semantics the backend can encode.
    pub channels: Vec<ChannelSemantic>,
    /// Largest width or height it accepts.
    pub max_dimension: u32,
    /// GPU features the decoder needs; empty for a CPU-only or container backend.
    pub required_gpu_features: Vec<String>,
    /// Features that improve speed or quality when present.
    pub optional_gpu_features: Vec<String>,
    /// Vendors on which the decode path was verified on real hardware (R1.15 for the rest).
    pub verified_on: Vec<GpuVendor>,
    /// True when the backend is built or shipped for this machine (a donor without a Linux build is not).
    pub runtime_available: bool,
}

/// What the device in front of us offers; filled by the capability resolver from the live device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeviceCaps {
    pub vendor: GpuVendor,
    pub features: BTreeSet<String>,
}

/// The six states the UI and the router distinguish (plan §5, §12).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Supported,
    SupportedWithLimitations,
    Unsupported,
    Experimental,
    BlockedLicense,
    BlockedRuntime,
}

/// Decides the status of `backend` on `device` (`None`: no GPU path is needed or asked for).
///
/// Order matters and is part of the contract: licence first, then the runtime, then missing
/// required features, then maturity and verification, then optional features.
pub fn evaluate(backend: &BackendDescriptor, device: Option<&DeviceCaps>) -> Status {
    if backend.licence.distribution == Distribution::Prohibited {
        return Status::BlockedLicense;
    }
    if !backend.runtime_available {
        return Status::BlockedRuntime;
    }
    let needs_gpu = !backend.required_gpu_features.is_empty();
    let Some(dev) = device else {
        // No device: only a backend with no GPU requirement works, and it is as verified as its maturity.
        if needs_gpu {
            return Status::Unsupported;
        }
        return match backend.maturity {
            Maturity::Stable => Status::Supported,
            Maturity::Experimental => Status::Experimental,
        };
    };
    if backend.required_gpu_features.iter().any(|f| !dev.features.contains(f)) {
        return Status::Unsupported;
    }
    if backend.maturity == Maturity::Experimental || (needs_gpu && !backend.verified_on.contains(&dev.vendor)) {
        return Status::Experimental;
    }
    if backend.optional_gpu_features.iter().any(|f| !dev.features.contains(f)) {
        return Status::SupportedWithLimitations;
    }
    Status::Supported
}
