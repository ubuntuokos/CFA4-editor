//! 3D reconstruction commands (CFA4-SPATIAL-MOTION-INTELLIGENCE-001 SMI-13): the check of a COLMAP
//! dataset before a run and the import of a finished result.
//!
//! Nothing here trains. A run needs the `ai.job` runner, which the editor does not have yet, so
//! there is no `recon.start`; `recon.estimate` says so.

use std::path::{Path, PathBuf};

use cfa4_project::reconstruction::{Reconstruction, ReconstructionFile};
use cfa4_recon::colmap::Dataset;
use cfa4_recon::manifest::ReconManifest;
use cfa4_recon::ply::check_splat;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{Result, Session};

/// Why a reconstruction cannot be started from the editor yet.
pub const NOT_RUNNABLE: &str = "starting a reconstruction is not available yet: the editor has no runner for AI jobs";

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "recon.estimate",
            label: "Check Reconstruction Dataset",
            menu: &[],
            shortcut: None,
            params: r#"{"type":"object","properties":{"dataset":{"type":"string","description":"folder of a COLMAP dataset"},"images":{"type":"string","description":"folder of its pictures; default <dataset>/images"}},"required":["dataset"]}"#,
            enabled: always,
            run: estimate,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "recon.import",
            label: "Import Reconstruction",
            menu: &[],
            shortcut: None,
            params: r#"{"type":"object","properties":{"dir":{"type":"string","description":"folder of a finished result, with recon-manifest.json"}},"required":["dir"]}"#,
            enabled: always,
            run: import,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "recon.list",
            label: "List Reconstructions",
            menu: &[],
            shortcut: None,
            params: r#"{"type":"object","properties":{}}"#,
            enabled: always,
            run: list,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

fn folder(p: &Value, key: &str, cmd: &str) -> Result<PathBuf> {
    let path = str_p(p, key).filter(|s| !s.is_empty()).ok_or_else(|| bad(cmd, format!("`{key}` is required")))?;
    let path = PathBuf::from(path);
    if !path.is_absolute() || !path.is_dir() {
        return Err(bad(cmd, format!("`{key}` must be the full path of an existing folder")));
    }
    Ok(path)
}

fn estimate(_s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "recon.estimate";
    let root = folder(p, "dataset", CMD)?;
    let pictures = if str_p(p, "images").is_some() { folder(p, "images", CMD)? } else { root.join("images") };
    let data = Dataset::read(&root).map_err(|e| bad(CMD, e.to_string()))?;
    let files = data.image_files(&pictures).map_err(|e| bad(CMD, e.to_string()))?;
    let bytes = files.iter().fold(0u64, |sum, f| sum.saturating_add(f.metadata().map_or(0, |m| m.len())));
    let longest = data.cameras.iter().map(|c| c.width.max(c.height)).max().unwrap_or(0);
    Ok(json!({
        "dataset": root,
        "images": data.images.len(),
        "cameras": data.cameras.len(),
        "points": data.points.len(),
        "imageBytes": bytes,
        "longestSide": longest,
        // no measured history exists, so no time and no memory figure is given (plan 7.3)
        "seconds": Value::Null,
        "runnable": false,
        "reason": NOT_RUNNABLE,
    }))
}

/// The result file of the manifest, read in full and compared with what the manifest says.
fn checked_file(dir: &Path, name: &str, sha256: &str, bytes: u64) -> std::result::Result<ReconstructionFile, String> {
    let path = dir.join(name);
    // a link must not lead out of the result folder
    let real = path.canonicalize().map_err(|e| format!("{name}: {e}"))?;
    let inside = dir.canonicalize().map_err(|e| e.to_string())?;
    if !real.starts_with(&inside) || !real.is_file() {
        return Err(format!("{name}: not a file inside the result folder"));
    }
    let splat = check_splat(&real).map_err(|e| e.to_string())?;
    if splat.artifact.sha256 != sha256 || splat.artifact.bytes != bytes {
        return Err(format!("{name}: the file is not the one the manifest names (size or SHA-256 differs)"));
    }
    Ok(ReconstructionFile { file: name.to_string(), sha256: splat.artifact.sha256, bytes: splat.artifact.bytes, splats: splat.splats })
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "recon.import";
    let dir = folder(p, "dir", CMD)?;
    let manifest = ReconManifest::read(&dir).map_err(|e| bad(CMD, e.to_string()))?;
    let id = manifest.result_id.clone();
    if s.project.reconstructions.contains_key(&id) {
        return Err(bad(CMD, "this result is already in the project"));
    }
    let files = manifest
        .outputs
        .iter()
        .map(|o| checked_file(&dir, &o.file, &o.artifact.sha256, o.artifact.bytes))
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|e| bad(CMD, e))?;
    let unit = serde_json::to_value(manifest.world.unit).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default();
    let item = Reconstruction {
        dir: dir.to_string_lossy().into_owned(),
        job_id: manifest.job_id,
        engine: manifest.engine.name,
        engine_version: manifest.engine.version,
        profile: manifest.profile.name,
        unit,
        files,
        limitations: manifest.limitations,
    };
    let answer = row(&id, &item);
    s.edit("Import Reconstruction", move |project, _| {
        project.reconstructions.insert(id, item);
        Ok(())
    })?;
    Ok(answer)
}

fn row(id: &str, r: &Reconstruction) -> Value {
    let present = r.files.iter().all(|f| Path::new(&r.dir).join(&f.file).metadata().is_ok_and(|m| m.len() == f.bytes));
    let splats = r.files.iter().fold(0u64, |sum, f| sum.saturating_add(f.splats));
    json!({
        "id": id,
        "dir": r.dir,
        "engine": r.engine,
        "engineVersion": r.engine_version,
        "profile": r.profile,
        "unit": r.unit,
        "splats": splats,
        "files": r.files,
        "limitations": r.limitations,
        "filesPresent": present,
    })
}

fn list(s: &mut Session, _p: &Value) -> Result<Value> {
    let rows: Vec<Value> = s.project.reconstructions.iter().map(|(id, r)| row(id, r)).collect();
    Ok(json!({ "reconstructions": rows }))
}
