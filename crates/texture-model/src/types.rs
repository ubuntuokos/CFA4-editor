use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What a channel of the material set means.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelSemantic {
    BaseColor,
    Normal,
    Roughness,
    Metalness,
    AmbientOcclusion,
    Emissive,
    Opacity,
    Height,
}

impl ChannelSemantic {
    /// Colour channels carry display colour (sRGB); the rest is data and must be linear.
    pub fn is_colour(self) -> bool {
        matches!(self, Self::BaseColor | Self::Emissive)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ColorSpace {
    Srgb,
    Linear,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AlphaMode {
    None,
    Straight,
    Premultiplied,
}

/// Normal-map handedness; `not_applicable` exactly when the set has no normal channel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NormalConvention {
    OpenGl,
    DirectX,
    NotApplicable,
}

/// Conventional codecs need no neural runtime; a neural manifest must carry a fallback.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackendKind {
    Conventional,
    Neural,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DecodeMode {
    LoadTime,
    StreamTime,
    SampleTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MipMode {
    None,
    Full,
    Count,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MipPolicy {
    pub mode: MipMode,
    /// Only with `mode = count`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dimensions {
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceAsset {
    pub asset_id: String,
    pub sha256: String,
    pub width: u32,
    pub height: u32,
}

/// Which source channel feeds which semantic, and how it is encoded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelBinding {
    pub semantic: ChannelSemantic,
    /// Index into `source_assets`.
    pub source_index: u32,
    /// 0..=3 (R, G, B, A) of that source.
    pub source_channel: u32,
    pub color_space: ColorSpace,
}

/// One exact encoder parameter. Floats must be finite.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ParamValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RuntimeRequirements {
    pub decode_mode: DecodeMode,
    /// wgpu / Vulkan feature names the decoder needs (checked against the device at run time).
    #[serde(default)]
    pub gpu_features: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_vram_bytes: Option<u64>,
}

/// GPU-native or container formats a fallback can use.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FallbackFormat {
    Ktx2Uastc,
    Ktx2Etc1s,
    Bc1,
    Bc3,
    Bc4,
    Bc5,
    Bc7,
    Astc4x4,
    Astc6x6,
    Uncompressed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FallbackVariant {
    pub format: FallbackFormat,
    /// The source asset this variant encodes (schema version 3); absent: the variant covers the whole
    /// set. A neural payload covers the whole set, a conventional fallback is one file per source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_index: Option<u32>,
    pub payload_uri: String,
    pub payload_hash: String,
}

/// What a payload file of a set-wide backend holds (schema version 3). A closed list: a new role is a new
/// schema version, not free text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PayloadRole {
    /// First latent texture (NNTC `lat0`).
    Latent0,
    /// Second latent texture (NNTC `lat1`).
    Latent1,
    /// Decoder parameters (NNTC `_nntc.json`).
    Params,
}

/// One payload file of a manifest (schema version 2): either one conventional texture of the set (a
/// KTX2 per source asset) or the single native payload of a set-wide backend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TexturePayload {
    /// The source asset this payload encodes; absent exactly when `covers_all_sources` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_index: Option<u32>,
    /// The payload encodes the whole material set (neural backends; a migrated version-1 manifest).
    #[serde(default, skip_serializing_if = "is_false")]
    pub covers_all_sources: bool,
    /// What the file holds (schema version 3); required when a whole-set backend writes more than one file,
    /// and only allowed on whole-set payloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<PayloadRole>,
    /// Short format name chosen by the backend (for example `ktx2-uastc`, `tsnc`).
    pub format: String,
    /// Managed relative path of the payload.
    pub payload_uri: String,
    /// SHA-256 of the payload, 64 lowercase hex digits.
    pub payload_hash: String,
}

fn is_false(v: &bool) -> bool {
    !*v
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChannelMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub psnr_db: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssim: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delta_e: Option<f64>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QualityMetrics {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub payload_bytes: Option<u64>,
    /// Payload plus every fallback variant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub package_bytes: Option<u64>,
    #[serde(default)]
    pub channels: BTreeMap<ChannelSemantic, ChannelMetrics>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Provenance {
    pub tool: String,
    /// Seconds since the Unix epoch; calendar conversion is left to `chrono` in the caller.
    pub created_unix_s: u64,
    /// Pinned donor commit (40 hex), when a donor tool produced the payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub donor_commit: Option<String>,
}

/// The versioned asset manifest of one compressed material set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    pub schema_version: u32,
    pub material_id: String,
    pub texture_set_id: String,
    pub source_assets: Vec<SourceAsset>,
    pub channel_semantics: Vec<ChannelBinding>,
    pub dimensions: Dimensions,
    pub mip_policy: MipPolicy,
    pub alpha_mode: AlphaMode,
    pub normal_map_convention: NormalConvention,
    pub backend_id: String,
    pub backend_kind: BackendKind,
    pub backend_version: String,
    #[serde(default)]
    pub encoder_parameters: BTreeMap<String, ParamValue>,
    pub payload_uri: String,
    pub payload_hash: String,
    /// Every payload file (schema version 2); `payload_uri`/`payload_hash` above mirror the first one.
    pub textures: Vec<TexturePayload>,
    pub runtime_requirements: RuntimeRequirements,
    #[serde(default)]
    pub fallback_variants: Vec<FallbackVariant>,
    #[serde(default)]
    pub quality_metrics: QualityMetrics,
    pub provenance: Provenance,
}
