//! The folder a developer or test run keeps every model in (CFA4-MODEL-MANAGER-001, chapter 17).
//!
//! With [`ENV`] unset nothing changes: speech, voice and face models live in `<data dir>/models`.
//! With it set they live in its `speech/` subfolder. A folder that is missing or not writable is
//! an error; there is no fallback folder.

use std::path::{Path, PathBuf};

use crate::{EngineError, Result, Session};

/// The environment variable that names the folder (`scripts/dev/test-model-env.sh` sets it).
pub const ENV: &str = "CFA4_MODELS_ROOT";

/// The folder [`ENV`] names; `None` when it is unset or empty.
pub fn from_env() -> Option<PathBuf> {
    std::env::var_os(ENV).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// Where speech models live under `root`. `None` for a relative root: nothing is read from a
/// folder that depends on the working directory.
pub(crate) fn speech_dir(root: &Path) -> Option<PathBuf> {
    root.is_absolute().then(|| root.join("speech"))
}

/// Fails unless `root` is an existing, writable, absolute folder. Never creates it.
fn writable(root: &Path) -> std::result::Result<(), String> {
    if !root.is_absolute() {
        return Err("must be an absolute path".into());
    }
    if !root.is_dir() {
        return Err("is missing or not a folder".into());
    }
    let probe = root.join(format!(".cfa4-write-test-{}", std::process::id()));
    std::fs::OpenOptions::new().write(true).create_new(true).open(&probe).map_err(|e| format!("is not writable: {e}"))?;
    std::fs::remove_file(&probe).map_err(|e| format!("is not writable: {e}"))
}

impl Session {
    /// The folder a model may be downloaded to: the checked `speech/` subfolder of
    /// [`Session::models_root`], or without a root the usual `<data dir>/models`.
    pub(crate) fn model_download_dir(&self) -> Result<PathBuf> {
        download_dir(self.models_root.as_deref())
    }
}

fn download_dir(root: Option<&Path>) -> Result<PathBuf> {
    let Some(root) = root else {
        return crate::transcript::models_dir().ok_or_else(|| EngineError::Other("no data directory for models".into()));
    };
    let refused = |why: String| EngineError::Other(format!("{ENV} `{}` {why}; nothing is downloaded elsewhere", root.display()));
    writable(root).map_err(refused)?;
    speech_dir(root).ok_or_else(|| refused("must be an absolute path".into()))
}

#[cfg(test)]
#[path = "models_root_tests.rs"]
mod tests;
