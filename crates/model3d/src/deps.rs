//! Dependency hashing: relative files next to the asset, never outside its folder.

use crate::{Limits, Scene3d};
use sha2::{Digest, Sha256};
use std::path::{Component, Path, PathBuf};

pub(crate) fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut s = String::with_capacity(64);
    for b in digest.iter() {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// SHA-256 of a file (hex), `None` when it cannot be read or is over `max_bytes`.
pub fn hash_file(path: &Path, max_bytes: u64) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > max_bytes {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(sha256_hex(&bytes))
}

/// Percent-decode a URI path part; invalid escapes keep the text as written.
fn decode_uri(uri: &str) -> String {
    let b = uri.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b.get(i) == Some(&b'%') {
            let hex = b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(v) = hex {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b.get(i).copied().unwrap_or(b'?'));
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The path a relative URI names inside `dir`, or `None` when it would leave the folder
/// (absolute path, `..`, a scheme).
pub(crate) fn safe_join(dir: &Path, uri: &str) -> Option<PathBuf> {
    let decoded = decode_uri(uri);
    if decoded.contains(':') || decoded.contains('\\') {
        return None;
    }
    let rel = Path::new(&decoded);
    let mut out = dir.to_path_buf();
    for c in rel.components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(out)
}

/// Fill `sha256` and `missing` of every dependency. A dependency that leaves the asset's folder is
/// reported as unsupported and counts as missing.
pub fn resolve_dependencies(scene: &mut Scene3d, dir: &Path, limits: &Limits) {
    let mut escaped = Vec::new();
    for d in scene.dependencies.iter_mut() {
        match safe_join(dir, &d.uri).and_then(|p| hash_file(&p, limits.max_bytes)) {
            Some(h) => {
                d.sha256 = Some(h);
                d.missing = false;
            }
            None => {
                d.sha256 = None;
                d.missing = true;
                if safe_join(dir, &d.uri).is_none() {
                    escaped.push(d.uri.clone());
                }
            }
        }
    }
    if let Some(first) = escaped.first() {
        scene.unsupported("dependency-outside-folder", format!("{} dependency path(s) leave the asset folder, e.g. {first}", escaped.len()));
    }
}
