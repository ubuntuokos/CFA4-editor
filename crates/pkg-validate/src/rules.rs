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
pub const QC_PRESENT: &str = "PKG.QC.001";
pub const QC_VALID: &str = "PKG.QC.002";
pub const QC_BOUND: &str = "PKG.QC.003";
pub const QC_VERDICT: &str = "PKG.QC.004";
pub const META_PRESENT: &str = "PKG.META.001";
pub const META_MASTER: &str = "PKG.META.002";
pub const META_DURATION: &str = "PKG.META.003";
pub const META_RESOLUTION: &str = "PKG.META.004";
pub const META_FRAME_RATE: &str = "PKG.META.005";
pub const META_AUDIO: &str = "PKG.META.006";
pub const SUB_PRESENT: &str = "PKG.SUB.001";
pub const SUB_FORMAT: &str = "PKG.SUB.002";
pub const SUB_DURATION: &str = "PKG.SUB.003";
pub const SUB_LANGUAGE: &str = "PKG.SUB.004";
pub const VER_SCHEMA: &str = "PKG.VER.001";
pub const VER_PROFILE: &str = "PKG.VER.002";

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
    (QC_PRESENT, "Exactly one QC report is in the package"),
    (QC_VALID, "The QC report is well formed and consistent (verdict matches its results)"),
    (QC_BOUND, "The QC report covers the master file (hash and size match)"),
    (QC_VERDICT, "The QC verdict allows delivery (no FAIL, no INCOMPLETE)"),
    (META_PRESENT, "Exactly one package metadata file, well formed"),
    (META_MASTER, "The declared master file is in the package"),
    (META_DURATION, "Declared duration matches the measured master"),
    (META_RESOLUTION, "Declared resolution matches the measured master"),
    (META_FRAME_RATE, "Declared frame rate matches the measured master"),
    (META_AUDIO, "Declared audio streams and channels match the measured master"),
    (SUB_PRESENT, "Every declared subtitle file is in the package and not empty"),
    (SUB_FORMAT, "Every subtitle file is a readable subtitle format"),
    (SUB_DURATION, "No subtitle runs past the end of the master"),
    (SUB_LANGUAGE, "Subtitle language codes are valid and not duplicated"),
    (VER_SCHEMA, "The QC report schema version is supported"),
    (VER_PROFILE, "The QC report was made with the required QC profile and version"),
];

pub fn title(id: &str) -> Option<&'static str> {
    RULES.iter().find(|(r, _)| *r == id).map(|(_, t)| *t)
}
