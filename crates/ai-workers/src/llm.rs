//! Host side of text generation: a session with the CFA4 LLM worker (`cfa4-llm-worker`, from the
//! CFA4-AI_modules repository; CFA4-DEV-OPENSET-LLM-002, H6).
//!
//! An [`LlmSession`] keeps the model loaded between requests; dropping it ends the worker, which
//! ends its engine. Text arrives piece by piece through `partial` messages (protocol 5). Prompts and
//! answers are never logged here.

use std::collections::BTreeMap;
use std::io::{BufReader, BufWriter, Write};
use std::net::Shutdown as SocketShutdown;
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use cfa4_ai_protocol::{
    Buffer, BufferKind, Cancel, Device, ErrorCode, ErrorMessage, Hello, Load, Message, MessageReader, PROTOCOL_VERSION, PartialChannel, PixelFormat, Run,
    Shutdown, Tier, VersionRange, write_message,
};
use serde_json::{Value, json};

use crate::client::Segments;
use crate::process::{WorkerProcess, spawn_worker};

/// The worker's only `impl` id.
pub const LLM_IMPL: &str = "llm-llamacpp";
/// The protocol version that added streamed text.
const STREAM_PROTOCOL: u32 = 5;
/// Largest prompt sent (bytes of JSON); the worker's own limit.
const MAX_PROMPT_BYTES: usize = 8 << 20;
/// Room for the answer and the thinking text the worker writes back.
const OUTPUT_BYTES: usize = 8 << 20;
/// How often the watcher looks at the cancel flag.
const POLL: Duration = Duration::from_millis(50);
/// How long the worker has to answer a cancel before the connection is closed.
const CANCEL_GRACE: Duration = Duration::from_secs(10);
/// How much longer than its own time limit the worker is given.
const TIMEOUT_MARGIN: Duration = Duration::from_secs(30);

/// Who wrote a message of the conversation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    System,
    User,
    Assistant,
}

impl Role {
    fn as_str(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::User => "user",
            Self::Assistant => "assistant",
        }
    }
}

/// One message of the conversation.
#[derive(Clone, PartialEq, Eq)]
pub struct ChatMessage {
    pub role: Role,
    pub content: String,
}

/// Settings of one request.
#[derive(Debug, Clone, PartialEq)]
pub struct GenerateOptions {
    /// 1..=262144.
    pub max_tokens: u32,
    /// 0..=2.
    pub temperature: f64,
    /// The model's thinking mode; `None` leaves the model's default.
    pub thinking: Option<bool>,
    pub seed: Option<u64>,
    /// Longest the worker may work on the answer.
    pub timeout: Duration,
}

impl Default for GenerateOptions {
    fn default() -> Self {
        Self { max_tokens: 1024, temperature: 0.0, thinking: None, seed: None, timeout: Duration::from_secs(3600) }
    }
}

/// A piece of streamed text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LlmEvent<'a> {
    Answer(&'a str),
    Reasoning(&'a str),
}

/// A finished answer.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct LlmAnswer {
    pub text: String,
    pub reasoning: String,
    pub finish_reason: String,
    pub prompt_tokens: Option<u64>,
    pub completion_tokens: Option<u64>,
}

/// Why loading or generating failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlmError {
    Cancelled,
    /// No model in the given folder.
    ModelMissing(String),
    /// The machine or the installed programs cannot do this.
    Unsupported(String),
    Oom(String),
    /// The engine or the worker died.
    Crash(String),
    Timeout,
    InvalidInput(String),
    /// Any other failure reported by the worker.
    Model(String),
    /// Framing, transport or shared-memory failure, or an unexpected message.
    Transport(String),
}

impl LlmError {
    /// A short code for logs and command results.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::ModelMissing(_) => "model_missing",
            Self::Unsupported(_) => "unsupported",
            Self::Oom(_) => "oom",
            Self::Crash(_) => "crash",
            Self::Timeout => "timeout",
            Self::InvalidInput(_) => "invalid_input",
            Self::Model(_) => "model_error",
            Self::Transport(_) => "transport",
        }
    }
}

impl std::fmt::Display for LlmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Cancelled => write!(f, "cancelled"),
            Self::Timeout => write!(f, "the language model did not answer in time"),
            Self::ModelMissing(m) => write!(f, "no language model: {m}"),
            Self::Unsupported(m) | Self::InvalidInput(m) | Self::Model(m) => write!(f, "{m}"),
            Self::Oom(m) => write!(f, "out of memory: {m}"),
            Self::Crash(m) => write!(f, "the language engine stopped: {m}"),
            Self::Transport(m) => write!(f, "language worker: {m}"),
        }
    }
}

impl std::error::Error for LlmError {}

fn transport(e: impl std::fmt::Display) -> LlmError {
    LlmError::Transport(e.to_string())
}

fn worker_error(e: ErrorMessage) -> LlmError {
    if e.subcode.as_deref() == Some("timeout") {
        return LlmError::Timeout;
    }
    match e.code {
        ErrorCode::Cancelled => LlmError::Cancelled,
        ErrorCode::ModelMissing => LlmError::ModelMissing(e.message),
        ErrorCode::Unsupported => LlmError::Unsupported(e.message),
        ErrorCode::Oom => LlmError::Oom(e.message),
        ErrorCode::Crash => LlmError::Crash(e.message),
        ErrorCode::InvalidInput => LlmError::InvalidInput(e.message),
        _ => LlmError::Model(e.message),
    }
}

/// How to start the worker.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LlmConfig {
    /// `cfa4-llm-worker`.
    pub worker: PathBuf,
    /// The engine program (`llama-server`) the worker runs confined.
    pub engine: PathBuf,
    /// The model's own folder, holding one `*.gguf` file.
    pub model_dir: PathBuf,
    /// CPU threads of the reservation.
    pub threads: u32,
    /// Context window in tokens.
    pub context: u32,
}

/// What the watcher may do to the connection while the session waits for the worker.
struct Control {
    writer: Mutex<BufWriter<UnixStream>>,
    stream: UnixStream,
}

impl Control {
    fn send(&self, m: &Message) -> Result<(), LlmError> {
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        write_message(&mut *w, m).map_err(transport)?;
        w.flush().map_err(transport)
    }

    fn close(&self) {
        let _ = self.stream.shutdown(SocketShutdown::Both);
    }

    /// Runs `work` while a second thread watches `cancel` and `deadline`: it first calls
    /// `on_stop`, and closes the connection if the worker has not answered after the grace time.
    fn watched<T>(&self, cancel: &AtomicBool, deadline: Instant, on_stop: impl Fn() + Send + Sync, work: impl FnOnce() -> T) -> (T, Option<LlmError>) {
        let done = AtomicBool::new(false);
        let stopped = Mutex::new(None);
        let result = std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut asked: Option<Instant> = None;
                while !done.load(Ordering::Acquire) {
                    match asked {
                        None => {
                            let why = if cancel.load(Ordering::Relaxed) {
                                Some(LlmError::Cancelled)
                            } else {
                                (Instant::now() >= deadline).then_some(LlmError::Timeout)
                            };
                            if let Some(why) = why {
                                *stopped.lock().unwrap_or_else(|e| e.into_inner()) = Some(why);
                                on_stop();
                                asked = Some(Instant::now());
                            }
                        }
                        Some(at) if at.elapsed() >= CANCEL_GRACE => {
                            self.close();
                            return;
                        }
                        Some(_) => {}
                    }
                    std::thread::park_timeout(POLL);
                }
            });
            // Set even if `work` panics, so that the scope can end.
            struct Done<'a>(&'a AtomicBool);
            impl Drop for Done<'_> {
                fn drop(&mut self) {
                    self.0.store(true, Ordering::Release);
                }
            }
            let _done = Done(&done);
            work()
        });
        (result, stopped.into_inner().unwrap_or_else(|e| e.into_inner()))
    }
}

/// A running worker with a loaded model.
pub struct LlmSession {
    control: Control,
    reader: MessageReader<BufReader<UnixStream>>,
    next_id: u64,
    shm_dir: PathBuf,
    /// The connection is no longer usable.
    broken: bool,
    /// Ends the worker process when dropped (none for a given connection).
    process: Option<WorkerProcess>,
}

impl LlmSession {
    /// Starts the worker and loads the model. `cancel` stops the loading.
    ///
    /// # Errors
    /// See [`LlmError`].
    pub fn start(config: &LlmConfig, cancel: &AtomicBool, load_timeout: Duration) -> Result<Self, LlmError> {
        let envs = [
            ("CFA4_LLAMA_SERVER", config.engine.clone().into_os_string()),
            ("CFA4_LLM_THREADS", config.threads.max(1).to_string().into()),
            ("CFA4_LLM_CONTEXT", config.context.to_string().into()),
            ("CFA4_LLM_LOAD_TIMEOUT_S", load_timeout.as_secs().max(1).to_string().into()),
        ];
        let (process, stream) = spawn_worker(&config.worker, &envs).map_err(LlmError::Unsupported)?;
        let mut session = Self::connect(stream, Path::new("/dev/shm"), &config.model_dir, cancel, load_timeout)?;
        session.process = Some(process);
        Ok(session)
    }

    /// The same over a connection that already exists (tests).
    ///
    /// # Errors
    /// See [`LlmError`].
    pub fn connect(stream: UnixStream, shm_dir: &Path, model_dir: &Path, cancel: &AtomicBool, load_timeout: Duration) -> Result<Self, LlmError> {
        let dir = model_dir.to_str().ok_or_else(|| LlmError::InvalidInput("the model folder is not valid UTF-8".into()))?;
        let reader = MessageReader::new(BufReader::new(stream.try_clone().map_err(transport)?));
        let writer = Mutex::new(BufWriter::new(stream.try_clone().map_err(transport)?));
        let mut s = Self { control: Control { writer, stream }, reader, next_id: 0, shm_dir: shm_dir.to_path_buf(), broken: false, process: None };
        let deadline = Instant::now() + load_timeout.saturating_add(TIMEOUT_MARGIN);
        let id = s.id();
        let load_id = s.id();
        let Self { control, reader, .. } = &mut s;
        // A load cannot be cancelled by message: closing the connection makes the worker stop.
        let (loaded, stopped) = control.watched(
            cancel,
            deadline,
            || control.close(),
            || {
                let host = format!("cfa4-engine {}", env!("CARGO_PKG_VERSION"));
                control.send(&Message::Hello(Hello { id, protocol: VersionRange { min: STREAM_PROTOCOL, max: PROTOCOL_VERSION }, host }))?;
                match expect(reader)? {
                    Message::Caps(c) if c.impls.iter().any(|i| i == LLM_IMPL) => {}
                    Message::Caps(_) => return Err(LlmError::Unsupported(format!("the worker does not offer `{LLM_IMPL}`"))),
                    Message::Error(e) => return Err(worker_error(e)),
                    other => return Err(unexpected(&other)),
                }
                control.send(&Message::Load(Load {
                    id: load_id,
                    implementation: LLM_IMPL.into(),
                    device: Device::Cpu,
                    precision: None,
                    weights_dir: Some(dir.into()),
                }))?;
                match expect(reader)? {
                    Message::Loaded(_) => Ok(()),
                    Message::Error(e) => Err(worker_error(e)),
                    other => Err(unexpected(&other)),
                }
            },
        );
        match stopped {
            Some(why) => Err(why),
            None => loaded.map(|()| s),
        }
    }

    fn id(&mut self) -> u64 {
        self.next_id = self.next_id.saturating_add(1);
        self.next_id
    }

    /// Whether the session can take another request.
    pub fn is_usable(&self) -> bool {
        !self.broken
    }

    /// Generates one answer. `on_event` receives the text as it arrives; setting `cancel` stops it.
    /// After a transport failure, a crash or an out-of-memory error the session is not usable.
    ///
    /// # Errors
    /// See [`LlmError`].
    pub fn generate(
        &mut self,
        messages: &[ChatMessage],
        opts: &GenerateOptions,
        cancel: &AtomicBool,
        on_event: &mut dyn FnMut(LlmEvent<'_>),
    ) -> Result<LlmAnswer, LlmError> {
        if self.broken {
            return Err(LlmError::Transport("the session has ended".into()));
        }
        if cancel.load(Ordering::Relaxed) {
            return Err(LlmError::Cancelled);
        }
        let list: Vec<Value> = messages.iter().map(|m| json!({"role": m.role.as_str(), "content": m.content})).collect();
        let prompt = serde_json::to_vec(&json!({ "messages": list })).map_err(transport)?;
        if messages.is_empty() || prompt.len() > MAX_PROMPT_BYTES {
            return Err(LlmError::InvalidInput("the prompt is empty or longer than 8 MiB".into()));
        }
        let mut segs = Segments::new(&self.shm_dir);
        let input = segs.create(&prompt, prompt.len()).map_err(transport_job)?;
        let output = segs.create(&[], OUTPUT_BYTES).map_err(transport_job)?;
        let timeout_s = opts.timeout.as_secs().clamp(1, 86_400);
        let mut params = cfa4_ai_protocol::Params::new();
        params.insert("max_tokens".into(), opts.max_tokens.clamp(1, 262_144).into());
        params.insert("temperature".into(), opts.temperature.clamp(0.0, 2.0).into());
        params.insert("timeout_s".into(), timeout_s.into());
        if let Some(t) = opts.thinking {
            params.insert("thinking".into(), t.into());
        }
        let run_id = self.id();
        let cancel_id = self.id();
        let job = format!("llm-{run_id}");
        let run = Message::Run(Run {
            id: run_id,
            job: job.clone(),
            implementation: LLM_IMPL.into(),
            device: Device::Cpu,
            inputs: BTreeMap::from([("prompt".to_string(), buffer(input, prompt.len()))]),
            outputs: BTreeMap::from([("text".to_string(), buffer(output, OUTPUT_BYTES))]),
            params,
            tier: Tier::Standard,
            seed: opts.seed,
            range: None,
            chunk: None,
            sequence: None,
        });
        let deadline = Instant::now() + Duration::from_secs(timeout_s) + TIMEOUT_MARGIN;
        let Self { control, reader, .. } = self;
        let stop = || {
            let _ = control.send(&Message::Cancel(Cancel { id: cancel_id, job: job.clone() }));
        };
        let (outcome, stopped) = control.watched(cancel, deadline, stop, || {
            control.send(&run)?;
            loop {
                match expect(reader)? {
                    Message::Partial(p) if p.job == job => on_event(match p.channel {
                        Some(PartialChannel::Reasoning) => LlmEvent::Reasoning(&p.text),
                        _ => LlmEvent::Answer(&p.text),
                    }),
                    Message::Progress(_) => {}
                    Message::Result(r) if r.reply_to == run_id => return Ok(Ok(r)),
                    Message::Error(e) if e.reply_to == Some(run_id) => return Ok(Err(worker_error(e))),
                    other => return Err(unexpected(&other)),
                }
            }
        });
        // An `Err` out here means the conversation itself failed; an inner one is the job's answer.
        let result = match outcome {
            Ok(Ok(r)) => r,
            Ok(Err(e)) => {
                self.broken = matches!(e, LlmError::Oom(_) | LlmError::Crash(_));
                return Err(stopped.unwrap_or(e));
            }
            Err(e) => {
                self.broken = true;
                return Err(stopped.unwrap_or(e));
            }
        };
        if let Some(why) = stopped {
            return Err(why);
        }
        let out = result.outputs.get("text").ok_or_else(|| LlmError::Transport("the worker returned no text".into()))?;
        let len = usize::try_from(out.len).map_err(transport)?;
        if len > OUTPUT_BYTES {
            return Err(LlmError::Transport("the answer is larger than the output buffer".into()));
        }
        let bytes = segs.read(&out.shm, len).map_err(transport_job)?;
        let v: Value = serde_json::from_slice(&bytes).map_err(|e| LlmError::Transport(format!("the worker's answer is not valid: {e}")))?;
        let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
        let tokens = |k: &str| v.get("usage").and_then(|u| u.get(k)).and_then(Value::as_u64);
        Ok(LlmAnswer {
            text: text("text"),
            reasoning: text("reasoning"),
            finish_reason: text("finish_reason"),
            prompt_tokens: tokens("prompt_tokens"),
            completion_tokens: tokens("completion_tokens"),
        })
    }
}

impl Drop for LlmSession {
    fn drop(&mut self) {
        if !self.broken {
            let id = self.id();
            let _ = self.control.send(&Message::Shutdown(Shutdown { id }));
        }
        self.control.close();
        // The worker ends its engine before it exits; give it the time to do so.
        if let Some(p) = self.process.take() {
            p.wait_then_kill(CANCEL_GRACE);
        }
    }
}

fn expect(r: &mut MessageReader<BufReader<UnixStream>>) -> Result<Message, LlmError> {
    r.next_message().map_err(transport)?.ok_or_else(|| LlmError::Crash("the worker closed the connection".into()))
}

fn unexpected(m: &Message) -> LlmError {
    LlmError::Transport(format!("unexpected `{}` from the worker", m.kind()))
}

fn transport_job(e: crate::JobError) -> LlmError {
    LlmError::Transport(format!("{e:?}"))
}

fn buffer(shm: String, len: usize) -> Buffer {
    Buffer {
        shm,
        offset: 0,
        len: len as u64,
        kind: BufferKind::Json,
        width: None,
        height: None,
        stride: None,
        frames: None,
        format: Some(PixelFormat::Utf8Json),
        color: None,
        premultiplied: None,
    }
}
