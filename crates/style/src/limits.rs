//! Hard limits for everything that comes from outside (never-crash rules R2.4, R2.5).

/// Largest single file of a style package, in bytes.
pub const MAX_FILE_BYTES: usize = 256 * 1024;
/// Files in one package and the most bytes they hold together.
pub const MAX_FILES: usize = 64;
pub const MAX_PACKAGE_BYTES: usize = 4 * 1024 * 1024;
/// Folder depth below the package root (`STYLE.md` is depth 0).
pub const MAX_DEPTH: usize = 2;
pub const MAX_ROLES: usize = 32;
pub const MAX_MOTIFS: usize = 32;
pub const MAX_TOKENS: usize = 128;
pub const MAX_DIAGNOSTICS: usize = 64;
pub const MAX_NAME_CHARS: usize = 120;
pub const MAX_ITEM_CHARS: usize = 200;
pub const MAX_SUMMARY_CHARS: usize = 500;
pub const MAX_KEY_CHARS: usize = 160;
pub const MAX_VALUE_CHARS: usize = 400;
/// Styles one library holds.
pub const MAX_STYLES: usize = 2000;
