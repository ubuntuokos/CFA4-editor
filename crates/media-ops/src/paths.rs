// SPDX-License-Identifier: GPL-3.0-or-later
//! Path rules (plan "Biztonsági szabályok"): only absolute, canonical paths (so no `..`, no symlink in
//! any component), inputs are existing plain files under a read root or the work directory, outputs are
//! new files directly in the work directory. A name may not start with `-` (it would read as an option)
//! or carry control characters; URLs are not paths.

use std::path::{Component, Path, PathBuf};

use crate::Reject;

const MAX_PATH_BYTES: usize = 4096;
const MAX_NAME_BYTES: usize = 200;

fn bad(what: &'static str, reason: impl Into<String>) -> Reject {
    Reject::Path { what, reason: reason.into() }
}

/// Text rules shared by every path: not empty, bounded, no control character, no URL, absolute.
fn check_text(what: &'static str, text: &str) -> Result<(), Reject> {
    if text.is_empty() || text.len() > MAX_PATH_BYTES {
        return Err(bad(what, "empty or too long"));
    }
    if text.chars().any(char::is_control) {
        return Err(bad(what, "contains a control character"));
    }
    if text.contains("://") {
        return Err(bad(what, "a URL is not a path"));
    }
    if !text.starts_with('/') {
        return Err(bad(what, "must be an absolute path"));
    }
    if Path::new(text).components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Err(bad(what, "`.` and `..` are not allowed"));
    }
    Ok(())
}

/// Every component after the root: not starting with `-`.
fn check_names(what: &'static str, path: &Path) -> Result<(), Reject> {
    for c in path.components() {
        if let Component::Normal(n) = c {
            let n = n.to_string_lossy();
            if n.starts_with('-') {
                return Err(bad(what, "a name may not start with `-`"));
            }
        }
    }
    Ok(())
}

/// The canonical form of `path` must be `path` itself: no symlink and no redundant part anywhere.
fn canonical(what: &'static str, path: &Path) -> Result<PathBuf, Reject> {
    let canon = std::fs::canonicalize(path).map_err(|e| bad(what, format!("{}: {e}", path.display())))?;
    if canon != path {
        return Err(bad(what, format!("{} is not canonical (a symlink or a redundant part): {}", path.display(), canon.display())));
    }
    Ok(canon)
}

/// A directory (`workDir`, a read root).
pub fn check_dir(what: &'static str, text: &str) -> Result<PathBuf, Reject> {
    check_text(what, text)?;
    let path = PathBuf::from(text);
    check_names(what, &path)?;
    let path = canonical(what, &path)?;
    let meta = std::fs::symlink_metadata(&path).map_err(|e| bad(what, e.to_string()))?;
    if !meta.is_dir() {
        return Err(bad(what, "not a directory"));
    }
    Ok(path)
}

/// An input: an existing plain file under one of `roots` (the work directory counts as a root).
pub fn check_input(text: &str, roots: &[PathBuf]) -> Result<PathBuf, Reject> {
    const WHAT: &str = "input";
    check_text(WHAT, text)?;
    let path = PathBuf::from(text);
    check_names(WHAT, &path)?;
    let path = canonical(WHAT, &path)?;
    let meta = std::fs::symlink_metadata(&path).map_err(|e| bad(WHAT, e.to_string()))?;
    if !meta.is_file() {
        return Err(bad(WHAT, format!("{} is not a plain file", path.display())));
    }
    if !roots.iter().any(|r| path.starts_with(r)) {
        return Err(bad(WHAT, format!("{} is outside the allowed folders", path.display())));
    }
    Ok(path)
}

/// A file name for a new output: not empty, no leading `.` or `-`, bounded, no separators.
fn check_out_name(what: &'static str, name: &str) -> Result<(), Reject> {
    if name.is_empty() || name.len() > MAX_NAME_BYTES {
        return Err(bad(what, "the file name is empty or too long"));
    }
    if name.starts_with('.') || name.starts_with('-') {
        return Err(bad(what, "the file name may not start with `.` or `-`"));
    }
    Ok(())
}

/// A new output file directly in `work_dir`. `exts`: allowed extensions (lower case); empty = any.
pub fn check_output(what: &'static str, text: &str, work_dir: &Path, exts: &[&str]) -> Result<PathBuf, Reject> {
    check_text(what, text)?;
    let path = PathBuf::from(text);
    if path.parent() != Some(work_dir) {
        return Err(bad(what, format!("must be directly in the work directory {}", work_dir.display())));
    }
    let name = path.file_name().and_then(|n| n.to_str()).ok_or_else(|| bad(what, "the file name is not valid UTF-8"))?;
    check_out_name(what, name)?;
    if !exts.is_empty() {
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
        if !exts.contains(&ext.as_str()) {
            return Err(bad(what, format!("the extension must be one of: {}", exts.join(", "))));
        }
    }
    match std::fs::symlink_metadata(&path) {
        Ok(_) => Err(bad(what, format!("{} already exists (nothing is overwritten)", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(path),
        Err(e) => Err(bad(what, e.to_string())),
    }
}

/// The hidden name an output is written under until it is committed (plan: staging, then `hard_link`).
pub fn staging_path(final_path: &Path, run_tag: &str) -> PathBuf {
    let name = final_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    final_path.with_file_name(format!(".cfa4-mediaops-{run_tag}-{name}"))
}
