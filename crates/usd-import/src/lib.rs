//! Host side of the OpenUSD import worker (plan CFA4-OPENUSD-3D-001 1.1, phase U2).
//!
//! OpenUSD is C++ (TOST-1.0) and runs in the separate process `cfa4-usd-import` (`workers/usd-import/`), one
//! command per process, under Landlock and seccomp when the launcher is found, with a time, output and memory
//! limit (the host plumbing of `cfa4-usd-probe`). This crate starts it, parses the JSON scene description it
//! prints into a [`cfa4_model3d::Scene3d`], hashes the file and its dependencies, and turns every worker failure,
//! including an answer that is not a scene, into an [`Error`]. Nothing here can panic on worker output
//! (docs/rules/never-crash.md §0); no `unsafe`, no OpenUSD linkage in any Rust crate.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::path::Path;

use cfa4_model3d::{Format, Limits, Scene3d};
pub use cfa4_usd_probe::Error as WorkerError;
use cfa4_usd_probe::Worker;

/// Environment variable naming the import worker executable.
pub const WORKER_ENV: &str = "CFA4_USD_IMPORT";
/// Where an installed CFA4 keeps the import worker.
pub const INSTALLED_WORKER: &str = "/opt/cfa4/bin/cfa4-usd-import";

/// Why an import failed. Always a value, never a panic.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The worker is not installed (USD support is an optional package): the import is refused with this message.
    #[error("USD import needs the OpenUSD worker, which is not installed")]
    Unavailable,
    /// The worker failed, timed out, or reported an error.
    #[error("{0}")]
    Worker(WorkerError),
    /// The worker's answer is not a scene description.
    #[error("the USD worker answered with something that is not a scene: {0}")]
    BadScene(String),
    /// The file or one of its dependencies could not be hashed.
    #[error("{0}")]
    Model(String),
}

impl From<WorkerError> for Error {
    fn from(e: WorkerError) -> Self {
        match e {
            WorkerError::Unavailable => Error::Unavailable,
            other => Error::Worker(other),
        }
    }
}

/// The worker found through `CFA4_USD_IMPORT` or the installed path.
///
/// # Errors
/// [`Error::Unavailable`] when there is none.
pub fn discover() -> Result<Worker, Error> {
    Ok(Worker::discover_with(WORKER_ENV, INSTALLED_WORKER)?)
}

/// Parse the worker's JSON answer into a scene and check it against `limits`.
///
/// # Errors
/// [`Error::BadScene`] when the JSON is not a scene, names a node, mesh or camera that does not exist, has a node
/// that is its own ancestor, or holds more items than `limits.max_items`.
pub fn parse_scene(json: &str, limits: &Limits) -> Result<Scene3d, Error> {
    let mut scene: Scene3d = serde_json::from_str(json).map_err(|e| Error::BadScene(e.to_string()))?;
    if scene.format != Format::Usd {
        return Err(Error::BadScene("the format is not usd".into()));
    }
    let max = limits.max_items;
    if scene.nodes.len() > max || scene.meshes.len() > max || scene.cameras.len() > max || scene.animations.len() > max || scene.dependencies.len() > max {
        return Err(Error::BadScene("more items than the limit".into()));
    }
    for (i, n) in scene.nodes.iter().enumerate() {
        // A parent comes before its child, so no loop is possible; anything else is a hostile or broken answer.
        if n.parent.is_some_and(|p| p >= i) || n.mesh.is_some_and(|m| m >= scene.meshes.len()) || n.camera.is_some_and(|c| c >= scene.cameras.len()) {
            return Err(Error::BadScene(format!("node {i} points outside the scene")));
        }
        if n.matrix.iter().any(|v| !v.is_finite()) {
            return Err(Error::BadScene(format!("node {i} has a matrix that is not finite")));
        }
    }
    scene.copyright = None;
    Ok(scene)
}

/// Import a USD file: the scene description, the main file's SHA-256 and the dependencies' (like
/// [`cfa4_model3d::read_file`] does for the in-process formats).
///
/// # Errors
/// Any [`Error`]; a worker failure never panics the caller.
pub fn import_file(worker: &Worker, path: &Path, limits: &Limits) -> Result<(Scene3d, String), Error> {
    let json = worker.run_reading("import", path)?;
    let mut scene = parse_scene(&json, limits)?;
    let hash = cfa4_model3d::finish_external(&mut scene, path, limits).map_err(|e| Error::Model(e.to_string()))?;
    Ok((scene, hash))
}

#[cfg(test)]
mod tests;
