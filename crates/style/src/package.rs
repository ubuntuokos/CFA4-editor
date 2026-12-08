//! Reading a style package from disk, and its identity. A package that cannot be trusted is refused
//! (symbolic link, missing or oversized `STYLE.md`, too many or too large files); everything else is
//! read, with problems as diagnostics.

use std::fs;
use std::io::Read;
use std::os::unix::fs::MetadataExt;
use std::path::Path;

use sha2::{Digest, Sha256};

use crate::header::{Style, parse_style};
use crate::limits::*;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum StyleError {
    #[error("{0}")]
    Unreadable(String),
    #[error("a symbolic link is not followed: {0}")]
    Symlink(String),
    #[error("there is no STYLE.md in the folder")]
    NoStyleFile,
    #[error("{0} is larger than {MAX_FILE_BYTES} bytes")]
    FileTooLarge(String),
    #[error("the package holds more than {MAX_FILES} files or {MAX_PACKAGE_BYTES} bytes")]
    PackageTooLarge,
    #[error("`{0}` is not a valid style folder name (lower-case letters, digits, `-` and `_`)")]
    BadId(String),
    #[error("STYLE.md is not UTF-8 text")]
    NotUtf8,
}

fn read_plain(path: &Path, shown: &str) -> Result<Vec<u8>, StyleError> {
    let meta = fs::symlink_metadata(path).map_err(|e| StyleError::Unreadable(format!("{shown}: {e}")))?;
    if meta.file_type().is_symlink() {
        return Err(StyleError::Symlink(shown.into()));
    }
    if !meta.is_file() {
        return Err(StyleError::Unreadable(format!("{shown}: not a regular file")));
    }
    if meta.len() > MAX_FILE_BYTES as u64 {
        return Err(StyleError::FileTooLarge(shown.into()));
    }
    let file = fs::File::open(path).map_err(|e| StyleError::Unreadable(format!("{shown}: {e}")))?;
    let opened = file.metadata().map_err(|e| StyleError::Unreadable(format!("{shown}: {e}")))?;
    if !opened.is_file() || opened.dev() != meta.dev() || opened.ino() != meta.ino() {
        return Err(StyleError::Symlink(shown.into()));
    }
    let mut buf = Vec::new();
    file.take(MAX_FILE_BYTES as u64 + 1).read_to_end(&mut buf).map_err(|e| StyleError::Unreadable(format!("{shown}: {e}")))?;
    if buf.len() > MAX_FILE_BYTES {
        return Err(StyleError::FileTooLarge(shown.into()));
    }
    Ok(buf)
}

/// Every regular file below `dir` (relative path with `/`), in sorted order.
fn collect(dir: &Path, rel: &str, depth: usize, out: &mut Vec<String>) -> Result<(), StyleError> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .map_err(|e| StyleError::Unreadable(format!("{}: {e}", if rel.is_empty() { "." } else { rel })))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    for n in names {
        let shown = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
        let meta = fs::symlink_metadata(dir.join(&n)).map_err(|e| StyleError::Unreadable(format!("{shown}: {e}")))?;
        if meta.file_type().is_symlink() {
            return Err(StyleError::Symlink(shown));
        }
        if meta.is_dir() {
            if depth >= MAX_DEPTH {
                return Err(StyleError::PackageTooLarge);
            }
            collect(&dir.join(&n), &shown, depth + 1, out)?;
        } else if meta.is_file() {
            out.push(shown);
        }
        if out.len() > MAX_FILES {
            return Err(StyleError::PackageTooLarge);
        }
    }
    Ok(())
}

fn id_ok(id: &str) -> bool {
    !id.is_empty() && id.chars().count() <= 64 && id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// Reads one package: the folder name is its id, `STYLE.md` its description, and every file of the
/// folder counts into the SHA-256 identity (path and content, in path order).
pub fn read_package(dir: &Path) -> Result<Style, StyleError> {
    let id = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if !id_ok(&id) {
        return Err(StyleError::BadId(id));
    }
    let meta = fs::symlink_metadata(dir).map_err(|e| StyleError::Unreadable(e.to_string()))?;
    if meta.file_type().is_symlink() {
        return Err(StyleError::Symlink(id));
    }
    let mut files = Vec::new();
    collect(dir, "", 0, &mut files)?;
    if !files.iter().any(|f| f == "STYLE.md") {
        return Err(StyleError::NoStyleFile);
    }
    let mut hasher = Sha256::new();
    let mut total = 0usize;
    let mut style_text = Vec::new();
    for f in &files {
        let bytes = read_plain(&dir.join(f), f)?;
        total += bytes.len();
        if total > MAX_PACKAGE_BYTES {
            return Err(StyleError::PackageTooLarge);
        }
        hasher.update((f.len() as u64).to_le_bytes());
        hasher.update(f.as_bytes());
        hasher.update((bytes.len() as u64).to_le_bytes());
        hasher.update(&bytes);
        if f == "STYLE.md" {
            style_text = bytes;
        }
    }
    let text = String::from_utf8(style_text).map_err(|_| StyleError::NotUtf8)?;
    let mut st = parse_style(&text);
    st.id = id;
    st.hash = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    Ok(st)
}

/// Reads every package folder directly below `root`. A folder that is refused is reported with its
/// name; the rest load. The result is in folder-name order.
pub fn read_library(root: &Path) -> Result<(Vec<Style>, Vec<(String, StyleError)>), StyleError> {
    let meta = fs::symlink_metadata(root).map_err(|e| StyleError::Unreadable(e.to_string()))?;
    if meta.file_type().is_symlink() {
        return Err(StyleError::Symlink(root.to_string_lossy().into_owned()));
    }
    let mut names: Vec<String> = fs::read_dir(root)
        .map_err(|e| StyleError::Unreadable(e.to_string()))?
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    let (mut ok, mut bad) = (Vec::new(), Vec::new());
    for n in names {
        let p = root.join(&n);
        let Ok(m) = fs::symlink_metadata(&p) else { continue };
        if !m.is_dir() && !m.file_type().is_symlink() {
            continue; // loose files beside the packages are ignored
        }
        if ok.len() + bad.len() >= MAX_STYLES {
            bad.push((n, StyleError::PackageTooLarge));
            break;
        }
        match read_package(&p) {
            Ok(s) => ok.push(s),
            Err(e) => bad.push((n, e)),
        }
    }
    Ok((ok, bad))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-style-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn the_hash_follows_every_file() {
        let root = tmp("hash");
        let p = root.join("calm");
        fs::create_dir_all(p.join("refs")).unwrap();
        fs::write(p.join("STYLE.md"), "---\nname: Calm\n---\nslow").unwrap();
        let a = read_package(&p).unwrap();
        assert_eq!(a.id, "calm");
        assert_eq!(a.hash.len(), 64);
        assert_eq!(read_package(&p).unwrap().hash, a.hash, "reading twice gives one identity");
        fs::write(p.join("refs/note.txt"), "x").unwrap();
        let b = read_package(&p).unwrap();
        assert_ne!(a.hash, b.hash, "another file is another style");
        fs::write(p.join("refs/note.txt"), "y").unwrap();
        assert_ne!(b.hash, read_package(&p).unwrap().hash, "a changed file is another style");
    }

    #[test]
    fn untrusted_packages_are_refused() {
        let root = tmp("refuse");
        let p = root.join("bad");
        fs::create_dir_all(&p).unwrap();
        assert_eq!(read_package(&p), Err(StyleError::NoStyleFile));
        fs::write(p.join("STYLE.md"), vec![b'x'; MAX_FILE_BYTES + 1]).unwrap();
        assert!(matches!(read_package(&p), Err(StyleError::FileTooLarge(_))));
        fs::write(p.join("STYLE.md"), [0xff, 0xfe]).unwrap();
        assert_eq!(read_package(&p), Err(StyleError::NotUtf8));
        fs::write(p.join("STYLE.md"), "---\nname: x\n---\n").unwrap();
        std::os::unix::fs::symlink("/etc/hostname", p.join("link")).unwrap();
        assert!(matches!(read_package(&p), Err(StyleError::Symlink(_))));
        let up = root.join("Upper Case");
        fs::create_dir_all(&up).unwrap();
        assert!(matches!(read_package(&up), Err(StyleError::BadId(_))));
        let link = root.join("alias");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        assert!(matches!(read_package(&link), Err(StyleError::Symlink(_))));
    }

    #[test]
    fn a_library_loads_what_it_can() {
        let root = tmp("lib");
        for (n, body) in [("a", "---\nname: A\n---\n"), ("b", "---\nname: B\nbroken line\n---\n")] {
            fs::create_dir_all(root.join(n)).unwrap();
            fs::write(root.join(n).join("STYLE.md"), body).unwrap();
        }
        fs::create_dir_all(root.join("empty")).unwrap();
        fs::write(root.join("loose.txt"), "x").unwrap();
        let (ok, bad) = read_library(&root).unwrap();
        assert_eq!(ok.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(), ["a", "b"]);
        assert_eq!(ok[1].diagnostics.len(), 1, "a bad field is a diagnostic, not a refusal");
        assert_eq!(bad, vec![("empty".to_string(), StyleError::NoStyleFile)]);
        assert!(read_library(&root.join("missing")).is_err());
    }
}
