//! Bounded, read-only walk of the package. Symbolic links are never followed.

use std::fs;
use std::path::Path;

use crate::Limits;

pub(crate) struct Entry {
    /// `/`-separated, relative to the root.
    pub path: String,
    pub size: u64,
}

#[derive(Default)]
pub(crate) struct Walk {
    pub files: Vec<Entry>,
    pub dirs: Vec<String>,
    /// Symbolic links and other non-regular entries.
    pub irregular: Vec<String>,
    pub over_files: bool,
    pub over_depth: Vec<String>,
    pub errors: Vec<(String, String)>,
}

pub(crate) fn walk(root: &Path, limits: &Limits) -> Walk {
    let mut w = Walk::default();
    let mut stack: Vec<(std::path::PathBuf, String, usize)> = vec![(root.to_path_buf(), String::new(), 0)];
    while let Some((dir, rel, depth)) = stack.pop() {
        let rd = match fs::read_dir(&dir) {
            Ok(r) => r,
            Err(e) => {
                w.errors.push((rel.clone(), e.to_string()));
                continue;
            }
        };
        // never hold more entries of one folder than the file limit allows: a hostile folder with
        // millions of entries must not decide how much memory the validator takes
        let mut items: Vec<_> = rd.filter_map(Result::ok).take(limits.max_files.saturating_add(1)).collect();
        if items.len() > limits.max_files {
            w.over_files = true;
        }
        items.sort_by_key(|e| e.file_name());
        for e in items {
            let name = e.file_name().to_string_lossy().into_owned();
            let path = if rel.is_empty() { name } else { format!("{rel}/{name}") };
            let Ok(meta) = fs::symlink_metadata(e.path()) else {
                w.errors.push((path, "cannot read metadata".into()));
                continue;
            };
            let ft = meta.file_type();
            if ft.is_symlink() || !(ft.is_file() || ft.is_dir()) {
                w.irregular.push(path);
            } else if ft.is_dir() {
                if depth + 1 > limits.max_depth {
                    w.over_depth.push(path);
                } else {
                    w.dirs.push(path.clone());
                    stack.push((e.path(), path, depth + 1));
                }
            } else {
                if w.files.len() >= limits.max_files {
                    w.over_files = true;
                    return w;
                }
                w.files.push(Entry { path, size: meta.len() });
            }
        }
    }
    w.files.sort_by(|a, b| a.path.cmp(&b.path));
    w
}
