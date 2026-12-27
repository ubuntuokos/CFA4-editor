//! The user's own QC profiles (`$XDG_CONFIG_HOME/cfa4/qc-profiles/<id>.toml`, plan 9.5).
//!
//! A profile is saved only after it parses and validates; the id is the file name, so it can only
//! be `a-z`, `0-9` and `-` (never a path); a built-in id is taken; the write is atomic. Every
//! function takes the folder, so the callers (engine, CLI) decide where it is and tests use a
//! scratch folder.

use std::io::Write;
use std::path::{Path, PathBuf};

use crate::Error;
use crate::profile::{BUILTIN, QcProfile};

/// Longest user profile id.
pub const MAX_USER_ID: usize = 64;
/// Most profile files read from the folder.
pub const MAX_FILES: usize = 256;

/// The user's profile folder: `$XDG_CONFIG_HOME/cfa4/qc-profiles`, else
/// `$HOME/.config/cfa4/qc-profiles`; `None` when neither variable is set (same rule as the user's
/// `routing.toml`).
pub fn user_dir() -> Option<PathBuf> {
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".config")))?;
    Some(base.join("cfa4").join("qc-profiles"))
}

/// Whether `id` is a built-in profile id.
pub fn is_builtin(id: &str) -> bool {
    BUILTIN.iter().any(|(b, _)| *b == id)
}

/// Checks that `id` can name a user profile: `a-z`, `0-9`, `-`, 1 to 64 characters, starting with
/// a letter or digit, and not a built-in id.
pub fn check_user_id(id: &str) -> Result<(), Error> {
    let shown: String = id.chars().take(MAX_USER_ID).collect();
    let bytes = id.as_bytes();
    let ok = !bytes.is_empty()
        && bytes.len() <= MAX_USER_ID
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
        && bytes.first().is_some_and(|b| *b != b'-');
    if !ok {
        return Err(Error::InvalidProfile(format!("invalid profile id `{shown}`: use a-z, 0-9 and `-`, at most {MAX_USER_ID} characters")));
    }
    if is_builtin(id) {
        return Err(Error::InvalidProfile(format!("`{shown}` is a built-in profile id; duplicate it under another id")));
    }
    Ok(())
}

fn file_of(dir: &Path, id: &str) -> PathBuf {
    dir.join(format!("{id}.toml"))
}

/// The profile files in `dir`: the id (file stem) and the parsed profile or why it is unusable. A
/// missing folder is an empty list.
pub fn list(dir: &Path) -> Vec<(String, Result<QcProfile, String>)> {
    let Ok(rd) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut names: Vec<String> =
        rd.filter_map(|e| e.ok()).filter_map(|e| e.file_name().to_str().map(str::to_owned)).filter(|n| n.ends_with(".toml") && !n.starts_with('.')).collect();
    names.sort();
    names.truncate(MAX_FILES);
    names
        .into_iter()
        .map(|n| {
            let id = n.trim_end_matches(".toml").to_owned();
            let r = load(dir, &id).map_err(|e| e.to_string());
            (id, r)
        })
        .collect()
}

/// The text of a user profile file.
pub fn read_text(dir: &Path, id: &str) -> Result<String, Error> {
    check_user_id(id)?;
    let path = file_of(dir, id);
    let text = std::fs::read_to_string(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { Error::UnknownProfile(id.to_owned()) } else { Error::Io(format!("{}: {e}", path.display())) }
    })?;
    Ok(text)
}

/// A user profile by id.
pub fn load(dir: &Path, id: &str) -> Result<QcProfile, Error> {
    let p = QcProfile::from_toml(&read_text(dir, id)?)?;
    if p.id != id {
        return Err(Error::InvalidProfile(format!("the file is named `{id}` but the profile id is `{}`", p.id)));
    }
    Ok(p)
}

/// Validates `text` and saves it as a user profile; returns the saved profile. The `version` is
/// raised above the one on disk (and never lowered), so a report that names an older version can
/// still be told apart from the edited profile.
pub fn save(dir: &Path, text: &str) -> Result<QcProfile, Error> {
    let p = QcProfile::from_toml(text)?;
    check_user_id(&p.id)?;
    let path = file_of(dir, &p.id);
    let on_disk = std::fs::read_to_string(&path).ok().and_then(|t| QcProfile::from_toml(&t).ok());
    let final_text = match on_disk {
        Some(old) if old.sha256 == p.sha256 => return Ok(old),
        Some(old) if p.version <= old.version => with_version(text, old.version.saturating_add(1))?,
        _ => text.to_owned(),
    };
    let saved = QcProfile::from_toml(&final_text)?;
    std::fs::create_dir_all(dir).map_err(|e| Error::Io(format!("{}: {e}", dir.display())))?;
    write_atomic(&path, final_text.as_bytes()).map_err(|e| Error::Io(format!("{}: {e}", path.display())))?;
    Ok(saved)
}

/// A copy of the profile whose TOML is `source_text` under a new id (and title), saved in `dir`
/// at version 1. The copy is made on the text, so `[target]` and `[tolerance]` stay as written.
pub fn duplicate(dir: &Path, source_text: &str, new_id: &str, title: Option<&str>) -> Result<QcProfile, Error> {
    check_user_id(new_id)?;
    if file_of(dir, new_id).exists() {
        return Err(Error::InvalidProfile(format!("a profile `{new_id}` already exists")));
    }
    let mut t: toml::Table = toml::from_str(source_text).map_err(|e| Error::InvalidProfile(e.to_string()))?;
    t.insert("id".into(), toml::Value::String(new_id.to_owned()));
    t.insert("version".into(), toml::Value::Integer(1));
    if let Some(title) = title {
        t.insert("title".into(), toml::Value::String(title.to_owned()));
    }
    let text = toml::to_string_pretty(&t).map_err(|e| Error::InvalidProfile(e.to_string()))?;
    save(dir, &text)
}

/// Deletes a user profile file.
pub fn delete(dir: &Path, id: &str) -> Result<(), Error> {
    check_user_id(id)?;
    let path = file_of(dir, id);
    std::fs::remove_file(&path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { Error::UnknownProfile(id.to_owned()) } else { Error::Io(format!("{}: {e}", path.display())) }
    })
}

fn with_version(text: &str, version: u32) -> Result<String, Error> {
    let mut v: toml::Table = toml::from_str(text).map_err(|e| Error::InvalidProfile(e.to_string()))?;
    v.insert("version".into(), toml::Value::Integer(i64::from(version)));
    toml::to_string_pretty(&v).map_err(|e| Error::InvalidProfile(e.to_string()))
}

/// Writes through a temporary file in the same folder and renames it over `path`.
fn write_atomic(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = dir.join(format!(".{name}.{}.tmp", std::process::id()));
    let r = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        std::fs::rename(&tmp, path)
    })();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-qc-userdir-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn builtin_text(id: &str) -> String {
        BUILTIN.iter().find(|(b, _)| *b == id).map(|(_, t)| (*t).to_owned()).unwrap_or_default()
    }

    /// The blank built-in profile as a user profile: `id` and `version` set on the text.
    fn blank(id: &str, version: u32) -> String {
        let mut t: toml::Table = toml::from_str(&builtin_text("custom-blank")).unwrap_or_default();
        t.insert("id".into(), toml::Value::String(id.into()));
        t.insert("version".into(), toml::Value::Integer(i64::from(version)));
        toml::to_string_pretty(&t).unwrap_or_default()
    }

    #[test]
    fn ids_are_never_paths() {
        for bad in ["", "../x", "a/b", "A", "-a", "a.b", "a b", "delivery-web", &"a".repeat(65)] {
            assert!(check_user_id(bad).is_err(), "{bad:?}");
        }
        assert!(check_user_id("my-archive-2").is_ok());
    }

    #[test]
    fn save_list_load_delete() {
        let d = scratch("sld");
        assert!(list(&d).is_empty());
        let p = save(&d, &blank("mine", 1)).unwrap();
        assert_eq!((p.id.as_str(), p.version), ("mine", 1));
        assert_eq!(list(&d).len(), 1);
        assert_eq!(load(&d, "mine").unwrap().sha256, p.sha256);
        delete(&d, "mine").unwrap();
        assert!(list(&d).is_empty());
        assert!(matches!(delete(&d, "mine"), Err(Error::UnknownProfile(_))));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn saving_a_changed_profile_raises_the_version() {
        let d = scratch("ver");
        let a = save(&d, &blank("mine", 1)).unwrap();
        let again = save(&d, &blank("mine", 1)).unwrap();
        assert_eq!((again.version, again.sha256.as_str()), (1, a.sha256.as_str()), "unchanged: nothing to do");
        let mut t: toml::Table = toml::from_str(&blank("mine", 1)).unwrap();
        t.insert("title".into(), toml::Value::String("Edited".into()));
        let b = save(&d, &toml::to_string_pretty(&t).unwrap()).unwrap();
        assert_eq!(b.version, 2);
        assert_ne!(b.sha256, a.sha256);
        assert_eq!(load(&d, "mine").unwrap().title, "Edited");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn invalid_and_builtin_ids_are_refused_and_nothing_is_written() {
        let d = scratch("bad");
        assert!(save(&d, "schema = \"nope\"").is_err());
        assert!(save(&d, &blank("delivery-web", 1)).is_err());
        assert!(save(&d, &blank("../escape", 1)).is_err());
        assert!(!d.exists() || list(&d).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn duplicate_copies_a_builtin_under_a_new_id() {
        let d = scratch("dup");
        let src = builtin_text("archive-ffv1-mkv");
        let orig = QcProfile::from_toml(&src).unwrap();
        let c = duplicate(&d, &src, "my-ffv1", Some("My FFV1")).unwrap();
        assert_eq!((c.id.as_str(), c.version, c.title.as_str()), ("my-ffv1", 1, "My FFV1"));
        assert_eq!(c.target, orig.target);
        assert!(duplicate(&d, &src, "my-ffv1", None).is_err(), "no overwrite");
        assert!(duplicate(&d, &src, "mezzanine", None).is_err(), "built-in id is taken");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_file_whose_name_and_id_differ_is_listed_as_broken() {
        let d = scratch("name");
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("other.toml"), blank("mine", 1)).unwrap();
        let l = list(&d);
        assert!(l[0].1.is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
