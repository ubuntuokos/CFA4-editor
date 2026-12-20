use crate::BackendDescriptor;
use cfa4_texture_model::Manifest;
use std::path::PathBuf;

/// Stable codes a backend reports; the orchestrator maps them to task states and the UI to text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BackendErrorCode {
    /// The input is not something this backend can encode (channel set, size, format).
    Unsupported,
    /// The input is damaged or breaks a manifest rule.
    InvalidInput,
    LicenseBlocked,
    RuntimeBlocked,
    /// The isolated encoder process failed (exit code, signal, sandbox refusal).
    ToolFailed,
    Cancelled,
    Timeout,
    /// A size, memory or time limit was reached.
    ResourceLimit,
    /// A bug in the backend; never a panic.
    Internal,
}

impl BackendErrorCode {
    /// Whether running the same job again can succeed without a change (a timeout or a
    /// full disk can; a licence block cannot).
    pub fn is_retryable(self) -> bool {
        matches!(self, Self::Timeout | Self::ResourceLimit | Self::ToolFailed | Self::Cancelled)
    }
}

#[derive(Debug, thiserror::Error)]
#[error("{code:?}: {message}")]
pub struct BackendError {
    pub code: BackendErrorCode,
    pub message: String,
}

impl BackendError {
    pub fn new(code: BackendErrorCode, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

/// One encode job. The backend reads `sources` and writes only inside `staging_dir`; it never
/// touches the project, the database or the user's source files (plan §4).
#[derive(Clone, Debug)]
pub struct EncodeRequest {
    /// Absolute paths of the source files, in `source_assets` order.
    pub sources: Vec<PathBuf>,
    /// Empty, private directory owned by the job; the orchestrator publishes from it after validation.
    pub staging_dir: PathBuf,
    /// The manifest skeleton: sources, channels, mips, parameters. The backend fills the payload fields.
    pub manifest: Manifest,
}

#[derive(Clone, Debug)]
pub struct EncodeOutcome {
    /// Payload file inside `staging_dir`, relative to it.
    pub payload: PathBuf,
    /// The completed manifest (payload URI and hash, backend version, metrics when measured).
    pub manifest: Manifest,
}

#[derive(Clone, Debug)]
pub struct DecodeRequest {
    pub manifest: Manifest,
    pub payload: PathBuf,
    /// Where the decoded channel images go (CPU reference decode, used by the paritás tests).
    pub staging_dir: PathBuf,
}

/// What `validate` found out about a payload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationReport {
    pub payload_hash_ok: bool,
    pub decodes: bool,
    pub notes: Vec<String>,
}

/// The contract every backend implements. Methods are synchronous; the caller runs them in a worker
/// under `catch_unwind` (R2.5) and can cancel by dropping the isolated process, not by a flag here.
pub trait CompressionBackend: Send + Sync {
    fn descriptor(&self) -> &BackendDescriptor;

    /// Compresses the sources into `staging_dir`.
    fn encode(&self, request: &EncodeRequest) -> Result<EncodeOutcome, BackendError>;

    /// Decodes on the CPU for the reference comparison; backends without a CPU decoder return
    /// [`BackendErrorCode::Unsupported`].
    fn decode(&self, request: &DecodeRequest) -> Result<(), BackendError>;

    /// Checks a produced payload: hash, structure and that it decodes.
    fn validate(&self, manifest: &Manifest, payload: &std::path::Path) -> Result<ValidationReport, BackendError>;
}
