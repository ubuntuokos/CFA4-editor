//! Provisional limits (Q-PR-14: measured in F1, confirmed by the owner). The schema `CHECK`s repeat them.

/// Maximum plan content, in bytes.
pub const MAX_CONTENT_BYTES: usize = 1024 * 1024;
/// Maximum title length, in characters.
pub const MAX_TITLE_CHARS: usize = 300;
/// Maximum length of one structured field, in characters.
pub const MAX_FIELD_CHARS: usize = 20_000;
/// Maximum number of blocks of one plan.
pub const MAX_BLOCKS: usize = 50_000;
/// Anchor context before and after a selection, in Unicode scalar values (PLR-F2, Q-F2-2; provisional).
pub const ANCHOR_CONTEXT_SCALARS: usize = 32;
/// Maximum selection length of an annotation, in Unicode scalar values (PLR-F2, Q-F2-2; provisional).
pub const MAX_ANCHOR_SCALARS: usize = 4_000;
