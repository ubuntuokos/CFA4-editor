//! Starting a worker process and connecting to it, and the speech transcriber on top.

use std::ffi::OsString;
use std::io::{BufReader, BufWriter};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use cfa4_ai_protocol::SOCKET_ENV;
use cfa4_project::Transcript;
use cfa4_speech::{Options, ProgressFn, SpeechError, Transcriber};

use crate::client::{JobError, run_job};

/// How long the worker may take to connect after it was started.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// A [`Transcriber`] that runs the CFA4 speech worker (`cfa4-speech-worker`, from the CFA4-AI_modules
/// repository) as a separate process for each transcription.
pub struct WorkerTranscriber {
    exe: PathBuf,
    models_dir: PathBuf,
    model: String,
    shm_dir: PathBuf,
}

impl WorkerTranscriber {
    /// `exe`: the worker program; `models_dir`: where the user's downloaded models live; `model`:
    /// the catalogue id (`whisper-base`).
    pub fn new(exe: PathBuf, models_dir: PathBuf, model: String) -> Self {
        Self { exe, models_dir, model, shm_dir: PathBuf::from("/dev/shm") }
    }

    /// The shared-memory directory (tests use a private one).
    #[must_use]
    pub fn with_shm_dir(mut self, dir: PathBuf) -> Self {
        self.shm_dir = dir;
        self
    }

    /// The worker program named by `CFA4_SPEECH_WORKER`, if it is set and exists.
    pub fn from_env(models_dir: PathBuf, model: &str) -> Option<Self> {
        let exe = PathBuf::from(std::env::var_os("CFA4_SPEECH_WORKER")?);
        exe.is_file().then(|| Self::new(exe, models_dir, model.to_string()))
    }
}

/// A started worker and its private socket directory; dropping it kills the process.
pub(crate) struct WorkerProcess {
    child: Child,
    dir: PathBuf,
}

impl WorkerProcess {
    /// Waits for the worker to exit by itself, then kills what is left.
    pub(crate) fn wait_then_kill(mut self, grace: Duration) {
        let started = Instant::now();
        while started.elapsed() < grace && matches!(self.child.try_wait(), Ok(None)) {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

impl Drop for WorkerProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn private_dir() -> std::io::Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_dir()).unwrap_or_else(std::env::temp_dir);
    let dir = base.join(format!(
        "cfa4-ai-{}-{:x}",
        std::process::id(),
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
    ));
    std::fs::DirBuilder::new().mode(0o700).create(&dir)?;
    Ok(dir)
}

/// Starts the worker `exe` with the extra variables `envs` and waits until it connects.
pub(crate) fn spawn_worker(exe: &Path, envs: &[(&str, OsString)]) -> Result<(WorkerProcess, UnixStream), String> {
    let dir = private_dir().map_err(|e| e.to_string())?;
    let socket = dir.join("worker.sock");
    let listener = UnixListener::bind(&socket).map_err(|e| e.to_string())?;
    listener.set_nonblocking(true).map_err(|e| e.to_string())?;
    let child = Command::new(exe)
        .env(SOCKET_ENV, &socket)
        .envs(envs.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("cannot start the worker {}: {e}", exe.display()))?;
    let mut process = WorkerProcess { child, dir };
    let started = Instant::now();
    loop {
        match listener.accept() {
            Ok((stream, _)) => {
                stream.set_nonblocking(false).map_err(|e| e.to_string())?;
                return Ok((process, stream));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if let Ok(Some(status)) = process.child.try_wait() {
                    return Err(format!("the worker exited at start ({status})"));
                }
                if started.elapsed() > CONNECT_TIMEOUT {
                    return Err("the worker did not connect in time".into());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn io(e: impl std::fmt::Display) -> SpeechError {
    SpeechError::Io(e.to_string())
}

impl Transcriber for WorkerTranscriber {
    fn id(&self) -> String {
        self.model.clone()
    }

    fn transcribe(&self, audio: &[f32], opts: &Options, progress: ProgressFn<'_>) -> Result<Transcript, SpeechError> {
        let (_process, stream) = spawn_worker(&self.exe, &[]).map_err(SpeechError::Unavailable)?;
        let reader = BufReader::new(stream.try_clone().map_err(io)?);
        let result = run_job(reader, BufWriter::new(stream), &self.shm_dir, &self.model, &self.models_dir, audio, opts, progress);
        match result {
            Ok(t) => Ok(t),
            Err(JobError::Cancelled) => Err(SpeechError::Cancelled),
            Err(e) => Err(e.into()),
        }
    }
}
