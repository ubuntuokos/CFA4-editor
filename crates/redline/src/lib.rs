//! R3D import through RED's REDline (CFA4-PROCODEC-002 11.2).
//!
//! REDline is RED's free command-line renderer. CFA4 never links the R3D SDK: the user installs
//! REDline, CFA4 starts it as a separate program (own process group, cleared environment) and
//! reads the frames it writes. A REDline crash, hang or refusal is a [`RedlineError`], never a
//! crash of CFA4. See `docs/development/redline.md` and the crate README.
//!
//! - [`locate`]: find REDline and read its build and R3D SDK version;
//! - [`meta`]: parse the text of `--printMeta` into clip metadata;
//! - [`job`]: the import job: arguments, run, progress, cancel, timeout, output frames.

pub mod job;
pub mod locate;
pub mod meta;

#[derive(Debug, thiserror::Error)]
pub enum RedlineError {
    #[error("REDline was not found: set CFA4_REDLINE or put REDline on PATH")]
    NotFound,
    #[error("{0} does not look like REDline")]
    NotRedline(String),
    #[error("REDline cannot be started: {0}")]
    Spawn(String),
    #[error("REDline stopped: {0}")]
    Failed(String),
    #[error("the import was cancelled")]
    Cancelled,
    #[error("REDline did not finish within {0:?}")]
    Timeout(std::time::Duration),
    #[error("invalid import settings: {0}")]
    Invalid(String),
}
