//! The user's routing preferences on disk (`$XDG_CONFIG_HOME/cfa4/route-preferences.json`, else
//! `$HOME/.config/cfa4/route-preferences.json`): which device each family may use. The Settings
//! page writes it (`route.setPreference`), the platform crate reads it once at start-up, so a change
//! applies the next time CFA4 starts (owner decision 2026-12-11: the decoder and the compositor
//! adapter are bound at start-up).
//!
//! Like the routing table, a missing file means the defaults, and a bad one is ignored as a whole
//! with a warning: half a preference set would send work somewhere nobody asked for.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::{Error, Preferences};

/// The largest preferences file read; the real one is a few hundred bytes.
pub const MAX_PREFERENCES_BYTES: usize = 64 * 1024;

/// The file name inside the `cfa4` configuration directory.
pub const FILE_NAME: &str = "route-preferences.json";

impl Preferences {
    /// The user's preferences file, `None` when neither `XDG_CONFIG_HOME` nor `HOME` is set.
    pub fn user_file_path() -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").filter(|v| !v.is_empty()).map(|h| PathBuf::from(h).join(".config")))?;
        Some(base.join("cfa4").join(FILE_NAME))
    }

    /// The preferences in `path`: the defaults when the file is missing, and the defaults with a
    /// warning when it cannot be read or is not a valid preference set (unknown fields included).
    pub fn load_user_file(path: &Path) -> (Preferences, Option<String>) {
        let file = match std::fs::File::open(path) {
            Ok(f) => f,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return (Preferences::default(), None),
            Err(e) => return (Preferences::default(), Some(format!("{}: {e}", path.display()))),
        };
        let mut text = String::new();
        // one byte more than allowed, so an oversized file is seen as such
        let limit = u64::try_from(MAX_PREFERENCES_BYTES).unwrap_or(u64::MAX).saturating_add(1);
        if let Err(e) = file.take(limit).read_to_string(&mut text) {
            return (Preferences::default(), Some(format!("{}: {e}", path.display())));
        }
        if text.len() > MAX_PREFERENCES_BYTES {
            return (Preferences::default(), Some(format!("{}: larger than {MAX_PREFERENCES_BYTES} bytes", path.display())));
        }
        // an object only: serde would also read an array as a struct
        let parsed = serde_json::from_str::<serde_json::Value>(&text)
            .map_err(|e| e.to_string())
            .and_then(|v| if v.is_object() { serde_json::from_value::<Preferences>(v).map_err(|e| e.to_string()) } else { Err("not an object".to_string()) });
        match parsed {
            Ok(p) => (p, None),
            Err(e) => (Preferences::default(), Some(format!("{}: {e}", path.display()))),
        }
    }

    /// Writes the preferences to `path` (the directory is made), through a temporary file and a
    /// rename, so a crash leaves the old file or the new one.
    pub fn save_user_file(&self, path: &Path) -> Result<(), Error> {
        let fail = |e: &dyn std::fmt::Display| Error::Preferences(format!("{}: {e}", path.display()));
        let text = serde_json::to_string_pretty(self).map_err(|e| fail(&e))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| fail(&e))?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, text + "\n").map_err(|e| fail(&e))?;
        std::fs::rename(&tmp, path).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            fail(&e)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DeviceId, Family, Preference};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("cfa4-route-prefs-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn a_missing_file_is_the_defaults_and_a_saved_one_comes_back() {
        let d = dir("roundtrip");
        let path = d.join("cfa4").join(FILE_NAME);
        assert_eq!(Preferences::load_user_file(&path), (Preferences::default(), None));
        let mut p = Preferences::default();
        p.set(Family::Display, Preference::Device(DeviceId::new("gpu:renderd129").unwrap()));
        p.set(Family::Ai, Preference::CpuOnly);
        p.allow_vendor_locked = false;
        p.save_user_file(&path).unwrap();
        assert_eq!(Preferences::load_user_file(&path), (p.clone(), None));
        p.set(Family::Display, Preference::Automatic);
        p.save_user_file(&path).unwrap();
        assert_eq!(Preferences::load_user_file(&path).0.display, Preference::Automatic, "saving again replaces the file");
        assert!(!path.with_extension("json.tmp").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_bad_file_is_ignored_as_a_whole_with_a_warning() {
        let d = dir("bad");
        std::fs::create_dir_all(&d).unwrap();
        let path = d.join(FILE_NAME);
        let too_big = " ".repeat(MAX_PREFERENCES_BYTES + 1);
        for bad in ["{", r#"{"display":"turbo"}"#, r#"{"video":"auto"}"#, r#"{"display":{"device":"GPU 0"}}"#, "[]", too_big.as_str()] {
            std::fs::write(&path, bad).unwrap();
            let (p, warning) = Preferences::load_user_file(&path);
            assert_eq!(p, Preferences::default(), "{bad:?}");
            assert!(warning.is_some(), "{bad:?}");
        }
        // fields left out keep their defaults
        std::fs::write(&path, r#"{"ai":"cpu_only"}"#).unwrap();
        let (p, warning) = Preferences::load_user_file(&path);
        assert_eq!((p.ai, p.display, warning), (Preference::CpuOnly, Preference::Automatic, None));
        // a directory where the file should be
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir_all(&path).unwrap();
        assert!(Preferences::load_user_file(&path).1.is_some());
        assert!(Preferences::default().save_user_file(&path).is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
