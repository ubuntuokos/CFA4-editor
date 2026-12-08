//! Provisional limits (Q-PR-14: measured in F1, confirmed by the owner). The schema `CHECK`s repeat them.

/// Maximum plan content, in bytes.
pub const MAX_CONTENT_BYTES: usize = 1024 * 1024;
/// Maximum title length, in characters.
pub const MAX_TITLE_CHARS: usize = 300;
/// Maximum length of one structured field, in characters.
pub const MAX_FIELD_CHARS: usize = 20_000;
/// Maximum number of blocks of one plan.
pub const MAX_BLOCKS: usize = 50_000;
/// Context kept before and after an anchor, in Unicode scalar values (F2 plan Q-F2-2).
pub const ANCHOR_CONTEXT_SCALARS: usize = 32;
/// Maximum selection length of an anchor, in Unicode scalar values (F2 plan Q-F2-2).
pub const MAX_ANCHOR_SELECTION_SCALARS: usize = 4_000;
/// Above this many blocks in one section (either side) the diff drops word level and pairs the
/// differing middle part by position (F2 plan Q-F2-4). A count limit, not a time limit.
pub const MAX_DIFF_BLOCKS: usize = 2_000;
/// Largest `old tokens x new tokens` product for a word diff of one block pair.
pub const MAX_WORD_DIFF_CELLS: usize = 4_000_000;
