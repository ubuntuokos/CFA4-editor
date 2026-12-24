//! Package profiles: a versioned rule list plus the package layout the structure, name and
//! integrity rules check. Built-in profiles and the `cfa4-pkg-profile/1` file format.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::rules::*;

pub const FORMAT: &str = "cfa4-pkg-profile/1";
const MAX_PROFILE_BYTES: u64 = 1 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Algorithm {
    Blake3,
    Sha256,
}

impl Algorithm {
    pub fn hex_len(self) -> usize {
        64
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestSpec {
    /// Manifest file name, relative to the package root.
    pub file: String,
    pub algorithm: Algorithm,
}

/// What the package must carry as QC evidence (PV-2).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QcSpec {
    /// Pattern of the QC report file (`*.cfa4qc.json`); exactly one file must match.
    pub report: String,
    /// Patterns of the master file(s) the report must cover. Every matching file must be the one
    /// the report was made for, so a package has one master per report.
    pub media: Vec<String>,
    /// The QC profile the report must have been made with. `None`: any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The lowest QC profile version accepted. `None`: any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_profile_version: Option<u32>,
}

/// What the package must declare about its master and subtitles (PV-3).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MetaSpec {
    /// Pattern of the metadata file (`*.cfa4meta.json`); exactly one file must match.
    pub file: String,
    /// How far the declared duration, and the end of a subtitle, may differ from the measured
    /// master, in frames.
    #[serde(default = "default_tolerance_frames")]
    pub tolerance_frames: u32,
}

fn default_tolerance_frames() -> u32 {
    1
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRule {
    pub rule: String,
    /// A required rule that is not `Pass` / `NotApplicable` keeps the verdict from `PASS`.
    pub required: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackageProfile {
    pub id: String,
    pub version: u32,
    pub title: String,
    /// Each entry lists alternatives (glob patterns); at least one file must match one of them.
    #[serde(default)]
    pub required_files: Vec<Vec<String>>,
    /// Patterns every file must match (the manifest and the required files are always allowed).
    /// Empty: any file is allowed.
    #[serde(default)]
    pub allowed_files: Vec<String>,
    /// Every file name must match this pattern. `None`: no naming convention.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name_pattern: Option<String>,
    /// Characters allowed in a file name besides ASCII letters and digits.
    #[serde(default = "default_extra_chars")]
    pub name_extra_chars: String,
    #[serde(default = "default_max_name_len")]
    pub max_name_len: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manifest: Option<ManifestSpec>,
    /// The QC evidence the package must carry. `None`: the `PKG.QC` and `PKG.VER` rules are
    /// not applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qc: Option<QcSpec>,
    /// The metadata and subtitles the package must declare. `None`: the `PKG.META` and `PKG.SUB`
    /// rules are not applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub meta: Option<MetaSpec>,
    pub rules: Vec<ProfileRule>,
}

fn default_extra_chars() -> String {
    "._-".into()
}
fn default_max_name_len() -> usize {
    120
}

#[derive(Debug, thiserror::Error)]
pub enum ProfileError {
    #[error("i/o error: {0}")]
    Io(#[from] std::io::Error),
    #[error("profile file is {0} bytes, more than the limit")]
    TooLarge(u64),
    #[error("invalid profile: {0}")]
    Invalid(String),
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProfileFile {
    format: String,
    #[serde(flatten)]
    profile: PackageProfile,
}

pub const BUILTIN: &[&str] = &["broadcast-delivery-basic", "broadcast-master-archive"];

fn rules(required: &[&str], optional: &[&str]) -> Vec<ProfileRule> {
    required
        .iter()
        .map(|r| ProfileRule { rule: (*r).into(), required: true })
        .chain(optional.iter().map(|r| ProfileRule { rule: (*r).into(), required: false }))
        .collect()
}

impl PackageProfile {
    pub fn builtin(id: &str) -> Option<PackageProfile> {
        let base = |id: &str, title: &str, manifest: ManifestSpec, required_files: Vec<Vec<String>>| PackageProfile {
            id: id.into(),
            version: 1,
            title: title.into(),
            required_files,
            allowed_files: Vec::new(),
            name_pattern: None,
            name_extra_chars: default_extra_chars(),
            max_name_len: default_max_name_len(),
            manifest: Some(manifest),
            qc: None,
            meta: None,
            rules: rules(
                &[
                    STRUCT_REQUIRED,
                    STRUCT_UNEXPECTED,
                    STRUCT_EMPTY,
                    STRUCT_NOT_REGULAR,
                    STRUCT_LIMITS,
                    NAME_CHARS,
                    NAME_COLLISION,
                    INTEG_MANIFEST,
                    INTEG_LISTED,
                    INTEG_HASH,
                    INTEG_STALE,
                    INTEG_INCOMPLETE,
                ],
                &[NAME_PATTERN, NAME_LENGTH],
            ),
        };
        match id {
            "broadcast-delivery-basic" => Some(base(
                "broadcast-delivery-basic",
                "Broadcast delivery (basic)",
                ManifestSpec { file: "MANIFEST.blake3".into(), algorithm: Algorithm::Blake3 },
                vec![vec!["MANIFEST.blake3".into()]],
            )),
            "broadcast-master-archive" => {
                let mut p = base(
                    "broadcast-master-archive",
                    "Broadcast master archive",
                    ManifestSpec { file: "MANIFEST.sha256".into(), algorithm: Algorithm::Sha256 },
                    vec![vec!["*.mxf".into(), "*.mov".into(), "*.mkv".into()], vec!["MANIFEST.sha256".into()], vec!["*.cfa4qc.json".into()]],
                );
                // version 3 (PV-3): the package also declares the master's metadata and subtitles
                // version 2 (PV-2): the master must come with a QC report that vouches for it
                p.version = 3;
                p.meta = Some(MetaSpec { file: "*.cfa4meta.json".into(), tolerance_frames: 1 });
                p.qc = Some(QcSpec {
                    report: "*.cfa4qc.json".into(),
                    media: vec!["*.mxf".into(), "*.mov".into(), "*.mkv".into()],
                    profile: Some("broadcast-ebu-r128".into()),
                    min_profile_version: Some(1),
                });
                p.rules.extend(rules(
                    &[
                        QC_PRESENT,
                        QC_VALID,
                        QC_BOUND,
                        QC_VERDICT,
                        VER_SCHEMA,
                        VER_PROFILE,
                        META_PRESENT,
                        META_MASTER,
                        META_DURATION,
                        META_RESOLUTION,
                        META_FRAME_RATE,
                        META_AUDIO,
                        SUB_PRESENT,
                        SUB_FORMAT,
                        SUB_DURATION,
                        SUB_LANGUAGE,
                    ],
                    &[],
                ));
                Some(p)
            }
            _ => None,
        }
    }

    /// A built-in profile id, or the path of a `cfa4-pkg-profile/1` file (`.json`).
    pub fn resolve(arg: &str) -> Result<PackageProfile, ProfileError> {
        if arg.to_ascii_lowercase().ends_with(".json") {
            return PackageProfile::load(Path::new(arg));
        }
        PackageProfile::builtin(arg)
            .ok_or_else(|| ProfileError::Invalid(format!("unknown profile {arg:?} (built-in: {}; or a .json profile file)", BUILTIN.join(", "))))
    }

    /// Reads a `cfa4-pkg-profile/1` file.
    pub fn load(path: &Path) -> Result<PackageProfile, ProfileError> {
        let len = std::fs::metadata(path)?.len();
        if len > MAX_PROFILE_BYTES {
            return Err(ProfileError::TooLarge(len));
        }
        PackageProfile::from_json(&std::fs::read_to_string(path)?)
    }

    pub fn from_json(text: &str) -> Result<PackageProfile, ProfileError> {
        let f: ProfileFile = serde_json::from_str(text).map_err(|e| ProfileError::Invalid(e.to_string()))?;
        if f.format != FORMAT {
            return Err(ProfileError::Invalid(format!("format {:?}, expected {FORMAT}", f.format)));
        }
        let p = f.profile;
        for r in &p.rules {
            if !RULES.iter().any(|(id, _)| *id == r.rule) {
                return Err(ProfileError::Invalid(format!("unknown rule {}", r.rule)));
            }
        }
        if p.id.is_empty() || p.version == 0 {
            return Err(ProfileError::Invalid("id and version are required".into()));
        }
        Ok(p)
    }

    pub fn to_json(&self) -> String {
        let f = ProfileFile { format: FORMAT.into(), profile: self.clone() };
        serde_json::to_string_pretty(&f).unwrap_or_default()
    }
}
