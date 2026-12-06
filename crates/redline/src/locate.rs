//! Finding REDline and checking which build it is.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::RedlineError;

/// A REDline program and what it says about itself.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Redline {
    pub path: PathBuf,
    /// The build string, e.g. `65.0.22`.
    pub build: String,
    /// The R3D SDK inside it, e.g. `9.1.1`, when `--help` names it.
    pub sdk: Option<String>,
}

/// Where REDline is searched: `$CFA4_REDLINE`, then `REDline` and `redline` on `PATH`, then the
/// places RED's installer and the developer script use.
pub fn candidates() -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Some(p) = std::env::var_os("CFA4_REDLINE") {
        out.push(PathBuf::from(p));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            out.push(dir.join("REDline"));
            out.push(dir.join("redline"));
        }
    }
    out.push(PathBuf::from("/usr/local/bin/REDline"));
    out
}

/// The first candidate that is REDline. An explicit `CFA4_REDLINE` that is not REDline is an error
/// (it is never silently replaced by another program).
pub fn find() -> Result<Redline, RedlineError> {
    let explicit = std::env::var_os("CFA4_REDLINE").is_some();
    for (i, c) in candidates().into_iter().enumerate() {
        if !c.is_file() {
            continue;
        }
        match probe(&c) {
            Ok(r) => return Ok(r),
            Err(e) if explicit && i == 0 => return Err(e),
            Err(_) => {}
        }
    }
    Err(RedlineError::NotFound)
}

/// Runs `path --help` and reads the build and SDK from it.
pub fn probe(path: &Path) -> Result<Redline, RedlineError> {
    let out = Command::new(path)
        .arg("--help")
        .stdin(Stdio::null())
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .output()
        .map_err(|e| RedlineError::Spawn(format!("{}: {e}", path.display())))?;
    let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&out.stderr));
    parse_version(&text)
        .map(|(build, sdk)| Redline { path: path.to_path_buf(), build, sdk })
        .ok_or_else(|| RedlineError::NotRedline(path.display().to_string()))
}

/// `REDline Build 65.0.22` and `R3DSDK 9.1.1-abcdef` from the `--help` text.
pub fn parse_version(text: &str) -> Option<(String, Option<String>)> {
    let build = word_after(text, "REDline Build ")?;
    let sdk = word_after(text, "R3DSDK ").map(|s| s.split('-').next().unwrap_or("").to_string()).filter(|s| !s.is_empty());
    Some((build, sdk))
}

fn word_after(text: &str, key: &str) -> Option<String> {
    // every occurrence: REDline prints "R3DSDK version R3DAPI 9.1.1-x … R3DSDK 9.1.1-x"
    text.match_indices(key).find_map(|(i, _)| {
        let rest = &text[i + key.len()..];
        let w: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '.' || *c == '-').collect();
        w.chars().next().is_some_and(|c| c.is_ascii_digit()).then_some(w)
    })
}

/// Compares dotted build numbers numerically (`65.0.22` against `65.0.3`).
pub fn build_at_least(build: &str, minimum: &str) -> bool {
    let parse = |s: &str| s.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (a, b) = (parse(build), parse(minimum));
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y {
            return x > y;
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_text_is_parsed() {
        let t = "REDline Build 65.0.22\nR3DSDK 9.1.1-0abcdef\nFile Settings:\n";
        assert_eq!(parse_version(t), Some(("65.0.22".into(), Some("9.1.1".into()))));
        assert_eq!(parse_version("REDline Build 7"), Some(("7".into(), None)));
        // the real text of build 65.0.22 (--help), with its log prefixes
        let real = "HDR Se[11-28-22-59-39-40091]<7f66> REDline Build 65.0.22   64bit Public Release\nREDCINE-X PROFESSIONAL Build 65.0.22 64bit\n[x]<y> Using R3DSDK version R3DAPI 9.1.1-f2071f0 (20251013 Lx64S RCX) R3DSDK 9.1.1-f2071f0 (20251013 Lx64D C3B3 RCX)";
        assert_eq!(parse_version(real), Some(("65.0.22".into(), Some("9.1.1".into()))));
        assert_eq!(parse_version("hello"), None);
        assert_eq!(parse_version("REDline Build x"), None);
    }

    #[test]
    fn builds_compare_numerically() {
        assert!(build_at_least("65.0.22", "65.0.3"));
        assert!(!build_at_least("65.0.3", "65.0.22"));
        assert!(build_at_least("65", "65.0.0"));
        assert!(build_at_least("66.0.0", "65.9.9"));
    }
}
