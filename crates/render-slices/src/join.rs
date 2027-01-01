// SPDX-License-Identifier: GPL-3.0-or-later
//! Joining the slice files of a sliced render into the finished file (KDN-14, slice S3 of
//! `CFA4-KDENLIVE-EXECUTION-PLAN-001` chapter 8C).
//!
//! The slices (MP4 or MOV files, in slice order) are put end to end without touching a payload byte
//! (`cfa4_isobmff::concat`), written under a temporary name next to the destination, read back,
//! and only then renamed into place, so a broken or half-written file never has the final name.
//!
//! **Read-back check ([`verify`])**: the joined file has the same tracks as the first slice, and for
//! each track the same samples as the slices in order: every sample's size, duration, composition
//! offset and sync flag equal the slice's, every payload is byte for byte the slice's payload.
//! Anything else is [`JoinError::Verify`] with the first difference named.
//!
//! **Limit:** the join works in memory, so the slices together may be at most [`MAX_TOTAL_BYTES`];
//! a larger render is refused (named), not truncated. A streaming join is a later step.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};

use cfa4_isobmff::{Brand, Mp4File};

/// The slices of one join, at most (the same limit as `cfa4_isobmff::concat`).
pub const MAX_SLICES: usize = cfa4_isobmff::MAX_PARTS;
/// The slices of one join, together, at most.
pub const MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;

/// Why a join did not produce a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JoinError {
    /// No slice files, or more than [`MAX_SLICES`].
    SliceCount(usize),
    /// The slices together exceed [`MAX_TOTAL_BYTES`].
    TooLarge { bytes: u64 },
    /// A slice file could not be read.
    Read { path: PathBuf, message: String },
    /// The slices cannot be joined (different streams, fragmented, not MP4/MOV).
    Join(String),
    /// The joined file does not match the slices; the first difference.
    Verify(String),
    /// The destination could not be written.
    Write(String),
}

impl fmt::Display for JoinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::SliceCount(n) => write!(f, "a join needs 1 to {MAX_SLICES} slice files, got {n}"),
            Self::TooLarge { bytes } => write!(f, "the slices are {bytes} bytes together, the join limit is {MAX_TOTAL_BYTES}"),
            Self::Read { path, message } => write!(f, "cannot read the slice {}: {message}", path.display()),
            Self::Join(m) => write!(f, "the slices cannot be joined: {m}"),
            Self::Verify(m) => write!(f, "the joined file does not match its slices: {m}"),
            Self::Write(m) => write!(f, "cannot write the joined file: {m}"),
        }
    }
}

impl std::error::Error for JoinError {}

/// What a successful join made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinReport {
    pub path: PathBuf,
    pub bytes: u64,
    pub slices: usize,
    /// Samples of all tracks in the joined file.
    pub samples: u64,
}

/// The track samples and their bytes in `data`, or the first reason they cannot be read.
fn payload<'a>(file: &Mp4File, data: &'a [u8], track: usize, i: usize) -> Result<&'a [u8], String> {
    let t = file.tracks.get(track).ok_or_else(|| format!("track {} is missing", track + 1))?;
    let s = t.samples.get(i).ok_or_else(|| format!("sample {} of track {} is missing", i + 1, track + 1))?;
    let start = usize::try_from(s.offset).map_err(|_| "sample offset too large".to_string())?;
    let end = start.checked_add(s.size as usize).ok_or_else(|| "sample range overflows".to_string())?;
    data.get(start..end).ok_or_else(|| format!("sample {} of track {} lies outside the file", i + 1, track + 1))
}

/// Read the joined bytes back and compare them with the slices (see the module text).
pub fn verify(joined: &[u8], parts: &[&[u8]]) -> Result<u64, JoinError> {
    let bad = |m: String| JoinError::Verify(m);
    let out = cfa4_isobmff::open(joined).map_err(|e| bad(format!("the joined file does not open: {e}")))?;
    let files: Vec<Mp4File> =
        parts.iter().map(|p| cfa4_isobmff::open(*p)).collect::<Result<_, _>>().map_err(|e| bad(format!("a slice does not open again: {e}")))?;
    let first = files.first().ok_or_else(|| bad("no slices".into()))?;
    if out.tracks.len() != first.tracks.len() {
        return Err(bad(format!("{} tracks, the slices have {}", out.tracks.len(), first.tracks.len())));
    }
    let mut total = 0u64;
    for (ti, track) in out.tracks.iter().enumerate() {
        let want: usize = files.iter().map(|f| f.tracks.get(ti).map_or(0, |t| t.samples.len())).sum();
        if track.samples.len() != want {
            return Err(bad(format!("track {} has {} samples, the slices have {want}", ti + 1, track.samples.len())));
        }
        let mut n = 0usize;
        for (pi, (file, data)) in files.iter().zip(parts).enumerate() {
            let src = file.tracks.get(ti).ok_or_else(|| bad(format!("slice {} has no track {}", pi + 1, ti + 1)))?;
            for (si, s) in src.samples.iter().enumerate() {
                let o = track.samples.get(n).ok_or_else(|| bad(format!("sample {} of track {} is missing", n + 1, ti + 1)))?;
                if o.size != s.size || o.duration != s.duration || o.is_sync != s.is_sync || o.pts - o.dts != s.pts - s.dts {
                    return Err(bad(format!(
                        "sample {} of track {} (slice {}, sample {}) differs in size, timing or sync flag",
                        n + 1,
                        ti + 1,
                        pi + 1,
                        si + 1
                    )));
                }
                let a = payload(&out, joined, ti, n).map_err(&bad)?;
                let b = payload(file, data, ti, si).map_err(&bad)?;
                if a != b {
                    return Err(bad(format!("the payload of sample {} of track {} (slice {}, sample {}) differs", n + 1, ti + 1, pi + 1, si + 1)));
                }
                n += 1;
            }
        }
        total += n as u64;
    }
    Ok(total)
}

/// Join the slice files (in slice order) into `dest`, verified, under a temporary name first.
pub fn join_slices(slices: &[PathBuf], dest: &Path, brand: Brand) -> Result<JoinReport, JoinError> {
    if slices.is_empty() || slices.len() > MAX_SLICES {
        return Err(JoinError::SliceCount(slices.len()));
    }
    let mut total = 0u64;
    for p in slices {
        let len = std::fs::metadata(p).map_err(|e| JoinError::Read { path: p.clone(), message: e.to_string() })?.len();
        total = total.saturating_add(len);
        if total > MAX_TOTAL_BYTES {
            return Err(JoinError::TooLarge { bytes: total });
        }
    }
    let data: Vec<Vec<u8>> =
        slices.iter().map(|p| std::fs::read(p).map_err(|e| JoinError::Read { path: p.clone(), message: e.to_string() })).collect::<Result<_, _>>()?;
    let parts: Vec<&[u8]> = data.iter().map(Vec::as_slice).collect();
    let joined = cfa4_isobmff::concat(&parts, brand).map_err(|e| JoinError::Join(e.to_string()))?;
    let samples = verify(&joined, &parts)?;
    let name = dest.file_name().and_then(|n| n.to_str()).ok_or_else(|| JoinError::Write("the destination has no file name".into()))?;
    let tmp = dest.with_file_name(format!(".{name}.part"));
    let write = || -> std::io::Result<()> {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&joined)?;
        f.sync_all()?;
        std::fs::rename(&tmp, dest)
    };
    if let Err(e) = write() {
        let _ = std::fs::remove_file(&tmp);
        return Err(JoinError::Write(e.to_string()));
    }
    Ok(JoinReport { path: dest.to_path_buf(), bytes: joined.len() as u64, slices: slices.len(), samples })
}
