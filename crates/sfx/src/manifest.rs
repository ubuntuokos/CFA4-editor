//! `sfx.json`: the catalogue manifest. Parsing is strict about what makes a sound unsafe to use
//! (path, hash, licence fields) and checks every entry on its own, so one bad entry never takes the
//! catalogue down: it is returned as a [`Rejected`] with the reason.

use serde::Deserialize;

use crate::limits::*;

pub const SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct License {
    /// SPDX identifier; the application checks it against the open list.
    pub spdx: String,
    /// Where the sound came from (a URL or a name): required, so the licence can be re-checked.
    pub source: String,
    /// The credit line the licence asks for, when it asks for one.
    #[serde(default)]
    pub attribution: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Entry {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// Relative path inside the catalogue folder.
    pub file: String,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: String,
    pub license: License,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub schema_version: u32,
    #[serde(default)]
    pub name: String,
    pub entries: Vec<serde_json::Value>,
}

/// An entry that was refused, with its id (or `#index`) and the reason.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rejected {
    pub id: String,
    pub reason: String,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ManifestError {
    #[error("the manifest is not valid JSON: {0}")]
    Json(String),
    #[error("the manifest's schema_version {0} is not supported (this version reads {SCHEMA_VERSION})")]
    Version(u32),
    #[error("the catalogue has more than {MAX_ENTRIES} entries")]
    TooMany,
}

pub fn parse_manifest(text: &str) -> Result<(String, Vec<Entry>, Vec<Rejected>), ManifestError> {
    let m: Manifest = serde_json::from_str(text).map_err(|e| ManifestError::Json(e.to_string()))?;
    if m.schema_version != SCHEMA_VERSION {
        return Err(ManifestError::Version(m.schema_version));
    }
    if m.entries.len() > MAX_ENTRIES {
        return Err(ManifestError::TooMany);
    }
    let mut ok: Vec<Entry> = Vec::new();
    let mut rejected = Vec::new();
    for (i, raw) in m.entries.into_iter().enumerate() {
        let label = raw.get("id").and_then(|v| v.as_str()).map(str::to_string).unwrap_or_else(|| format!("#{i}"));
        match serde_json::from_value::<Entry>(raw).map_err(|e| e.to_string()).and_then(|e| check_entry(e).map_err(str::to_string)) {
            Ok(e) if ok.iter().any(|x| x.id == e.id) => rejected.push(Rejected { id: label, reason: "the id is used twice".into() }),
            Ok(e) => ok.push(e),
            Err(reason) => rejected.push(Rejected { id: label, reason }),
        }
    }
    Ok((m.name.chars().take(MAX_TEXT).collect(), ok, rejected))
}

fn slug(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')
}

/// Whether a relative path stays inside the folder (no `..`, no root, no backslash, no empty part).
pub fn safe_relative(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 200
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains('\0')
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

fn check_entry(e: Entry) -> Result<Entry, &'static str> {
    if !slug(&e.id) {
        return Err("the id must be 1–64 characters of a–z, 0–9, `-` or `_`");
    }
    if e.name.trim().is_empty() || e.name.chars().count() > MAX_TEXT {
        return Err("the name is empty or too long");
    }
    if e.tags.len() > MAX_TAGS || e.tags.iter().any(|t| t.trim().is_empty() || t.chars().count() > MAX_TEXT) {
        return Err("too many tags, or an empty or too long tag");
    }
    if !safe_relative(&e.file) {
        return Err("the file path must be relative and stay inside the catalogue folder");
    }
    let ext = e.file.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    if !AUDIO_EXTENSIONS.contains(&ext.as_str()) {
        return Err("the file is not an audio file type the catalogue accepts");
    }
    if e.sha256.len() != 64 || !e.sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
        return Err("sha256 must be 64 lower-case hex characters");
    }
    if e.license.spdx.trim().is_empty() || e.license.source.trim().is_empty() || e.license.source.chars().count() > MAX_TEXT {
        return Err("the licence needs an `spdx` identifier and a `source`");
    }
    if e.license.attribution.as_deref().is_some_and(|a| a.chars().count() > MAX_TEXT) {
        return Err("the attribution is too long");
    }
    Ok(e)
}
