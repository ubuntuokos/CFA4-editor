//! Safe unpacking of a content-pack archive (a zip of recipe, style or sound-effect files).
//!
//! The archive is hostile input. [`extract`] never uses the zip library's own `extract()`; it walks
//! the entries itself and refuses, with nothing left behind, anything that could escape the target
//! folder or exhaust the machine:
//!
//! - an absolute path, a `..` part, a backslash, a drive letter, a NUL or an empty part (`PACK_PATH`);
//! - a symbolic link or any other non-regular entry (`PACK_LINK`);
//! - two entries whose names differ only in letter case, or the same name twice (`PACK_DUPLICATE`);
//! - more than [`Limits::max_entries`] entries, a file over [`Limits::max_file`] bytes, or more than
//!   [`Limits::max_total`] bytes in all, counted on the bytes actually written, not on the sizes the
//!   archive claims (`PACK_SIZE`);
//! - an encrypted entry or an unknown compression method (`PACK_FORMAT`).
//!
//! The target must not exist; the files are written into it with the default permissions (never the
//! archive's, so no executable or set-id bit survives). Any error removes the half-written target.
//! The caller then reads the folder with the ordinary loaders, which check the licence and the
//! content hash of every file; this crate checks only the archive (optionally against a SHA-256).

use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Component, Path, PathBuf};

use sha2::{Digest, Sha256};

/// The limits one extraction keeps to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The archive file itself.
    pub max_archive: u64,
    /// Entries (files and folders) in the archive.
    pub max_entries: usize,
    /// One file, uncompressed.
    pub max_file: u64,
    /// All files together, uncompressed.
    pub max_total: u64,
    /// Folder depth below the target.
    pub max_depth: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self { max_archive: 64 << 20, max_entries: 2_000, max_file: 32 << 20, max_total: 256 << 20, max_depth: 8 }
    }
}

/// A refused or failed extraction. `code` is stable (`PACK_*`).
#[derive(Debug, thiserror::Error)]
#[error("{code}: {message}")]
pub struct PackError {
    pub code: &'static str,
    pub message: String,
}

fn err(code: &'static str, message: impl Into<String>) -> PackError {
    PackError { code, message: message.into() }
}

/// What an extraction wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Extracted {
    /// The files written, relative to the target, in archive order.
    pub files: Vec<String>,
    /// Bytes written in all.
    pub bytes: u64,
    /// SHA-256 of the archive (lower-case hex).
    pub sha256: String,
}

/// The lower-case hex SHA-256 of `bytes`.
pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// Checks one entry name and returns it split into its parts. Only plain, relative, `/`-separated
/// names pass.
fn clean_name(name: &str, max_depth: usize) -> Result<Vec<String>, PackError> {
    let bad = || err("PACK_PATH", format!("the entry name `{}` is not a plain relative path", name.escape_debug()));
    if name.is_empty() || name.contains('\0') || name.contains('\\') || name.starts_with('/') {
        return Err(bad());
    }
    let trimmed = name.strip_suffix('/').unwrap_or(name);
    let mut parts = Vec::new();
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.len() > 255 || part.contains(':') || part.chars().any(char::is_control) {
            return Err(bad());
        }
        parts.push(part.to_string());
    }
    if parts.is_empty() || parts.len() > max_depth + 1 {
        return Err(err("PACK_PATH", format!("the entry name `{}` is too deep", name.escape_debug())));
    }
    // belt and braces: the standard library agrees it only walks down
    if !Path::new(trimmed).components().all(|c| matches!(c, Component::Normal(_))) {
        return Err(bad());
    }
    Ok(parts)
}

/// Unpacks `archive` (the bytes of a zip file) into the new folder `target`. With `expect_sha256`
/// the archive's hash must match it. On any error nothing is left at `target`.
pub fn extract(archive: &[u8], target: &Path, expect_sha256: Option<&str>, limits: Limits) -> Result<Extracted, PackError> {
    if archive.len() as u64 > limits.max_archive {
        return Err(err("PACK_SIZE", format!("the archive is {} bytes, the limit is {}", archive.len(), limits.max_archive)));
    }
    let sha256 = sha256_hex(archive);
    if let Some(want) = expect_sha256
        && !want.trim().eq_ignore_ascii_case(&sha256)
    {
        return Err(err("PACK_HASH", format!("the archive's SHA-256 is {sha256}, not {}", want.trim())));
    }
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(archive)).map_err(|e| err("PACK_FORMAT", format!("not a zip archive: {e}")))?;
    if zip.len() > limits.max_entries {
        return Err(err("PACK_SIZE", format!("the archive has {} entries, the limit is {}", zip.len(), limits.max_entries)));
    }
    // Plan every entry before anything is written: names, kinds, duplicates.
    let mut seen = BTreeSet::new();
    let mut plan: Vec<(usize, Vec<String>, bool)> = Vec::new();
    for i in 0..zip.len() {
        let entry = zip.by_index_raw(i).map_err(|e| err("PACK_FORMAT", format!("entry {i}: {e}")))?;
        let name = entry.name().map_err(|e| err("PACK_PATH", format!("entry {i}: {e}")))?.into_owned();
        let parts = clean_name(&name, limits.max_depth)?;
        if entry.encrypted() {
            return Err(err("PACK_FORMAT", format!("`{name}` is encrypted")));
        }
        let mode = entry.unix_mode().unwrap_or(0o100_644);
        let kind = mode & 0o170_000;
        let is_dir = entry.is_dir();
        if !is_dir && kind != 0o100_000 && kind != 0 {
            return Err(err("PACK_LINK", format!("`{name}` is not a plain file (mode {mode:o})")));
        }
        if is_dir && kind != 0o040_000 && kind != 0 {
            return Err(err("PACK_LINK", format!("`{name}` is a folder entry with the mode {mode:o}")));
        }
        if !seen.insert(parts.join("/").to_lowercase()) {
            return Err(err("PACK_DUPLICATE", format!("`{name}` appears twice (names are compared without letter case)")));
        }
        plan.push((i, parts, is_dir));
    }
    // A file may not also be a folder of another entry (`a` and `a/b`).
    for (_, parts, _) in &plan {
        for n in 1..parts.len() {
            if let Some(prefix) = parts.get(..n)
                && plan.iter().any(|(_, p, is_dir)| !is_dir && p.as_slice() == prefix)
            {
                return Err(err("PACK_DUPLICATE", format!("`{}` is a file and also a folder", prefix.join("/"))));
            }
        }
    }
    if target.exists() {
        return Err(err("PACK_TARGET", format!("{} already exists; unpack into a new folder", target.display())));
    }
    let result = write_all(&mut zip, &plan, target, limits);
    match result {
        Ok((files, bytes)) => Ok(Extracted { files, bytes, sha256 }),
        Err(e) => {
            // remove only what this call created: the target did not exist before
            let _ = std::fs::remove_dir_all(target);
            Err(e)
        }
    }
}

fn write_all(
    zip: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>,
    plan: &[(usize, Vec<String>, bool)],
    target: &Path,
    limits: Limits,
) -> Result<(Vec<String>, u64), PackError> {
    let io = |what: &str, e: std::io::Error| err("PACK_IO", format!("{what}: {e}"));
    std::fs::create_dir_all(target).map_err(|e| io(&target.display().to_string(), e))?;
    let mut files = Vec::new();
    let mut total = 0u64;
    for (i, parts, is_dir) in plan {
        let mut dest: PathBuf = target.to_path_buf();
        dest.extend(parts);
        if *is_dir {
            std::fs::create_dir_all(&dest).map_err(|e| io(&dest.display().to_string(), e))?;
            continue;
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io(&parent.display().to_string(), e))?;
        }
        let mut entry = zip.by_index(*i).map_err(|e| err("PACK_FORMAT", format!("entry {i}: {e}")))?;
        // `create_new`: never follows or overwrites anything that already exists
        let mut out = std::fs::OpenOptions::new().write(true).create_new(true).open(&dest).map_err(|e| io(&dest.display().to_string(), e))?;
        let mut written = 0u64;
        let mut buf = [0u8; 16 * 1024];
        loop {
            let n = entry.read(&mut buf).map_err(|e| err("PACK_FORMAT", format!("`{}`: {e}", parts.join("/"))))?;
            if n == 0 {
                break;
            }
            written = written.saturating_add(n as u64);
            total = total.saturating_add(n as u64);
            if written > limits.max_file {
                return Err(err("PACK_SIZE", format!("`{}` is larger than {} bytes", parts.join("/"), limits.max_file)));
            }
            if total > limits.max_total {
                return Err(err("PACK_SIZE", format!("the archive unpacks to more than {} bytes", limits.max_total)));
            }
            out.write_all(buf.get(..n).unwrap_or_default()).map_err(|e| io(&dest.display().to_string(), e))?;
        }
        files.push(parts.join("/"));
    }
    Ok((files, total))
}
