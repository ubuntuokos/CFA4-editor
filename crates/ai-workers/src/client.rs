//! The conversation with one worker connection, independent of how the connection was made.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use cfa4_ai_protocol::{
    Buffer, BufferKind, Device, ErrorCode, Hello, Load, MIN_PROTOCOL_VERSION, Message, MessageReader, PROTOCOL_VERSION, PixelFormat, Run, Tier, VersionRange,
    write_message,
};
use cfa4_project::Transcript;
use cfa4_speech::{Options, SpeechError};

/// Largest transcript the host reads back (bytes).
const OUTPUT_BYTES: u64 = 16 << 20;
/// Largest audio the host sends (16 kHz mono f32, about 4 hours).
const MAX_AUDIO_SAMPLES: usize = 16_000 * 3600 * 4;

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Why a worker job failed.
#[derive(Debug)]
pub enum JobError {
    /// The user stopped it (the progress callback returned `false`).
    Cancelled,
    /// The worker answered with a protocol `error`.
    Worker { code: ErrorCode, message: String },
    /// Framing, transport or shared-memory failure, or an unexpected message.
    Transport(String),
}

impl From<JobError> for SpeechError {
    fn from(e: JobError) -> Self {
        match e {
            JobError::Cancelled => SpeechError::Cancelled,
            JobError::Worker { code: ErrorCode::ModelMissing, message } => SpeechError::NotInstalled(message),
            JobError::Worker { code: ErrorCode::Unsupported, message } => SpeechError::Unavailable(message),
            JobError::Worker { message, .. } => SpeechError::Model(message),
            JobError::Transport(m) => SpeechError::Io(m),
        }
    }
}

fn transport(e: impl std::fmt::Display) -> JobError {
    JobError::Transport(e.to_string())
}

/// Shared-memory segments of one job; removed on drop.
pub struct Segments {
    dir: PathBuf,
    names: Vec<String>,
}

impl Segments {
    fn new(dir: &Path) -> Self {
        Self { dir: dir.to_path_buf(), names: Vec::new() }
    }

    /// Create a segment of `bytes` (zero filled, or the given content) and return its protocol name.
    fn create(&mut self, content: &[u8], total: usize) -> Result<String, JobError> {
        let token = format!(
            "{:x}{:x}{:x}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.subsec_nanos()).unwrap_or(0)
        );
        let name = format!("cfa4-ai-{token}");
        let path = self.dir.join(&name);
        let mut data = content.to_vec();
        data.resize(total.max(content.len()), 0);
        write_private(&path, &data).map_err(transport)?;
        self.names.push(name.clone());
        Ok(format!("/{name}"))
    }

    fn read(&self, shm: &str, len: usize) -> Result<Vec<u8>, JobError> {
        let name = shm
            .strip_prefix('/')
            .filter(|n| self.names.iter().any(|m| m == n))
            .ok_or_else(|| JobError::Transport("the worker named a segment the host did not create".into()))?;
        let bytes = fs::read(self.dir.join(name)).map_err(transport)?;
        bytes.get(..len).map(<[u8]>::to_vec).ok_or_else(|| JobError::Transport("the worker's output is longer than its segment".into()))
    }
}

impl Drop for Segments {
    fn drop(&mut self) {
        for n in &self.names {
            let _ = fs::remove_file(self.dir.join(n));
        }
    }
}

fn write_private(path: &Path, data: &[u8]) -> std::io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut f = fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(path)?;
    f.write_all(data)
}

fn expect<R: BufRead>(r: &mut MessageReader<R>) -> Result<Message, JobError> {
    r.next_message().map_err(transport)?.ok_or_else(|| JobError::Transport("the worker closed the connection".into()))
}

fn worker_error(m: Message) -> JobError {
    match m {
        Message::Error(e) => JobError::Worker { code: e.code, message: e.message },
        other => JobError::Transport(format!("unexpected `{}` from the worker", other.kind())),
    }
}

/// `hello` then `load` of `implementation`; `id` is the last message id used (it is advanced).
fn handshake<R: BufRead, W: Write>(r: &mut MessageReader<R>, writer: &mut W, id: &mut u64, implementation: &str, models_dir: &Path) -> Result<(), JobError> {
    let mut next = || {
        *id += 1;
        *id
    };
    let host = format!("cfa4-engine {}", env!("CARGO_PKG_VERSION"));
    write_message(writer, &Message::Hello(Hello { id: next(), protocol: VersionRange { min: MIN_PROTOCOL_VERSION, max: PROTOCOL_VERSION }, host }))
        .map_err(transport)?;
    writer.flush().map_err(transport)?;
    match expect(r)? {
        Message::Caps(c) if c.impls.iter().any(|i| i == implementation) => {}
        Message::Caps(_) => return Err(JobError::Worker { code: ErrorCode::Unsupported, message: format!("the worker does not offer `{implementation}`") }),
        other => return Err(worker_error(other)),
    }
    let dir = models_dir.to_str().ok_or_else(|| JobError::Transport("the models directory is not valid UTF-8".into()))?;
    write_message(
        writer,
        &Message::Load(Load {
            id: next(),
            implementation: implementation.to_string(),
            device: Device::Cpu,
            precision: None,
            weights_dir: Some(dir.to_string()),
        }),
    )
    .map_err(transport)?;
    writer.flush().map_err(transport)?;
    match expect(r)? {
        Message::Loaded(_) => Ok(()),
        other => Err(worker_error(other)),
    }
}

/// Run one transcription: `hello`, `load`, `run`, `shutdown`.
///
/// `progress(fraction, stage)` returns `false` to stop; the caller then ends the worker process.
///
/// # Errors
/// [`JobError`]: cancelled, an `error` from the worker, or a transport failure.
#[allow(clippy::too_many_arguments)]
pub fn run_job<R: BufRead, W: Write>(
    reader: R,
    mut writer: W,
    shm_dir: &Path,
    implementation: &str,
    models_dir: &Path,
    audio: &[f32],
    opts: &Options,
    progress: &mut dyn FnMut(f32, &str) -> bool,
) -> Result<Transcript, JobError> {
    if audio.is_empty() || audio.len() > MAX_AUDIO_SAMPLES {
        return Err(JobError::Transport("the audio is empty or too long for the worker".into()));
    }
    let mut r = MessageReader::new(reader);
    let mut id = 0u64;
    handshake(&mut r, &mut writer, &mut id, implementation, models_dir)?;
    let mut next = || {
        id += 1;
        id
    };

    let mut segs = Segments::new(shm_dir);
    let bytes: Vec<u8> = audio.iter().flat_map(|s| s.to_le_bytes()).collect();
    let input = segs.create(&bytes, bytes.len())?;
    let output = segs.create(&[], usize::try_from(OUTPUT_BYTES).map_err(transport)?)?;
    let mut params = cfa4_ai_protocol::Params::new();
    if let Some(l) = &opts.language {
        params.insert("language".into(), l.clone().into());
    }
    params.insert("diarize".into(), opts.diarize.into());
    params.insert("max_speakers".into(), opts.max_speakers.clamp(1, 64).into());
    let inputs = BTreeMap::from([(
        "audio".to_string(),
        Buffer {
            shm: input,
            offset: 0,
            len: bytes.len() as u64,
            kind: BufferKind::Audio,
            width: None,
            height: None,
            stride: None,
            frames: None,
            format: Some(PixelFormat::PcmF32),
            color: None,
            premultiplied: None,
        },
    )]);
    let outputs = BTreeMap::from([(
        "transcript".to_string(),
        Buffer {
            shm: output,
            offset: 0,
            len: OUTPUT_BYTES,
            kind: BufferKind::Json,
            width: None,
            height: None,
            stride: None,
            frames: None,
            format: Some(PixelFormat::Utf8Json),
            color: None,
            premultiplied: None,
        },
    )]);
    let run_id = next();
    write_message(
        &mut writer,
        &Message::Run(Run {
            id: run_id,
            job: "transcribe".into(),
            implementation: implementation.to_string(),
            device: Device::Cpu,
            inputs,
            outputs,
            params,
            tier: Tier::Standard,
            seed: None,
            range: None,
            chunk: None,
        }),
    )
    .map_err(transport)?;
    writer.flush().map_err(transport)?;

    let result = loop {
        match expect(&mut r)? {
            Message::Progress(p) => {
                let f = if p.total == 0 { 0.0 } else { (p.done as f32 / p.total as f32).clamp(0.0, 1.0) };
                if !progress(f, p.stage.as_deref().unwrap_or("")) {
                    return Err(JobError::Cancelled);
                }
            }
            Message::Result(res) => break res,
            other => return Err(worker_error(other)),
        }
    };
    let out = result.outputs.get("transcript").ok_or_else(|| JobError::Transport("the worker returned no transcript".into()))?;
    let len = usize::try_from(out.len).map_err(transport)?;
    if out.len > OUTPUT_BYTES {
        return Err(JobError::Transport("the transcript is larger than the output buffer".into()));
    }
    let json = segs.read(&out.shm, len)?;
    let _ = write_message(&mut writer, &Message::Shutdown(cfa4_ai_protocol::Shutdown { id: next() }));
    let _ = writer.flush();
    serde_json::from_slice::<Transcript>(&json).map_err(|e| JobError::Transport(format!("the worker's transcript is not valid: {e}")))
}

/// The Silero VAD model id of the speech worker (`impl` id).
pub const VAD_IMPL: &str = "silero-vad";

/// What the worker's `silero-vad` job returns: the model's own windows, not yet silence regions
/// (the host turns `voiced` into regions with its own parameters, exactly as the in-process
/// detector does).
#[derive(Clone, Debug, PartialEq)]
pub struct VadResult {
    /// Samples per window (Silero: 512, 32 ms at 16 kHz).
    pub window_samples: usize,
    /// Speech probability of every window.
    pub probabilities: Vec<f32>,
    /// The hysteresis flag of every window (true: speech).
    pub voiced: Vec<bool>,
}

#[derive(serde::Deserialize)]
struct VadWire {
    window_samples: usize,
    sample_rate: u32,
    probabilities: Vec<f32>,
    voiced: Vec<bool>,
}

/// Run one voice-activity detection (`silero-vad`): `hello`, `load`, `run`, `shutdown`.
///
/// `audio` is mono 16 kHz. `cancelled()` is asked before the run is sent and once the answer is
/// back; the worker offers no cancel while it runs.
///
/// # Errors
/// [`JobError`]: cancelled, an `error` from the worker (a missing model is `ModelMissing`), or a
/// transport failure.
pub fn run_vad_job<R: BufRead, W: Write>(
    reader: R,
    mut writer: W,
    shm_dir: &Path,
    models_dir: &Path,
    audio: &[f32],
    cancelled: &dyn Fn() -> bool,
) -> Result<VadResult, JobError> {
    if audio.is_empty() || audio.len() > MAX_AUDIO_SAMPLES {
        return Err(JobError::Transport("the audio is empty or too long for the worker".into()));
    }
    let mut r = MessageReader::new(reader);
    let mut id = 0u64;
    handshake(&mut r, &mut writer, &mut id, VAD_IMPL, models_dir)?;
    if cancelled() {
        return Err(JobError::Cancelled);
    }
    let mut segs = Segments::new(shm_dir);
    let bytes: Vec<u8> = audio.iter().flat_map(|s| s.to_le_bytes()).collect();
    let input = segs.create(&bytes, bytes.len())?;
    // probabilities and flags as JSON text: bounded by the audio length (one window per 512 samples)
    let out_len = (audio.len() / 512 + 1).saturating_mul(48).saturating_add(4096).max(1 << 16);
    let output = segs.create(&[], out_len)?;
    let buffer = |shm: String, len: usize, kind: BufferKind, format: PixelFormat| Buffer {
        shm,
        offset: 0,
        len: len as u64,
        kind,
        width: None,
        height: None,
        stride: None,
        frames: None,
        format: Some(format),
        color: None,
        premultiplied: None,
    };
    let inputs = BTreeMap::from([("audio".to_string(), buffer(input, bytes.len(), BufferKind::Audio, PixelFormat::PcmF32))]);
    let outputs = BTreeMap::from([("vad".to_string(), buffer(output, out_len, BufferKind::Json, PixelFormat::Utf8Json))]);
    id += 1;
    let run_id = id;
    write_message(
        &mut writer,
        &Message::Run(Run {
            id: run_id,
            job: "vad".into(),
            implementation: VAD_IMPL.to_string(),
            device: Device::Cpu,
            inputs,
            outputs,
            params: cfa4_ai_protocol::Params::new(),
            tier: Tier::Standard,
            seed: None,
            range: None,
            chunk: None,
        }),
    )
    .map_err(transport)?;
    writer.flush().map_err(transport)?;
    let result = loop {
        match expect(&mut r)? {
            Message::Progress(_) => {}
            Message::Result(res) => break res,
            other => return Err(worker_error(other)),
        }
    };
    if cancelled() {
        return Err(JobError::Cancelled);
    }
    let out = result.outputs.get("vad").ok_or_else(|| JobError::Transport("the worker returned no `vad` output".into()))?;
    let len = usize::try_from(out.len).map_err(transport)?;
    if len > out_len {
        return Err(JobError::Transport("the worker's output is larger than its buffer".into()));
    }
    let json = segs.read(&out.shm, len)?;
    id += 1;
    let _ = write_message(&mut writer, &Message::Shutdown(cfa4_ai_protocol::Shutdown { id }));
    let _ = writer.flush();
    let w: VadWire = serde_json::from_slice(&json).map_err(|e| JobError::Transport(format!("the worker's VAD answer is not valid: {e}")))?;
    if w.sample_rate != 16_000 || w.window_samples == 0 || w.voiced.len() != w.probabilities.len() {
        return Err(JobError::Transport("the worker's VAD answer is inconsistent".into()));
    }
    Ok(VadResult { window_samples: w.window_samples, probabilities: w.probabilities, voiced: w.voiced })
}
