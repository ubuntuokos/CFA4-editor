//! Provisional limits (Q-PR-14: measured in F1, confirmed by the owner). The schema `CHECK`s repeat them.

/// Maximum plan content, in bytes.
pub const MAX_CONTENT_BYTES: usize = 1024 * 1024;
/// Maximum title length, in characters.
pub const MAX_TITLE_CHARS: usize = 300;
/// Maximum length of one structured field, in characters.
pub const MAX_FIELD_CHARS: usize = 20_000;
/// Maximum number of blocks of one plan.
pub const MAX_BLOCKS: usize = 50_000;
