// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! `cfa4.adapter/v1` descriptor types, TOML parser and validator.

use std::collections::BTreeMap;

use serde::Deserialize;

use crate::error::AdapterError;
use crate::semver::is_semver;

/// Schema identifier accepted by this crate.
pub const SCHEMA_VERSION: &str = "cfa4.adapter/v1";
/// Longest identifier, matching `cfa4-route`.
pub const MAX_ID_LEN: usize = 64;
/// Largest descriptor text accepted (bytes), matching `routing.toml`.
pub const MAX_DESCRIPTOR_BYTES: usize = 256 * 1024;
/// Most capabilities on one adapter.
pub const MAX_CAPABILITIES: usize = 64;
/// Longest `display_name` in Unicode scalars.
pub const MAX_DISPLAY_NAME_CHARS: usize = 128;

/// Execution form of an adapter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum AdapterKind {
    #[serde(alias = "native_media", alias = "in_process")]
    NativeMedia,
    #[serde(alias = "fallback_media", alias = "system_library")]
    FallbackMedia,
    #[serde(alias = "gpu_backend")]
    GpuBackend,
    #[serde(alias = "isolated_worker", alias = "native_worker")]
    IsolatedWorker,
    #[serde(alias = "ai_worker")]
    AiWorker,
    #[serde(alias = "audio_tts")]
    AudioTts,
    #[serde(alias = "control_surface")]
    ControlSurface,
}

impl AdapterKind {
    /// Canonical TOML / audit name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::NativeMedia => "NativeMedia",
            Self::FallbackMedia => "FallbackMedia",
            Self::GpuBackend => "GpuBackend",
            Self::IsolatedWorker => "IsolatedWorker",
            Self::AiWorker => "AiWorker",
            Self::AudioTts => "AudioTts",
            Self::ControlSurface => "ControlSurface",
        }
    }

    /// Isolated or AI workers need a sandbox profile and a worker protocol.
    pub fn is_worker(self) -> bool {
        matches!(self, Self::IsolatedWorker | Self::AiWorker)
    }
}

/// GPL-3 compatibility of the adapter licence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
pub enum LicenseStatus {
    #[serde(alias = "compatible")]
    Compatible,
    #[serde(alias = "incompatible")]
    Incompatible,
    #[serde(alias = "pending_review")]
    PendingReview,
}

impl LicenseStatus {
    /// `Enabled` is allowed only for [`Self::Compatible`].
    pub fn may_enable(self) -> bool {
        matches!(self, Self::Compatible)
    }

    /// Canonical name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compatible => "Compatible",
            Self::Incompatible => "Incompatible",
            Self::PendingReview => "PendingReview",
        }
    }
}

/// One versioned capability.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CapabilitySpec {
    pub id: String,
    pub version: u32,
    #[serde(default)]
    pub params: BTreeMap<String, ParamValue>,
}

/// Capability parameter: strings and integers only (no floats).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Integer(i64),
    Text(String),
    Bool(bool),
}

/// Licence block of a descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LicenseInfo {
    pub spdx: String,
    pub gpl3_compat: LicenseStatus,
    #[serde(default)]
    pub weight_license: Option<String>,
}

/// Kind-dependent start information.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entrypoint {
    #[serde(default)]
    pub rust_crate: Option<String>,
    #[serde(default)]
    pub rust_symbol: Option<String>,
    #[serde(default)]
    pub library: Option<String>,
    #[serde(default)]
    pub min_version: Option<String>,
    #[serde(default)]
    pub binary: Option<String>,
    #[serde(default)]
    pub host_crate: Option<String>,
    #[serde(default)]
    pub env_override: Option<String>,
    #[serde(default)]
    pub manifest: Option<String>,
}

/// GPU / NPU need.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccelNeed {
    #[default]
    None,
    Optional,
    Required,
}

/// Resource limits; integers only.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResourceProfile {
    pub cpu_threads_max: u32,
    pub ram_mib_max: u32,
    #[serde(default)]
    pub gpu: AccelNeed,
    #[serde(default)]
    pub vram_mib_min: u32,
    #[serde(default)]
    pub npu: AccelNeed,
}

/// Where the adapter comes from.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub source: String,
    pub source_revision: String,
    pub build: String,
    #[serde(default)]
    pub sha256: String,
    #[serde(default)]
    pub signature: String,
}

/// Optional platform pin.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Platform {
    #[serde(default)]
    pub os: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

/// A parsed `cfa4.adapter/v1` descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AdapterDescriptor {
    pub schema_version: String,
    pub adapter_id: String,
    pub display_name: String,
    pub kind: AdapterKind,
    pub version: String,
    #[serde(default)]
    pub capabilities: Vec<CapabilitySpec>,
    pub license: LicenseInfo,
    pub entrypoint: Entrypoint,
    #[serde(default, deserialize_with = "de_worker_protocol")]
    pub worker_protocol: Option<String>,
    pub resource_profile: ResourceProfile,
    pub sandbox_profile: String,
    pub fallback_priority: i32,
    pub provenance: Provenance,
    #[serde(default)]
    pub route_backend_id: Option<String>,
    #[serde(default)]
    pub min_ffmpeg_version: Option<String>,
    #[serde(default)]
    pub platform: Option<Platform>,
    #[serde(default)]
    pub network: Option<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

fn de_worker_protocol<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Proto {
        Int(i64),
        Text(String),
    }
    match Option::<Proto>::deserialize(deserializer)? {
        None => Ok(None),
        Some(Proto::Int(n)) => Ok(Some(n.to_string())),
        Some(Proto::Text(s)) => Ok(Some(s)),
    }
}

/// Parse a TOML descriptor and validate it.
pub fn parse_descriptor_toml(text: &str) -> Result<AdapterDescriptor, AdapterError> {
    if text.len() > MAX_DESCRIPTOR_BYTES {
        return Err(AdapterError::SchemaInvalid(format!("descriptor is {} bytes; the limit is {MAX_DESCRIPTOR_BYTES}", text.len())));
    }
    let value: toml::Value = toml::from_str(text).map_err(|e| AdapterError::SchemaInvalid(e.to_string()))?;
    if let Some(ver) = value.get("schema_version").and_then(toml::Value::as_str)
        && ver != SCHEMA_VERSION
    {
        return Err(AdapterError::UnsupportedSchemaVersion(ver.to_string()));
    }
    reject_floats(&value)?;
    let descriptor: AdapterDescriptor = value.try_into().map_err(|e: toml::de::Error| AdapterError::SchemaInvalid(e.to_string()))?;
    validate_descriptor(&descriptor)?;
    Ok(descriptor)
}

/// Check a descriptor against `cfa4.adapter/v1`.
pub fn validate_descriptor(d: &AdapterDescriptor) -> Result<(), AdapterError> {
    if d.schema_version != SCHEMA_VERSION {
        return Err(AdapterError::UnsupportedSchemaVersion(d.schema_version.clone()));
    }
    check_id("adapter_id", &d.adapter_id)?;
    check_display_name(&d.display_name)?;
    if !is_semver(&d.version) {
        return Err(AdapterError::InvalidSemVer(d.version.clone()));
    }
    if d.capabilities.is_empty() {
        return Err(AdapterError::EmptyCapabilities(d.adapter_id.clone()));
    }
    if d.capabilities.len() > MAX_CAPABILITIES {
        return Err(AdapterError::SchemaInvalid(format!("{} capabilities; the limit is {MAX_CAPABILITIES}", d.capabilities.len())));
    }
    for cap in &d.capabilities {
        check_id("capability.id", &cap.id)?;
        if cap.version == 0 || cap.version > 65535 {
            return Err(AdapterError::SchemaInvalid(format!("capability {} version {}", cap.id, cap.version)));
        }
        for key in cap.params.keys() {
            check_id("capability.params", key)?;
        }
    }
    if d.license.spdx.is_empty() || d.license.spdx.len() > 256 {
        return Err(AdapterError::SchemaInvalid("license.spdx length".into()));
    }
    if let Some(w) = &d.license.weight_license
        && (w.is_empty() || w.len() > 256)
    {
        return Err(AdapterError::SchemaInvalid("license.weight_license length".into()));
    }
    check_entrypoint(d)?;
    if d.kind.is_worker() {
        match d.worker_protocol.as_deref() {
            Some("3") => {}
            Some(other) => {
                return Err(AdapterError::SchemaInvalid(format!("worker_protocol {other} is not 3")));
            }
            None => return Err(AdapterError::SchemaInvalid("worker_protocol is required for workers".into())),
        }
        if d.sandbox_profile.is_empty() {
            return Err(AdapterError::SchemaInvalid("sandbox_profile is required for workers".into()));
        }
    }
    if d.sandbox_profile.is_empty() || d.sandbox_profile.len() > 64 {
        return Err(AdapterError::SchemaInvalid("sandbox_profile length".into()));
    }
    if !(0..=1000).contains(&d.fallback_priority) {
        return Err(AdapterError::SchemaInvalid(format!("fallback_priority {}", d.fallback_priority)));
    }
    check_resource(&d.resource_profile)?;
    check_provenance(&d.provenance)?;
    if let Some(platform) = &d.platform {
        if let Some(os) = &platform.os
            && os != "ubuntu-26.04"
        {
            return Err(AdapterError::SchemaInvalid(format!("platform.os {os}")));
        }
        if let Some(arch) = &platform.arch
            && arch != "x86_64"
        {
            return Err(AdapterError::SchemaInvalid(format!("platform.arch {arch}")));
        }
    }
    if let Some(network) = &d.network
        && network != "none"
        && network != "approved_capability"
    {
        return Err(AdapterError::SchemaInvalid(format!("network {network}")));
    }
    if let Some(notes) = &d.notes
        && notes.len() > 256
    {
        return Err(AdapterError::SchemaInvalid("notes longer than 256 bytes".into()));
    }
    if let Some(route) = &d.route_backend_id
        && !route.is_empty()
    {
        check_id("route_backend_id", route)?;
    }
    Ok(())
}

fn check_entrypoint(d: &AdapterDescriptor) -> Result<(), AdapterError> {
    let e = &d.entrypoint;
    match d.kind {
        AdapterKind::NativeMedia | AdapterKind::GpuBackend | AdapterKind::AudioTts | AdapterKind::ControlSurface => {
            if e.rust_crate.as_deref().unwrap_or("").is_empty() || e.rust_symbol.as_deref().unwrap_or("").is_empty() {
                return Err(AdapterError::SchemaInvalid("in-process entrypoint needs rust_crate and rust_symbol".into()));
            }
        }
        AdapterKind::FallbackMedia => {
            if e.library.as_deref().unwrap_or("").is_empty() {
                return Err(AdapterError::SchemaInvalid("fallback entrypoint needs library".into()));
            }
        }
        AdapterKind::IsolatedWorker => {
            if e.binary.as_deref().unwrap_or("").is_empty() || e.host_crate.as_deref().unwrap_or("").is_empty() {
                return Err(AdapterError::SchemaInvalid("isolated worker needs binary and host_crate".into()));
            }
        }
        AdapterKind::AiWorker => {
            if e.manifest.as_deref().unwrap_or("").is_empty() {
                return Err(AdapterError::SchemaInvalid("AI worker needs manifest".into()));
            }
        }
    }
    Ok(())
}

fn check_resource(r: &ResourceProfile) -> Result<(), AdapterError> {
    if !(1..=1024).contains(&r.cpu_threads_max) {
        return Err(AdapterError::SchemaInvalid("cpu_threads_max".into()));
    }
    if !(1..=1_048_576).contains(&r.ram_mib_max) {
        return Err(AdapterError::SchemaInvalid("ram_mib_max".into()));
    }
    if r.vram_mib_min > 1_048_576 {
        return Err(AdapterError::SchemaInvalid("vram_mib_min".into()));
    }
    if r.gpu == AccelNeed::None && r.vram_mib_min != 0 {
        return Err(AdapterError::SchemaInvalid("vram_mib_min must be 0 when gpu = none".into()));
    }
    Ok(())
}

fn check_provenance(p: &Provenance) -> Result<(), AdapterError> {
    if p.source.is_empty() || p.source.len() > 256 {
        return Err(AdapterError::SchemaInvalid("provenance.source".into()));
    }
    if p.source_revision.is_empty() || p.source_revision.len() > 128 {
        return Err(AdapterError::SchemaInvalid("provenance.source_revision".into()));
    }
    if p.build.is_empty() || p.build.len() > 64 {
        return Err(AdapterError::SchemaInvalid("provenance.build".into()));
    }
    if !p.sha256.is_empty() && (p.sha256.len() != 64 || !p.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))) {
        return Err(AdapterError::SchemaInvalid("provenance.sha256".into()));
    }
    if p.signature.len() > 256 {
        return Err(AdapterError::SchemaInvalid("provenance.signature".into()));
    }
    Ok(())
}

fn check_display_name(name: &str) -> Result<(), AdapterError> {
    let n = name.chars().count();
    if n == 0 || n > MAX_DISPLAY_NAME_CHARS {
        return Err(AdapterError::SchemaInvalid("display_name length".into()));
    }
    if name.chars().any(|c| c.is_control()) {
        return Err(AdapterError::SchemaInvalid("display_name has a control character".into()));
    }
    Ok(())
}

pub(crate) fn check_id(field: &str, id: &str) -> Result<(), AdapterError> {
    let ok =
        !id.is_empty() && id.len() <= MAX_ID_LEN && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'_' | b'-' | b':'));
    if ok { Ok(()) } else { Err(AdapterError::SchemaInvalid(format!("{field} {id:?}"))) }
}

fn reject_floats(value: &toml::Value) -> Result<(), AdapterError> {
    match value {
        toml::Value::Float(_) => Err(AdapterError::SchemaInvalid("floating-point numbers are forbidden".into())),
        toml::Value::Array(items) => {
            for item in items {
                reject_floats(item)?;
            }
            Ok(())
        }
        toml::Value::Table(map) => {
            for item in map.values() {
                reject_floats(item)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}
