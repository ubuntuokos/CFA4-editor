//! The user's LUT folder (Settings ▸ Color ▸ User LUT folder): its LUTs are offered in every
//! project and are copied into a project when used. The folder is read in the background, so a
//! slow disk never holds up the engine.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use web_time::Instant;

use cfa4_color::{LutFormat, hald};

/// Folder levels below the chosen one that are read.
const MAX_DEPTH: usize = 3;
/// Most LUTs offered, and most directory entries looked at.
const MAX_LUTS: usize = 500;
const MAX_VISITED: usize = 10_000;
/// A listing older than this is read again when asked for.
const STALE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserLut {
    pub path: String,
    /// Path inside the folder, without the extension.
    pub name: String,
    pub format: &'static str,
}

#[derive(Default)]
struct Listing {
    luts: Vec<UserLut>,
    read: Option<Instant>,
    scanning: bool,
}

fn listings() -> &'static Mutex<HashMap<PathBuf, Listing>> {
    static L: OnceLock<Mutex<HashMap<PathBuf, Listing>>> = OnceLock::new();
    L.get_or_init(Default::default)
}

/// A PNG counts only when its header says it has the size of a Hald CLUT.
fn is_hald(path: &Path) -> bool {
    let size = image::ImageReader::open(path).ok().and_then(|r| r.with_guessed_format().ok()).and_then(|r| r.into_dimensions().ok());
    size.is_some_and(|(w, h)| hald::level_of(w, h).is_ok())
}

/// The LUT files of `folder`, sorted by name. Symlinked folders are not followed.
pub fn scan(folder: &Path) -> Vec<UserLut> {
    let mut out = Vec::new();
    let mut visited = 0usize;
    let mut todo = vec![(folder.to_path_buf(), 0usize)];
    while let Some((dir, depth)) = todo.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for entry in entries.flatten() {
            visited += 1;
            if visited > MAX_VISITED || out.len() >= MAX_LUTS {
                todo.clear();
                break;
            }
            let path = entry.path();
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                if depth < MAX_DEPTH && !entry.file_name().to_string_lossy().starts_with('.') {
                    todo.push((path, depth + 1));
                }
                continue;
            }
            // only regular files (or links to them): opening a pipe or a device could hang
            if !path.is_file() {
                continue;
            }
            let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
            let format = match LutFormat::from_path(&path.to_string_lossy()) {
                Some(f) => f.extension(),
                None if ext == "png" && is_hald(&path) => "png",
                None => continue,
            };
            let name = path.strip_prefix(folder).unwrap_or(&path).with_extension("").to_string_lossy().into_owned();
            out.push(UserLut { path: path.to_string_lossy().into_owned(), name, format });
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()).then_with(|| a.path.cmp(&b.path)));
    out
}

fn store(folder: &Path, luts: Vec<UserLut>) {
    let mut all = listings().lock().unwrap_or_else(|e| e.into_inner());
    let l = all.entry(folder.to_path_buf()).or_default();
    l.luts = luts;
    l.read = Some(Instant::now());
    l.scanning = false;
}

/// The last listing of `folder` and whether a new one is being read. A missing or old listing
/// starts a read in the background; with `wait` the folder is read before returning.
pub fn list(folder: &str, refresh: bool, wait: bool) -> (Vec<UserLut>, bool) {
    if folder.trim().is_empty() {
        return (Vec::new(), false);
    }
    let path = PathBuf::from(folder);
    if wait {
        let luts = scan(&path);
        store(&path, luts.clone());
        return (luts, false);
    }
    let mut all = listings().lock().unwrap_or_else(|e| e.into_inner());
    let l = all.entry(path.clone()).or_default();
    if !l.scanning && (refresh || l.read.is_none_or(|t| t.elapsed() > STALE)) {
        l.scanning = true;
        let dir = path.clone();
        let spawned = std::thread::Builder::new().name("cfa4-lut-folder".into()).spawn(move || {
            let luts = std::panic::catch_unwind(|| scan(&dir)).unwrap_or_default();
            store(&dir, luts);
        });
        l.scanning = spawned.is_ok();
    }
    (l.luts.clone(), l.scanning)
}
