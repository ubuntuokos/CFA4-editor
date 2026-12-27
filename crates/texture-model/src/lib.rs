//! Texture Compression Fabric data model (plan CFA4-TECH-INTEL-TSNC-001, phase P2).
//!
//! A [`Manifest`] describes one compressed material set: the source assets (by SHA-256), what each
//! channel means, colour space, alpha and normal-map conventions, which backend produced the payload
//! and with which exact parameters, what the runtime needs to decode it, the mandatory fallback
//! variants, the measured quality and the provenance. The donor payload formats stay native; the
//! manifest only points at them (`textures`: one entry per payload file; `payload_uri` + `payload_hash` mirror the
//! first one).
//!
//! [`Manifest::from_json`] is the only way in from untrusted bytes: it bounds the size, reads the
//! `schema_version`, migrates older versions step by step, parses with unknown fields rejected and
//! validates every rule in [`validate`]. Nothing here panics on hostile input, allocates by an
//! input-derived number or recurses without a bound (never-crash rules, R2.4).
//!
//! Version 1 manifests (one payload for the whole set) are migrated to version 2, version 2 to version 3 (P4-M1: a
//! fallback per source, payload roles; no data changes). The JSON Schema of version 3 is
//! `schema/texture-manifest-3.schema.json` (versions 1 and 2 are kept); the Rust validation is
//! the normative check and `tests/examples/` holds one valid and one invalid sample per rule.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

mod error;
mod migrate;
mod types;
mod validate;

#[cfg(test)]
mod tests;

pub use error::{Error, Violation, ViolationCode};
pub use migrate::migrate_to_current;
pub use types::{
    AlphaMode, BackendKind, ChannelBinding, ChannelMetrics, ChannelSemantic, ColorSpace, DecodeMode, Dimensions, FallbackFormat, FallbackVariant, Manifest,
    MipMode, MipPolicy, NormalConvention, ParamValue, PayloadRole, Provenance, QualityMetrics, RuntimeRequirements, SourceAsset, TexturePayload,
};
pub use validate::{is_safe_relative_uri, is_sha256_hex, validate};

/// Schema version this crate writes and fully understands.
pub const SCHEMA_VERSION: u32 = 3;
/// Largest manifest accepted from the outside, in bytes.
pub const MAX_MANIFEST_BYTES: usize = 1024 * 1024;
/// Largest width or height of a material set.
pub const MAX_DIMENSION: u32 = 65_536;
/// Most entries in any list of a manifest (sources, channels, fallbacks, features, parameters).
pub const MAX_ITEMS: usize = 64;
/// Longest `payload_uri`, in bytes.
pub const MAX_URI_BYTES: usize = 1024;

impl Manifest {
    /// Parses, migrates and validates a manifest from untrusted bytes.
    pub fn from_json(bytes: &[u8]) -> Result<Manifest, Error> {
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(Error::TooLarge { len: bytes.len(), max: MAX_MANIFEST_BYTES });
        }
        let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|e| Error::Json(e.to_string()))?;
        let value = migrate_to_current(value)?;
        let manifest: Manifest = serde_json::from_value(value).map_err(|e| Error::Json(e.to_string()))?;
        validate(&manifest)?;
        Ok(manifest)
    }

    /// Validates the manifest (every rule, all violations reported).
    pub fn validate(&self) -> Result<(), Error> {
        validate(self)
    }

    /// Deterministic JSON: struct fields in declaration order, maps sorted. Validates first, so an
    /// invalid manifest is never written.
    pub fn to_json(&self) -> Result<String, Error> {
        validate(self)?;
        serde_json::to_string_pretty(self).map_err(|e| Error::Json(e.to_string()))
    }
}
