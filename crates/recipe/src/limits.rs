//! Hard limits for everything that comes from outside (never-crash rules R2.4, R2.5).

use cfa4_time::{TICKS_PER_SECOND, Tick};

/// Largest recipe file in bytes.
pub const MAX_RECIPE_BYTES: usize = 256 * 1024;
/// Deepest nesting of JSON arrays and objects.
pub const MAX_DEPTH: usize = 24;
/// Longest recipe: ten minutes.
pub const MAX_DURATION: Tick = Tick(600 * TICKS_PER_SECOND);
pub const MAX_STEPS: usize = 256;
pub const MAX_KEYS_PER_STEP: usize = 64;
pub const MAX_PARAMETERS: usize = 64;
pub const MAX_TARGETS: usize = 32;
pub const MAX_TAGS: usize = 16;
pub const MAX_CHOICES: usize = 32;
pub const MAX_NAME_CHARS: usize = 120;
pub const MAX_SUMMARY_CHARS: usize = 500;
pub const MAX_SLUG_CHARS: usize = 64;
/// Registry capacity: recipes and versions per recipe.
pub const MAX_RECIPES: usize = 10_000;
pub const MAX_VERSIONS: usize = 64;
/// Folder loading: files per load and directory depth below the root.
pub const MAX_FILES: usize = 4096;
pub const MAX_DIR_DEPTH: usize = 4;
/// Search: query characters, tokens and hits.
pub const MAX_QUERY_CHARS: usize = 256;
pub const MAX_QUERY_TOKENS: usize = 16;
pub const MAX_HITS: usize = 200;
/// Waypoints of one motion path and entries of `compat.requires`.
pub const MAX_PATH_POINTS: usize = 64;
pub const MAX_REQUIRES: usize = 16;
