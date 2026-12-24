//! Starting the speech worker process and connecting to it.

use std::io::{BufReader, BufWriter};
use std::os::unix::fs::DirBuilderExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use cfa4_ai_protocol::SOCKET_ENV;
use cfa4_project::Transcript;
use cfa4_speech::{Options, ProgressFn, SpeechError, Transcriber};

use crate::client::{run_job, run_vad};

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

struct Guard {
    child: Child,
    dir: PathBuf,
}

impl Drop for Guard {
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

fn io(e: impl std::fmt::Display) -> SpeechError {
    SpeechError::Io(e.to_string())
}

/// Start `exe`, wait for its connection on a private socket and hand the stream to `body`; the
/// worker process and its directory are removed afterwards, whatever `body` returns.
fn with_worker<T>(exe: &Path, body: impl FnOnce(std::os::unix::net::UnixStream) -> Result<T, SpeechError>) -> Result<T, SpeechError> {
    let dir = private_dir().map_err(io)?;
    let socket = dir.join("worker.sock");
    let listener = UnixListener::bind(&socket).map_err(io)?;
    listener.set_nonblocking(true).map_err(io)?;
    let child = Command::new(exe)
        .env(SOCKET_ENV, &socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| SpeechError::Unavailable(format!("cannot start the speech worker {}: {e}", exe.display())))?;
    let mut guard = Guard { child, dir };
    let started = Instant::now();
    let stream = loop {
        match listener.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if let Ok(Some(status)) = guard.child.try_wait() {
                    return Err(SpeechError::Unavailable(format!("the speech worker exited at start ({status})")));
                }
                if started.elapsed() > CONNECT_TIMEOUT {
                    return Err(SpeechError::Unavailable("the speech worker did not connect in time".into()));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            Err(e) => return Err(io(e)),
        }
    };
    stream.set_nonblocking(false).map_err(io)?;
    body(stream)
}

impl Transcriber for WorkerTranscriber {
    fn id(&self) -> String {
        self.model.clone()
    }

    fn transcribe(&self, audio: &[f32], opts: &Options, progress: ProgressFn<'_>) -> Result<Transcript, SpeechError> {
        with_worker(&self.exe, |stream| {
            let reader = BufReader::new(stream.try_clone().map_err(io)?);
            run_job(reader, BufWriter::new(stream), &self.shm_dir, &self.model, &self.models_dir, audio, opts, progress).map_err(SpeechError::from)
        })
    }
}

/// The Silero voice detector run by the speech worker (`silero-vad`), one worker process per call.
/// A missing model is `NotInstalled` (the user downloads it), never another detector.
pub struct WorkerVad {
    exe: PathBuf,
    models_dir: PathBuf,
    shm_dir: PathBuf,
}

impl WorkerVad {
    /// `exe`: the worker program; `models_dir`: where the user's downloaded models live.
    pub fn new(exe: PathBuf, models_dir: PathBuf) -> Self {
        Self { exe, models_dir, shm_dir: PathBuf::from("/dev/shm") }
    }

    /// The shared-memory directory (tests use a private one).
    #[must_use]
    pub fn with_shm_dir(mut self, dir: PathBuf) -> Self {
        self.shm_dir = dir;
        self
    }

    /// The worker program named by `CFA4_SPEECH_WORKER`, if it is set and exists.
    pub fn from_env(models_dir: PathBuf) -> Option<Self> {
        let exe = PathBuf::from(std::env::var_os("CFA4_SPEECH_WORKER")?);
        exe.is_file().then(|| Self::new(exe, models_dir))
    }

    /// The voiced flag of every detector window of `audio` (16 kHz mono) and the window size in samples.
    ///
    /// # Errors
    /// `NotInstalled` without the model, `Unavailable` without a working worker, `Cancelled` when
    /// `progress` returned `false`.
    pub fn voiced(&self, audio: &[f32], progress: ProgressFn<'_>) -> Result<(Vec<bool>, usize), SpeechError> {
        with_worker(&self.exe, |stream| {
            let reader = BufReader::new(stream.try_clone().map_err(io)?);
            run_vad(reader, BufWriter::new(stream), &self.shm_dir, &self.models_dir, audio, progress).map_err(SpeechError::from)
        })
    }
}
