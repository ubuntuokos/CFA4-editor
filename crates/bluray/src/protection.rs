//! Detection of an AACS-protected disc (plan CFA4-AACS-001, direction B).
//!
//! CFA4 neither writes nor removes AACS (`docs/licensing.md`, "Blu-ray and AACS"). A reader of a
//! BDMV folder asks [`check_unprotected`] first: a folder with an `AACS` directory or a
//! `Unit_Key_RO.inf` is reported and not read any further; no key is looked for. Only names are
//! looked at, never the contents of the files.

use std::path::Path;

use crate::{Error, Result};

/// The names (compared case-insensitively) that mark a disc as AACS-protected, in the folder
/// that holds `BDMV` (a disc root) or in `BDMV` itself.
const AACS_DIR: &str = "AACS";
const KEY_FILE: &str = "Unit_Key_RO.inf";

fn has_entry(dir: &Path, wanted: &str) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    rd.flatten().any(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case(wanted))
}

/// Whether `dir` (a disc root or a `BDMV` folder) carries AACS marks.
pub fn is_aacs_protected(dir: &Path) -> bool {
    let mut places = vec![dir.to_path_buf()];
    if let Ok(rd) = std::fs::read_dir(dir) {
        places.extend(rd.flatten().filter(|e| e.file_name().to_string_lossy().eq_ignore_ascii_case("BDMV")).map(|e| e.path()));
    }
    places.iter().any(|p| has_entry(p, AACS_DIR) || has_entry(p, KEY_FILE))
}

/// `Ok` for a disc folder without AACS marks, [`Error::AacsProtected`] otherwise.
pub fn check_unprotected(dir: &Path) -> Result<()> {
    if is_aacs_protected(dir) { Err(Error::AacsProtected) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-aacs-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn an_aacs_folder_or_key_file_marks_the_disc_protected_and_nothing_else_does() {
        let plain = fresh("plain");
        std::fs::create_dir_all(plain.join("BDMV/STREAM")).unwrap();
        assert!(!is_aacs_protected(&plain) && check_unprotected(&plain).is_ok());
        assert!(check_unprotected(&plain.join("does-not-exist")).is_ok(), "a missing folder is not a protection mark");

        let root = fresh("root");
        std::fs::create_dir_all(root.join("BDMV")).unwrap();
        std::fs::create_dir_all(root.join("AACS")).unwrap();
        assert!(matches!(check_unprotected(&root), Err(Error::AacsProtected)));

        let lower = fresh("lower");
        std::fs::create_dir_all(lower.join("bdmv")).unwrap();
        std::fs::create_dir_all(lower.join("aacs")).unwrap();
        assert!(is_aacs_protected(&lower), "names are compared without case");

        let key = fresh("key");
        std::fs::create_dir_all(key.join("BDMV")).unwrap();
        std::fs::write(key.join("BDMV/Unit_Key_RO.inf"), b"x").unwrap();
        assert!(is_aacs_protected(&key) && is_aacs_protected(&key.join("BDMV")));

        for d in [plain, root, lower, key] {
            let _ = std::fs::remove_dir_all(d);
        }
    }

    #[test]
    fn a_disc_cfa4_writes_is_not_protected() {
        let d = fresh("own");
        std::fs::create_dir_all(d.join("BDMV/STREAM")).unwrap();
        std::fs::write(d.join("BDMV/index.bdmv"), b"INDX").unwrap();
        assert!(check_unprotected(&d).is_ok());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_message_names_the_reason() {
        assert_eq!(Error::AacsProtected.to_string(), "AACS-protected disc: it cannot be imported");
    }
}
