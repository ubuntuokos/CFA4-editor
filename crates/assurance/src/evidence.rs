//! The evidence store: redacted text files named by their SHA-256.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::redact::redact;
use crate::{AssuranceError, EvidenceLevel, sha256_hex};

/// The largest evidence text that is stored.
pub const MAX_EVIDENCE_BYTES: usize = 16 * 1024 * 1024;

/// The description of one stored piece of evidence.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub sha256: String,
    pub level: EvidenceLevel,
    /// `log`, `report`, `sarif`, `measurement`, …
    pub kind: String,
    /// URL or path the text came from (redacted).
    pub source: String,
    pub bytes: u64,
    /// RFC 3339 UTC.
    pub captured_at: String,
}

/// A directory of evidence files.
#[derive(Debug, Clone)]
pub struct EvidenceStore {
    dir: PathBuf,
}

fn fail(what: &str, e: impl std::fmt::Display) -> AssuranceError {
    AssuranceError::Evidence(format!("{what}: {e}"))
}

impl EvidenceStore {
    pub fn new(dir: impl Into<PathBuf>) -> EvidenceStore {
        EvidenceStore { dir: dir.into() }
    }

    /// `$XDG_DATA_HOME/cfa4/assurance/evidence` (or `~/.local/share/…`).
    pub fn default_dir() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|h| Path::new(&h).join(".local/share")))?;
        Some(base.join("cfa4/assurance/evidence"))
    }

    /// Redact and store `text`; the same content is stored once. `captured_at` is RFC 3339 UTC.
    pub fn put(&self, text: &str, level: EvidenceLevel, kind: &str, source: &str, captured_at: &str) -> Result<Evidence, AssuranceError> {
        if text.len() > MAX_EVIDENCE_BYTES {
            return Err(AssuranceError::Evidence(format!("larger than {MAX_EVIDENCE_BYTES} bytes")));
        }
        let clean = redact(text);
        let sha256 = sha256_hex(clean.as_bytes());
        fs::create_dir_all(&self.dir).map_err(|e| fail("cannot create the evidence directory", e))?;
        let path = self.dir.join(&sha256);
        if !path.exists() {
            let tmp = self.dir.join(format!(".{sha256}.{}", std::process::id()));
            let written = fs::File::create(&tmp).and_then(|mut f| f.write_all(clean.as_bytes()).and_then(|()| f.sync_all()));
            if let Err(e) = written.and_then(|()| fs::rename(&tmp, &path)) {
                let _ = fs::remove_file(&tmp);
                return Err(fail("cannot write evidence", e));
            }
        }
        Ok(Evidence {
            sha256,
            level,
            kind: kind.to_owned(),
            source: redact(source),
            bytes: u64::try_from(clean.len()).unwrap_or(u64::MAX),
            captured_at: captured_at.to_owned(),
        })
    }

    /// Read a stored file and check that it still has the content its name says.
    pub fn read(&self, sha256: &str) -> Result<String, AssuranceError> {
        if sha256.len() != 64 || !sha256.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)) {
            return Err(AssuranceError::Evidence("not a SHA-256".into()));
        }
        let text = fs::read_to_string(self.dir.join(sha256)).map_err(|e| fail("cannot read evidence", e))?;
        if sha256_hex(text.as_bytes()) != sha256 {
            return Err(AssuranceError::Evidence(format!("{sha256} was changed on disk")));
        }
        Ok(text)
    }
}
