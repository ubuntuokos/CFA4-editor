//! Identifier and bound checks. Every input-derived length is hostile (R2.4).

use crate::error::{CreativeError, Result};

/// Longest accepted identifier, label or note.
pub const MAX_TEXT: usize = 256;
/// Most steps in one workflow.
pub const MAX_STEPS: usize = 10_000;
/// Most canvas objects in one project.
pub const MAX_OBJECTS: usize = 50_000;
/// Most graph edges.
pub const MAX_EDGES: usize = 200_000;
/// Most versions kept per canvas object.
pub const MAX_VERSIONS: usize = 10_000;
/// Most audit events held in the in-memory chain (the durable chain lives in `cfa4_audit`).
pub const MAX_AUDIT: usize = 100_000;
/// Most log lines per execution.
pub const MAX_LOG: usize = 20_000;

/// Accepts a non-empty identifier of 1..=128 ASCII letters, digits, `.`, `_` or `-`.
pub fn check_id(id: &str) -> Result<()> {
    if id.is_empty() || id.len() > 128 {
        return Err(CreativeError::new("CREATIVE_ID", "the id must be 1..=128 characters"));
    }
    if !id.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-')) {
        return Err(CreativeError::new("CREATIVE_ID", "the id may contain only ASCII letters, digits, '.', '_' or '-'"));
    }
    Ok(())
}

/// Accepts a bounded text field.
pub fn check_text(field: &str, value: &str) -> Result<()> {
    if value.chars().count() > MAX_TEXT {
        return Err(CreativeError::new("CREATIVE_TEXT", format!("{field} is longer than {MAX_TEXT} characters")));
    }
    Ok(())
}

/// A 64-character lowercase hex SHA-256 digest.
pub fn is_hash(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub fn check_hash(s: &str) -> Result<()> {
    if is_hash(s) { Ok(()) } else { Err(CreativeError::new("CREATIVE_HASH", "the hash must be 64 lowercase hex characters")) }
}
