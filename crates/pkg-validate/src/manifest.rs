//! `sha256sum`-style manifest: `<hex>  <relative path>` (or `<hex> *<path>`), `#` comments.

use std::collections::BTreeMap;

use crate::profile::Algorithm;

pub(crate) struct Manifest {
    pub entries: BTreeMap<String, String>,
    /// Lines that could not be used (1-based number, why).
    pub problems: Vec<(usize, String)>,
}

pub(crate) fn safe_relative(p: &str) -> bool {
    !p.is_empty() && !p.starts_with('/') && !p.contains('\\') && !p.contains('\0') && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

pub(crate) fn parse(text: &str, algorithm: Algorithm) -> Manifest {
    let want = algorithm.hex_len();
    let mut m = Manifest { entries: BTreeMap::new(), problems: Vec::new() };
    for (i, raw) in text.lines().enumerate() {
        let line = raw.trim_end_matches('\r');
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let n = i + 1;
        let Some((hash, rest)) = line.split_once(' ') else {
            m.problems.push((n, "no separator between hash and path".into()));
            continue;
        };
        let path = rest.strip_prefix(' ').or_else(|| rest.strip_prefix('*')).unwrap_or(rest);
        if hash.len() != want || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            m.problems.push((n, format!("hash is not {want} hex digits")));
            continue;
        }
        if !safe_relative(path) {
            m.problems.push((n, format!("unsafe path {path:?}")));
            continue;
        }
        if m.entries.insert(path.to_string(), hash.to_ascii_lowercase()).is_some() {
            m.problems.push((n, format!("duplicate entry for {path}")));
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_rejects() {
        let h = "a".repeat(64);
        let t = format!("# c\n{h}  a/b.mxf\n{h} *c.mov\nzz  x\n{h}  ../evil\n{h}  a/b.mxf\n");
        let m = parse(&t, Algorithm::Sha256);
        assert_eq!(m.entries.len(), 2);
        assert_eq!(m.problems.len(), 3);
    }
}
