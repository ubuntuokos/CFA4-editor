//! Loads a folder of recipe files without trusting the folder: no symlinks (files, folders or the
//! root), no path leaving the root, only regular `.json` files, bounded depth, count and size. A bad
//! file is reported and skipped; the rest still load.

use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::{Component, Path, PathBuf};

use crate::error::{ErrorClass, RecipeError};
use crate::limits::*;
use crate::registry::{ImportOutcome, Registry};

/// What a folder load did, file by file in path order.
#[derive(Debug, Default)]
pub struct LoadReport {
    pub accepted: Vec<(String, ImportOutcome)>,
    pub rejected: Vec<(String, RecipeError)>,
}

fn path_err(code: &'static str, msg: impl Into<String>, path: &str) -> RecipeError {
    RecipeError::new(ErrorClass::Path, code, msg).at(path)
}

/// Checks a relative path from a manifest or an import request: not empty, not absolute, no `..`,
/// no `.`, no backslash or NUL, no empty component, at most `MAX_DIR_DEPTH + 1` components.
pub fn check_relative_path(p: &str) -> Result<(), RecipeError> {
    if p.is_empty() || p.contains('\0') || p.contains('\\') {
        return Err(path_err("RECIPE_PATH_INVALID", "the path is empty or contains a backslash or NUL", p));
    }
    if p.starts_with('/') {
        return Err(path_err("RECIPE_PATH_ABSOLUTE", "the path is absolute", p));
    }
    let mut n = 0usize;
    for part in p.split('/') {
        if part.is_empty() || part == "." {
            return Err(path_err("RECIPE_PATH_INVALID", "the path has an empty or '.' component", p));
        }
        if part == ".." {
            return Err(path_err("RECIPE_PATH_TRAVERSAL", "the path leaves the root", p));
        }
        n += 1;
    }
    if n > MAX_DIR_DEPTH + 1 {
        return Err(path_err("RECIPE_PATH_DEEP", "the path is nested too deeply", p));
    }
    Ok(())
}

/// Reads one regular file of at most [`MAX_RECIPE_BYTES`], refusing symlinks and other file types.
fn read_plain_file(path: &Path, shown: &str) -> Result<Vec<u8>, RecipeError> {
    let meta = fs::symlink_metadata(path).map_err(|e| RecipeError::new(ErrorClass::Path, "RECIPE_PATH_UNREADABLE", e.to_string()).at(shown))?;
    if meta.file_type().is_symlink() {
        return Err(path_err("RECIPE_PATH_SYMLINK", "symbolic links are not followed", shown));
    }
    if !meta.is_file() {
        return Err(path_err("RECIPE_PATH_NOT_FILE", "not a regular file", shown));
    }
    if meta.len() > MAX_RECIPE_BYTES as u64 {
        return Err(
            RecipeError::new(ErrorClass::TooLarge, "RECIPE_FILE_TOO_LARGE", format!("{} bytes exceed the limit of {MAX_RECIPE_BYTES}", meta.len())).at(shown)
        );
    }
    let file = fs::File::open(path).map_err(|e| RecipeError::new(ErrorClass::Path, "RECIPE_PATH_UNREADABLE", e.to_string()).at(shown))?;
    // The path may have been swapped for a symlink between the check and the open: the opened file
    // must be the very file that was checked.
    let opened = file.metadata().map_err(|e| RecipeError::new(ErrorClass::Path, "RECIPE_PATH_UNREADABLE", e.to_string()).at(shown))?;
    if !opened.is_file() || opened.dev() != meta.dev() || opened.ino() != meta.ino() {
        return Err(path_err("RECIPE_PATH_SYMLINK", "the file changed while it was being opened", shown));
    }
    // The file may have grown since the check: read at most one byte over the limit.
    let mut buf = Vec::new();
    file.take(MAX_RECIPE_BYTES as u64 + 1)
        .read_to_end(&mut buf)
        .map_err(|e| RecipeError::new(ErrorClass::Path, "RECIPE_PATH_UNREADABLE", e.to_string()).at(shown))?;
    Ok(buf)
}

struct Walk<'a> {
    reg: &'a mut Registry,
    report: LoadReport,
    /// Every entry looked at (files, folders, rejected names): one budget for the whole walk.
    seen: usize,
    exhausted: bool,
}

impl Walk<'_> {
    /// Counts one entry; once the budget is spent the walk stops and says so once.
    fn spend(&mut self, shown: &str) -> bool {
        if self.exhausted {
            return false;
        }
        self.seen += 1;
        if self.seen > MAX_FILES {
            self.exhausted = true;
            self.report.rejected.push((
                shown.to_string(),
                RecipeError::new(ErrorClass::TooLarge, "RECIPE_TOO_MANY_FILES", format!("more than {MAX_FILES} entries; the rest was not loaded")).at(shown),
            ));
            return false;
        }
        true
    }
}

impl Walk<'_> {
    fn dir(&mut self, dir: &Path, rel: &str, depth: usize) {
        let entries = match fs::read_dir(dir) {
            Ok(e) => e,
            Err(e) => {
                let shown = if rel.is_empty() { ".".to_string() } else { rel.to_string() };
                self.report.rejected.push((shown.clone(), RecipeError::new(ErrorClass::Path, "RECIPE_PATH_UNREADABLE", e.to_string()).at(shown)));
                return;
            }
        };
        let mut names: Vec<(String, PathBuf)> = Vec::new();
        for e in entries {
            let e = match e {
                Ok(e) => e,
                Err(err) => {
                    let shown = if rel.is_empty() { ".".to_string() } else { rel.to_string() };
                    self.report.rejected.push((shown.clone(), RecipeError::new(ErrorClass::Path, "RECIPE_PATH_UNREADABLE", err.to_string()).at(shown)));
                    continue;
                }
            };
            let Some(name) = e.file_name().to_str().map(str::to_string) else {
                self.report.rejected.push((format!("{rel}<non-utf8>"), path_err("RECIPE_PATH_INVALID", "the file name is not valid UTF-8", rel)));
                continue;
            };
            names.push((name, e.path()));
            if names.len() > MAX_FILES {
                self.exhausted = true;
                self.report.rejected.push((
                    if rel.is_empty() { ".".to_string() } else { rel.to_string() },
                    RecipeError::new(
                        ErrorClass::TooLarge,
                        "RECIPE_TOO_MANY_FILES",
                        format!("more than {MAX_FILES} entries in one folder; the rest was not loaded"),
                    )
                    .at(rel),
                ));
                break;
            }
        }
        names.sort();
        for (name, path) in names {
            let shown = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
            if !self.spend(&shown) {
                return;
            }
            let Ok(meta) = fs::symlink_metadata(&path) else {
                self.report.rejected.push((shown.clone(), path_err("RECIPE_PATH_UNREADABLE", "cannot read file information", &shown)));
                continue;
            };
            if meta.file_type().is_symlink() {
                self.report.rejected.push((shown.clone(), path_err("RECIPE_PATH_SYMLINK", "symbolic links are not followed", &shown)));
            } else if meta.is_dir() {
                if depth >= MAX_DIR_DEPTH {
                    self.report.rejected.push((shown.clone(), path_err("RECIPE_PATH_DEEP", "the folder is nested too deeply", &shown)));
                } else {
                    self.dir(&path, &shown, depth + 1);
                }
            } else if name.ends_with(".json") {
                let result = read_plain_file(&path, &shown).and_then(|bytes| self.reg.import_bytes(&bytes).map_err(|e| e.at(&shown)));
                match result {
                    Ok(o) => self.report.accepted.push((shown, o)),
                    Err(e) => self.report.rejected.push((shown, e)),
                }
            }
        }
    }
}

/// Loads every `*.json` file under `root` (a real folder, not a symlink) into `registry`.
pub fn load_dir(root: &Path, registry: &mut Registry) -> Result<LoadReport, RecipeError> {
    let shown = root.display().to_string();
    let meta = fs::symlink_metadata(root).map_err(|e| RecipeError::new(ErrorClass::Path, "RECIPE_PATH_UNREADABLE", e.to_string()).at(&shown))?;
    if meta.file_type().is_symlink() {
        return Err(path_err("RECIPE_PATH_SYMLINK", "the root folder is a symbolic link", &shown));
    }
    if !meta.is_dir() {
        return Err(path_err("RECIPE_PATH_NOT_DIR", "the root is not a folder", &shown));
    }
    if root.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(path_err("RECIPE_PATH_TRAVERSAL", "the root path contains '..'", &shown));
    }
    let mut w = Walk { reg: registry, report: LoadReport::default(), seen: 0, exhausted: false };
    w.dir(root, "", 0);
    Ok(w.report)
}
