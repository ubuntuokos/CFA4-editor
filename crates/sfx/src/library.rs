//! Reading a catalogue folder and searching it. Nothing here writes a file.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use crate::limits::*;
use crate::manifest::{Entry, ManifestError, Rejected, parse_manifest};

pub const MANIFEST_FILE: &str = "sfx.json";

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SfxError {
    #[error("{0}")]
    Unreadable(String),
    #[error("the folder or the manifest is a symbolic link")]
    Symlink,
    #[error("the manifest is larger than {MAX_MANIFEST_BYTES} bytes")]
    ManifestTooLarge,
    #[error(transparent)]
    Manifest(#[from] ManifestError),
}

#[derive(Debug, Clone)]
pub struct Library {
    pub name: String,
    pub root: PathBuf,
    pub entries: Vec<Entry>,
    /// Acoustic profiles by id, filled by the engine as they are asked for (`None`: the sound
    /// could not be analysed). A new read starts empty, so a profile never outlives its catalogue.
    pub profiles: std::collections::BTreeMap<String, Option<crate::catalog::SoundProfile>>,
}

fn lower_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// SHA-256 of a regular, non-symlink file no larger than [`MAX_FILE_BYTES`].
pub fn hash_file(path: &Path) -> Result<String, String> {
    let meta = fs::symlink_metadata(path).map_err(|e| format!("the file cannot be read: {e}"))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("the file is not a regular file".into());
    }
    if meta.len() > MAX_FILE_BYTES {
        return Err(format!("the file is larger than {MAX_FILE_BYTES} bytes"));
    }
    let mut f = fs::File::open(path).map_err(|e| format!("the file cannot be read: {e}"))?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;
    loop {
        let n = f.read(&mut buf).map_err(|e| format!("the file cannot be read: {e}"))?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > MAX_FILE_BYTES {
            return Err(format!("the file is larger than {MAX_FILE_BYTES} bytes"));
        }
        h.update(buf.get(..n).unwrap_or(&[]));
    }
    Ok(lower_hex(&h.finalize()))
}

impl Library {
    /// Reads `<dir>/sfx.json`. Every entry's file must exist inside the folder and match its hash;
    /// an entry that fails is returned with the reason and left out.
    pub fn read(dir: &Path) -> Result<(Library, Vec<Rejected>), SfxError> {
        let meta = fs::symlink_metadata(dir).map_err(|e| SfxError::Unreadable(e.to_string()))?;
        if meta.file_type().is_symlink() {
            return Err(SfxError::Symlink);
        }
        let mpath = dir.join(MANIFEST_FILE);
        let mmeta = fs::symlink_metadata(&mpath).map_err(|e| SfxError::Unreadable(format!("{MANIFEST_FILE}: {e}")))?;
        if mmeta.file_type().is_symlink() {
            return Err(SfxError::Symlink);
        }
        if mmeta.len() > MAX_MANIFEST_BYTES {
            return Err(SfxError::ManifestTooLarge);
        }
        let text = fs::read_to_string(&mpath).map_err(|e| SfxError::Unreadable(format!("{MANIFEST_FILE}: {e}")))?;
        let (name, entries, mut rejected) = parse_manifest(&text)?;
        let root = dir.to_path_buf();
        let mut keep = Vec::new();
        for e in entries {
            match verify(&root, &e) {
                Ok(()) => keep.push(e),
                Err(reason) => rejected.push(Rejected { id: e.id, reason }),
            }
        }
        Ok((Library { name, root, entries: keep, profiles: Default::default() }, rejected))
    }

    pub fn get(&self, id: &str) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    /// The full path of an entry's file (the entry's path was checked on reading).
    pub fn path_of(&self, e: &Entry) -> PathBuf {
        self.root.join(&e.file)
    }

    /// Entries whose id, name or a tag contains every word of `query` (case-insensitive), narrowed
    /// to those that carry `tag` when given; at most `limit` (and [`MAX_RESULTS`]), in id order.
    pub fn search(&self, query: &str, tag: Option<&str>, limit: usize) -> (Vec<&Entry>, usize) {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let tag = tag.map(str::to_lowercase);
        let mut hits: Vec<&Entry> = self
            .entries
            .iter()
            .filter(|e| {
                let hay = format!("{} {} {}", e.id, e.name, e.tags.join(" ")).to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str())) && tag.as_ref().is_none_or(|t| e.tags.iter().any(|x| x.to_lowercase() == *t))
            })
            .collect();
        hits.sort_by(|a, b| a.id.cmp(&b.id));
        let total = hits.len();
        hits.truncate(limit.min(MAX_RESULTS));
        (hits, total)
    }
}

/// The entry's file lies inside `root` (no symlink on the way) and matches its recorded hash.
pub fn verify(root: &Path, e: &Entry) -> Result<(), String> {
    let mut cur = root.to_path_buf();
    for part in e.file.split('/') {
        cur.push(part);
        let m = fs::symlink_metadata(&cur).map_err(|_| "the file is missing".to_string())?;
        if m.file_type().is_symlink() {
            return Err("the file path goes through a symbolic link".into());
        }
    }
    let got = hash_file(&cur)?;
    if got != e.sha256 {
        return Err("the file does not match its sha256 (it changed, or the manifest is wrong)".into());
    }
    Ok(())
}
