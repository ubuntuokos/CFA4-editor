//! The rule catalogue: stable ids and titles. An id is never reused for another meaning.

pub const STRUCT_REQUIRED: &str = "PKG.STRUCT.001";
pub const STRUCT_UNEXPECTED: &str = "PKG.STRUCT.002";
pub const STRUCT_EMPTY: &str = "PKG.STRUCT.003";
pub const STRUCT_NOT_REGULAR: &str = "PKG.STRUCT.004";
pub const STRUCT_LIMITS: &str = "PKG.STRUCT.005";
pub const NAME_PATTERN: &str = "PKG.NAME.001";
pub const NAME_CHARS: &str = "PKG.NAME.002";
pub const NAME_LENGTH: &str = "PKG.NAME.003";
pub const NAME_COLLISION: &str = "PKG.NAME.004";
pub const INTEG_MANIFEST: &str = "PKG.INTEG.001";
pub const INTEG_LISTED: &str = "PKG.INTEG.002";
pub const INTEG_HASH: &str = "PKG.INTEG.003";
pub const INTEG_STALE: &str = "PKG.INTEG.004";
pub const INTEG_INCOMPLETE: &str = "PKG.INTEG.005";

pub const RULES: &[(&str, &str)] = &[
    (STRUCT_REQUIRED, "Required file present"),
    (STRUCT_UNEXPECTED, "No file outside the profile"),
    (STRUCT_EMPTY, "No empty file"),
    (STRUCT_NOT_REGULAR, "Only regular files and directories (no symbolic link)"),
    (STRUCT_LIMITS, "Package within the resource limits"),
    (NAME_PATTERN, "File name matches the profile pattern"),
    (NAME_CHARS, "File name uses allowed characters only"),
    (NAME_LENGTH, "File name not too long"),
    (NAME_COLLISION, "No names differing only in case"),
    (INTEG_MANIFEST, "Manifest present and well formed"),
    (INTEG_LISTED, "Every file is listed in the manifest"),
    (INTEG_HASH, "File hash matches the manifest"),
    (INTEG_STALE, "Every manifest entry has a file"),
    (INTEG_INCOMPLETE, "No unfinished (.INCOMPLETE) delivery left behind"),
];

pub fn title(id: &str) -> Option<&'static str> {
    RULES.iter().find(|(r, _)| *r == id).map(|(_, t)| *t)
}
