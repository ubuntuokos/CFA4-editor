//! Where a scheduled run keeps its reports (plan ch. 9). The timer is off until the owner
//! enables it (`packaging/dev/cfa4-assurance.timer`).

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::{AssuranceError, Run, report, report_md};

/// The largest report that is read back.
const MAX_REPORT_BYTES: u64 = 32 * 1024 * 1024;

/// The newest report of a profile.
pub fn latest(dir: &Path, profile: &str) -> PathBuf {
    let name: String = profile.chars().filter(|c| c.is_ascii_lowercase() || *c == '-').collect();
    dir.join(format!("latest-{name}.json"))
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), AssuranceError> {
    let failed = |e: std::io::Error| AssuranceError::Report(format!("{}: {e}", path.display()));
    // a reader never sees half a file
    let partial = path.with_extension("partial");
    let mut file = fs::File::create(&partial).map_err(failed)?;
    file.write_all(bytes).and_then(|()| file.sync_all()).map_err(failed)?;
    fs::rename(&partial, path).map_err(failed)
}

/// Write `<run>.json`, `<run>.md` and the profile's newest report into `dir`.
pub fn keep(dir: &Path, run: &Run) -> Result<(), AssuranceError> {
    let value = report::report(run)?;
    let json = serde_json::to_vec_pretty(&value).map_err(|e| AssuranceError::Report(e.to_string()))?;
    fs::create_dir_all(dir).map_err(|e| AssuranceError::Report(format!("{}: {e}", dir.display())))?;
    // the run id is our own UUID
    write(&dir.join(format!("{}.json", run.meta.run_id)), &json)?;
    write(&dir.join(format!("{}.md", run.meta.run_id)), report_md::markdown(&value)?.as_bytes())?;
    write(&latest(dir, &run.meta.profile), &json)
}

/// The run of an earlier report file, checked against its SHA-256.
pub fn load(path: &Path) -> Result<Run, AssuranceError> {
    let failed = |why: String| AssuranceError::Report(format!("{}: {why}", path.display()));
    let meta = fs::metadata(path).map_err(|e| failed(e.to_string()))?;
    if !meta.is_file() || meta.len() > MAX_REPORT_BYTES {
        return Err(failed("not a regular file of an accepted size".into()));
    }
    let text = fs::read_to_string(path).map_err(|e| failed(e.to_string()))?;
    let value: Value = serde_json::from_str(&text).map_err(|e| failed(e.to_string()))?;
    report::verify(&value)?;
    serde_json::from_value(value.get("run").cloned().unwrap_or_default()).map_err(|e| failed(e.to_string()))
}
