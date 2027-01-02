//! The export job receipt (`cfa4-export-receipt/1`, CFA4-RENDER-INTEGRATION-PLAN-001 16.5,
//! G-AM-4, AC-28): what was exported, from what, by which encoder, and the SHA-256 of what was
//! written. It sits next to the output as `<output>.cfa4receipt.json`.
//!
//! It is diagnostics: nothing here can fail or change an export. Paths are file names relative to
//! the output's folder, so the receipt carries no home or project directory.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::Format;

/// Schema id of every receipt.
pub const SCHEMA: &str = "cfa4-export-receipt/1";
/// The receipt of `<output>` is `<output>` + this.
pub const SUFFIX: &str = ".cfa4receipt.json";
/// Most output files listed (a long image sequence or a package); the rest are only counted.
pub const MAX_FILES: usize = 100_000;
/// Deepest folder nesting walked in a package output.
const MAX_DEPTH: usize = 8;
/// Largest receipt [`read`] accepts.
const MAX_READ: u64 = 64 << 20;

/// Where the receipt of `output` is kept.
pub fn path_for(output: &str) -> String {
    format!("{}{SUFFIX}", output.trim_end_matches('/'))
}

/// How the export ended.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Outcome {
    #[default]
    Done,
    Failed,
    Cancelled,
}

/// A media item the export read.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Source {
    pub item: u64,
    /// File name only.
    pub name: String,
    /// Size and fast content fingerprint as the project recorded them at import (not a full hash).
    pub size: Option<u64>,
    pub fingerprint: Option<String>,
}

/// One written file.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OutputFile {
    /// Relative to the output's folder.
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Receipt {
    pub schema: String,
    pub app_version: String,
    pub job: u64,
    pub outcome: Outcome,
    pub error: Option<String>,
    /// RFC 3339, UTC.
    pub started: String,
    pub finished: String,
    /// The project's stable id (empty for a project that was never saved).
    pub project: String,
    pub sequence: u64,
    /// Root hash of the render graph; null when `CFA4_RENDER_GRAPH` is off.
    pub render_graph: Option<String>,
    /// Preset name; null for custom settings.
    pub preset: Option<String>,
    /// SHA-256 of the export settings as JSON (without the output path).
    pub settings_sha256: String,
    pub format: String,
    /// The video encoder backend that ran; null when no video encoder was used.
    pub video_encoder: Option<String>,
    /// The published backend chains, with what was passed over and why.
    pub routes: Value,
    /// The devices the routes were chosen on (with drivers), when anything was routed.
    pub devices: Value,
    pub sources: Vec<Source>,
    pub outputs: Vec<OutputFile>,
    /// Output files that are not in `outputs` (past [`MAX_FILES`], or unreadable).
    pub outputs_omitted: u64,
    /// The QC verdict and profile, filled in when a QC run of the output finishes.
    pub qc: Option<Value>,
}

/// The files an export of `format` wrote: `output` itself, every frame of an image sequence, or
/// every file of a package folder, plus `extra`. The second value counts what was left out.
pub fn output_files(format: Format, output: &str, frames: u64, extra: &[String]) -> (Vec<PathBuf>, u64) {
    let mut files = Vec::new();
    let mut omitted = 0u64;
    let path = Path::new(output);
    if path.is_file() {
        files.push(path.to_path_buf());
    } else if path.is_dir() {
        walk(path, 0, &mut files, &mut omitted);
    } else if format.is_image_sequence() {
        let listed = frames.min(MAX_FILES as u64);
        omitted = frames.saturating_sub(listed);
        for i in 0..listed {
            let file = PathBuf::from(crate::pcm::image_sequence_path(output, i, frames));
            if file.is_file() {
                files.push(file);
            } else {
                omitted = omitted.saturating_add(1);
            }
        }
    }
    for e in extra {
        let file = PathBuf::from(e);
        if file.is_file() && !files.contains(&file) {
            files.push(file);
        }
    }
    (files, omitted)
}

/// Regular files below `dir` (symlinks are not followed), in name order.
fn walk(dir: &Path, depth: usize, files: &mut Vec<PathBuf>, omitted: &mut u64) {
    let Ok(entries) = fs::read_dir(dir) else {
        *omitted = omitted.saturating_add(1);
        return;
    };
    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();
    for p in paths {
        let Ok(meta) = fs::symlink_metadata(&p) else { continue };
        if meta.is_dir() && depth < MAX_DEPTH {
            walk(&p, depth + 1, files, omitted);
        } else if meta.is_file() && files.len() < MAX_FILES {
            files.push(p);
        } else if !meta.file_type().is_symlink() {
            *omitted = omitted.saturating_add(1);
        }
    }
}

/// Size and SHA-256 of each of `files`, named relative to `base`. Stops (counting the rest as
/// left out) when `cancel` is set.
pub fn digest(files: &[PathBuf], base: &Path, cancel: &AtomicBool) -> (Vec<OutputFile>, u64) {
    let mut out = Vec::with_capacity(files.len().min(1024));
    let mut omitted = 0u64;
    let mut buf = vec![0u8; 1 << 20];
    for f in files {
        match hash_file(f, &mut buf, cancel) {
            Ok((size, sha256)) => {
                let rel = f.strip_prefix(base).map(Path::to_path_buf).unwrap_or_else(|_| f.file_name().map(PathBuf::from).unwrap_or_default());
                out.push(OutputFile { file: rel.to_string_lossy().into_owned(), size, sha256 });
            }
            Err(_) => omitted = omitted.saturating_add(1),
        }
    }
    (out, omitted)
}

fn hash_file(path: &Path, buf: &mut [u8], cancel: &AtomicBool) -> io::Result<(u64, String)> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut size = 0u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(io::Error::from(io::ErrorKind::Interrupted));
        }
        let n = f.read(buf)?;
        if n == 0 {
            break;
        }
        h.update(buf.get(..n).unwrap_or_default());
        size = size.saturating_add(n as u64);
    }
    Ok((size, hex(&h.finalize())))
}

/// SHA-256 of `bytes`, lower-case hex.
pub fn sha256_hex(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Write `receipt` to `path` atomically (a temporary file next to it, then a rename).
pub fn write(path: &Path, receipt: &Receipt) -> io::Result<()> {
    let dir = path.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let mut tmp = tempfile::Builder::new().prefix(".cfa4receipt-").tempfile_in(dir)?;
    serde_json::to_writer_pretty(&mut tmp, receipt)?;
    tmp.write_all(b"\n")?;
    tmp.persist(path).map_err(|e| e.error)?;
    Ok(())
}

/// Read a receipt; a foreign, oversized or damaged file is an error.
pub fn read(path: &Path) -> io::Result<Receipt> {
    let mut bytes = Vec::new();
    File::open(path)?.take(MAX_READ).read_to_end(&mut bytes)?;
    parse(&bytes)
}

/// [`read`] of the bytes of a receipt.
pub fn parse(bytes: &[u8]) -> io::Result<Receipt> {
    let r: Receipt = serde_json::from_slice(bytes)?;
    if r.schema != SCHEMA {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not an export receipt"));
    }
    Ok(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_receipt_round_trips_and_hostile_files_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("a.mov.cfa4receipt.json");
        let r = Receipt { schema: SCHEMA.into(), job: 7, outcome: Outcome::Failed, ..Receipt::default() };
        write(&p, &r).unwrap();
        assert_eq!(read(&p).unwrap(), r);
        for bad in [&b""[..], b"{", b"[]", b"{\"schema\":\"other\"}", b"\xff\xfe", b"{\"job\":-1}"] {
            fs::write(&p, bad).unwrap();
            assert!(read(&p).is_err(), "{bad:?}");
        }
        let deep = "[".repeat(100_000);
        fs::write(&p, deep).unwrap();
        assert!(read(&p).is_err());
    }

    #[test]
    fn outputs_are_hashed_relative_to_their_folder() {
        let dir = tempfile::tempdir().unwrap();
        let one = dir.path().join("a.mov");
        fs::write(&one, b"abc").unwrap();
        let (files, omitted) = output_files(Format::ProRes, one.to_str().unwrap(), 1, &[]);
        assert_eq!(omitted, 0);
        let (out, _) = digest(&files, dir.path(), &AtomicBool::new(false));
        assert_eq!(out, vec![OutputFile { file: "a.mov".into(), size: 3, sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into() }]);

        let seq = dir.path().join("f.png");
        for i in 0..2 {
            fs::write(crate::pcm::image_sequence_path(seq.to_str().unwrap(), i, 3), b"x").unwrap();
        }
        let (files, omitted) = output_files(Format::PngSequence, seq.to_str().unwrap(), 3, &[]);
        assert_eq!((files.len(), omitted), (2, 1), "the missing frame is counted");

        let package = dir.path().join("pkg");
        fs::create_dir_all(package.join("sub")).unwrap();
        fs::write(package.join("sub/b"), b"b").unwrap();
        let (files, _) = output_files(Format::Dcp, package.to_str().unwrap(), 1, &[]);
        let (out, _) = digest(&files, dir.path(), &AtomicBool::new(false));
        assert_eq!(out.iter().map(|o| o.file.as_str()).collect::<Vec<_>>(), ["pkg/sub/b"]);

        let (out, omitted) = digest(&files, dir.path(), &AtomicBool::new(true));
        assert_eq!((out.len(), omitted), (0, 1), "cancel stops the hashing");
    }

    #[test]
    fn an_unwritable_place_is_an_error_not_a_panic() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a");
        fs::write(&file, b"").unwrap();
        assert!(write(&file.join("x.json"), &Receipt::default()).is_err());
    }
}
