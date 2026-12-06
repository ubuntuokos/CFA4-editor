//! Deterministic cache keys: the same inputs always name the same preview, and any change names a
//! different one, so a stale preview is never served.

use sha2::{Digest, Sha256};

use crate::error::PreviewError;
use crate::quality::Quality;

/// Version of the render contract. Bump it when a change to rendering would alter pixels, so every
/// older preview is treated as stale.
pub const RENDER_CONTRACT: u32 = 1;

/// What a cached preview is a preview *of*.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PreviewKey {
    content_hash: String,
    quality: Quality,
    contract: u32,
}

impl PreviewKey {
    /// `content_hash` is the lowercase hex SHA-256 of what is rendered (for a recipe: the recipe
    /// content hash combined with the applied parameter values and the source media hashes).
    pub fn new(content_hash: &str, quality: Quality) -> Result<Self, PreviewError> {
        Self::with_contract(content_hash, quality, RENDER_CONTRACT)
    }

    pub fn with_contract(content_hash: &str, quality: Quality, contract: u32) -> Result<Self, PreviewError> {
        let ok = content_hash.len() == 64 && content_hash.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
        if !ok {
            return Err(PreviewError::new("PREVIEW_KEY_HASH", "the content hash must be 64 lowercase hex characters"));
        }
        Ok(Self { content_hash: content_hash.to_string(), quality, contract })
    }

    pub fn quality(&self) -> Quality {
        self.quality
    }

    pub fn content_hash(&self) -> &str {
        &self.content_hash
    }

    /// The file-name-safe id: lowercase hex SHA-256 over every field.
    pub fn id(&self) -> String {
        let mut h = Sha256::new();
        h.update(b"cfa4-preview-key\0");
        h.update(self.content_hash.as_bytes());
        h.update([0]);
        h.update(self.quality.name().as_bytes());
        h.update([0]);
        h.update(self.contract.to_be_bytes());
        h.finalize().iter().map(|b| format!("{b:02x}")).collect()
    }

    /// Can a cached preview with this key answer a request for `want`? Same content and render
    /// contract are required. A playback quality serves an equal or lower playback quality (a higher
    /// one can be scaled down; a lower one can never be scaled up); a still serves only a still.
    pub fn serves(&self, want: &PreviewKey) -> bool {
        if self.content_hash != want.content_hash || self.contract != want.contract {
            return false;
        }
        if self.quality.is_still() || want.quality.is_still() {
            return self.quality == want.quality;
        }
        self.quality >= want.quality
    }
}
