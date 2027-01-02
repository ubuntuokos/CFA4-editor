//! External 3D scene job contract (CFA4-VFX-001 section 12a, slice VFX-8.1).
//!
//! A job asks an external backend process (first Blender, later Gaffer) to render a 3D scene to
//! one EXR per frame. The process runs as `WorkerKind::ExternalRender` under a `cfa4-sandbox`
//! profile; this crate only names the messages and checks them. It starts nothing, reads no file
//! and changes no render contract version (the messages travel as the payload of the existing
//! worker protocol). Every check returns a [`JobError`] with a stable `VFX-E8xx` code; nothing
//! here can panic on hostile input (docs/rules/never-crash.md).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::path::{Component, Path};

use cfa4_render_contracts::{PathPolicy, ResourceLimits};
use serde::{Deserialize, Serialize};

/// Version of this job contract; a peer with another version is refused.
pub const JOB_VERSION: u32 = 1;
pub const MAX_DIMENSION: u32 = 16_384;
pub const MAX_PIXELS: u64 = 16_384 * 8_192;
pub const MAX_FRAMES: u64 = 100_000;
pub const MAX_AOVS: usize = 16;
pub const MAX_AOV_NAME: usize = 64;
pub const MAX_TEXT: usize = 4096;

/// The scene formats a job may name (already checked by `cfa4-model3d` / `cfa4-usd-import`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SceneFormat {
    Usd,
    Gltf,
}

/// Which backend runs the job. The job text is the same for every backend.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Backend {
    Blender,
    Gaffer,
}

/// Exact frame rate, never a float.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rate {
    pub num: u32,
    pub den: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRequest {
    pub version: u32,
    pub job: String,
    pub backend: Backend,
    pub scene: String,
    pub format: SceneFormat,
    /// Camera prim or node name; `None` = the scene's default camera.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub camera: Option<String>,
    pub first_frame: u64,
    pub frame_count: u64,
    pub rate: Rate,
    pub width: u32,
    pub height: u32,
    /// Extra AOVs besides the beauty pass, by name (`[A-Za-z0-9_.]`).
    #[serde(default)]
    pub aovs: Vec<String>,
    pub output_dir: String,
    pub limits: ResourceLimits,
}

/// Errors with a stable code; the UI maps the code to a translated header (VFX-I18N I-3).
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum JobError {
    #[error("VFX-E801: unsupported job version {0}")]
    Version(u32),
    #[error("VFX-E802: bad job identifier")]
    BadJobId,
    #[error("VFX-E803: path not allowed: {0}")]
    Path(String),
    #[error("VFX-E804: bad image size {width}x{height}")]
    Size { width: u32, height: u32 },
    #[error("VFX-E805: bad frame range")]
    Frames,
    #[error("VFX-E806: bad frame rate")]
    Rate,
    #[error("VFX-E807: bad AOV list")]
    Aov,
    #[error("VFX-E808: resource limits are not set")]
    Limits,
    #[error("VFX-E809: text too long or contains a control character")]
    Text,
    #[error("VFX-E810: backend answered out of order or with a wrong frame")]
    Protocol,
    #[error("VFX-E811: backend reported a failure: {0}")]
    Backend(String),
    #[error("VFX-E812: backend is not available")]
    Unavailable,
    #[error("VFX-E813: backend timed out")]
    Timeout,
}

impl JobError {
    /// The stable code, for the translation table.
    pub fn code(&self) -> &'static str {
        match self {
            JobError::Version(_) => "VFX-E801",
            JobError::BadJobId => "VFX-E802",
            JobError::Path(_) => "VFX-E803",
            JobError::Size { .. } => "VFX-E804",
            JobError::Frames => "VFX-E805",
            JobError::Rate => "VFX-E806",
            JobError::Aov => "VFX-E807",
            JobError::Limits => "VFX-E808",
            JobError::Text => "VFX-E809",
            JobError::Protocol => "VFX-E810",
            JobError::Backend(_) => "VFX-E811",
            JobError::Unavailable => "VFX-E812",
            JobError::Timeout => "VFX-E813",
        }
    }
}

fn clean_text(s: &str) -> bool {
    s.len() <= MAX_TEXT && !s.chars().any(char::is_control)
}

fn plain_name(s: &str, max: usize) -> bool {
    !s.is_empty() && s.len() <= max && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-') && !s.starts_with('.')
}

impl JobRequest {
    /// Check the whole request against the path policy; the first problem is the answer.
    pub fn validate(&self, paths: &PathPolicy) -> Result<(), JobError> {
        if self.version != JOB_VERSION {
            return Err(JobError::Version(self.version));
        }
        if !plain_name(&self.job, 64) {
            return Err(JobError::BadJobId);
        }
        for p in [&self.scene, &self.output_dir] {
            if !clean_text(p) || !paths.allows(p) {
                return Err(JobError::Path(sanitize(p)));
            }
        }
        if let Some(c) = &self.camera
            && (!clean_text(c) || c.is_empty())
        {
            return Err(JobError::Text);
        }
        if self.width == 0
            || self.height == 0
            || self.width > MAX_DIMENSION
            || self.height > MAX_DIMENSION
            || u64::from(self.width) * u64::from(self.height) > MAX_PIXELS
        {
            return Err(JobError::Size { width: self.width, height: self.height });
        }
        if self.frame_count == 0 || self.frame_count > MAX_FRAMES || self.first_frame.checked_add(self.frame_count).is_none() {
            return Err(JobError::Frames);
        }
        if self.rate.num == 0 || self.rate.den == 0 {
            return Err(JobError::Rate);
        }
        if self.aovs.len() > MAX_AOVS || self.aovs.iter().any(|a| !plain_name(a, MAX_AOV_NAME)) || has_duplicate(&self.aovs) {
            return Err(JobError::Aov);
        }
        if !self.limits.is_valid() {
            return Err(JobError::Limits);
        }
        Ok(())
    }

    /// Where frame `n` of this job (0-based within the job) is written: `<output_dir>/<job>_<index>.exr`,
    /// a name the request fully determines, so a backend never chooses a path.
    pub fn frame_path(&self, n: u64) -> Result<String, JobError> {
        if n >= self.frame_count {
            return Err(JobError::Frames);
        }
        let idx = self.first_frame.checked_add(n).ok_or(JobError::Frames)?;
        let dir = self.output_dir.trim_end_matches('/');
        Ok(format!("{dir}/{}_{idx:08}.exr", self.job))
    }
}

fn has_duplicate(v: &[String]) -> bool {
    v.iter().enumerate().any(|(i, a)| v[..i].contains(a))
}

/// A path for an error text: printable, short, never a control character.
fn sanitize(p: &str) -> String {
    p.chars().filter(|c| !c.is_control()).take(120).collect()
}

/// Backend identity, logged with every job (R8.6): the version text and the SHA-256 of the executable.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackendReport {
    pub backend: Backend,
    pub version: String,
    pub sha256: String,
}

impl BackendReport {
    pub fn validate(&self) -> Result<(), JobError> {
        let hex = self.sha256.len() == 64 && self.sha256.bytes().all(|b| b.is_ascii_hexdigit());
        if !hex || self.version.is_empty() || !clean_text(&self.version) {
            return Err(JobError::Protocol);
        }
        Ok(())
    }
}

/// Backend to host, one JSON line each.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type")]
pub enum JobEvent {
    Report(BackendReport),
    /// Frame `frame` (0-based within the job) is on disk at `path`.
    FrameDone {
        frame: u64,
        path: String,
    },
    Failed {
        message: String,
    },
    Finished {
        frames: u64,
    },
}

/// Follows the events of one job and refuses anything out of order, so the host can not be
/// talked into accepting a missing frame, a foreign path or a second finish.
#[derive(Debug)]
pub struct JobTracker<'a> {
    req: &'a JobRequest,
    reported: bool,
    next: u64,
    done: bool,
}

/// What the host should do with an accepted event.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accepted {
    Report,
    /// The frame's path, for the EXR reader (which applies its own size limits).
    Frame(u64, String),
    Complete,
}

impl<'a> JobTracker<'a> {
    pub fn new(req: &'a JobRequest) -> Self {
        JobTracker { req, reported: false, next: 0, done: false }
    }

    pub fn feed(&mut self, ev: &JobEvent) -> Result<Accepted, JobError> {
        if self.done {
            return Err(JobError::Protocol);
        }
        match ev {
            JobEvent::Report(r) => {
                if self.reported || self.next != 0 || r.backend != self.req.backend {
                    return Err(JobError::Protocol);
                }
                r.validate()?;
                self.reported = true;
                Ok(Accepted::Report)
            }
            JobEvent::FrameDone { frame, path } => {
                if !self.reported || *frame != self.next || *path != self.req.frame_path(*frame)? {
                    return Err(JobError::Protocol);
                }
                self.next += 1;
                Ok(Accepted::Frame(*frame, path.clone()))
            }
            JobEvent::Failed { message } => {
                self.done = true;
                Err(JobError::Backend(sanitize(message)))
            }
            JobEvent::Finished { frames } => {
                if !self.reported || *frames != self.req.frame_count || self.next != self.req.frame_count {
                    return Err(JobError::Protocol);
                }
                self.done = true;
                Ok(Accepted::Complete)
            }
        }
    }
}

/// Whether a path has no `..` and is absolute (shared helper for callers that hold a bare string).
pub fn is_plain_absolute(p: &str) -> bool {
    let p = Path::new(p);
    p.is_absolute() && !p.components().any(|c| matches!(c, Component::ParentDir))
}

#[cfg(test)]
mod tests;
