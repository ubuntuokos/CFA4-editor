//! The local API for other programs on this computer (CFA4-DEV-OPENSET-LLM-002 H16, chapter 13A):
//! an OpenAI-compatible chat endpoint on 127.0.0.1 in front of the model that is already loaded.
//! It is closed unless the user opens it in the GUI (`aiRuntime.api.enable`, `human_only`), keyed
//! with a new random key on every opening and only lives while the GUI pumps it
//! (`aiRuntime.api.pump`). It runs no command and reads no project data or file. Neither the
//! prompt, the answer nor the key is logged, journalled or written to disk.

use std::{
    io::Write,
    net::{SocketAddr, TcpListener, TcpStream},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering},
        mpsc::{Receiver, RecvTimeoutError, Sender, channel},
    },
    time::{Duration, Instant},
};

use cfa4_tasks::manager::Class;
use serde_json::{Value, json};

use crate::ai_api_http::{Chat, IO_TIMEOUT, MODEL, Refusal, Route, check, error_body, parse_chat, read_body, read_head, refusal, write_json};
use crate::ai_runtime::{call_service, coded, new_token, service_alive};
use crate::ai_runtime_infer as infer;
use crate::commands::str_p;
use crate::{Result, Session};

const MAX_CONNECTIONS: usize = 4;
/// Longest life of one request.
const DEADLINE: Duration = Duration::from_secs(600);
/// A request is refused when the editor has not pumped the API for this long before starting it.
const STALE: Duration = Duration::from_secs(5);
const CHALLENGE_LIFE: Duration = Duration::from_secs(60);
const TICK: Duration = Duration::from_millis(100);

const UNAVAILABLE: Refusal = refusal(503, "unavailable", "CFA4 cannot take the request now");
const PREEMPTED: Refusal = refusal(503, "preempted", "the user of CFA4 needed the model");
const CANCELLED: Refusal = refusal(503, "cancelled", "the request was cancelled in CFA4");
const FAILED: Refusal = refusal(503, "generation_failed", "the local model could not answer");

/// The model loaded through `aiRuntime.load` and the devices it sits on.
#[derive(Clone, PartialEq, Eq)]
struct Loaded {
    model_id: String,
    devices: Vec<String>,
}

/// What the editor tells the waiting connection.
enum Event {
    Started,
    Delta(String),
    Done { length: bool, usage: Option<(u64, u64)> },
    Error(Refusal),
}

struct Pending {
    chat: Chat,
    events: Sender<Event>,
    cancel: Arc<AtomicBool>,
}

struct Active {
    id: String,
    after: u64,
    events: Sender<Event>,
    cancel: Arc<AtomicBool>,
    started: bool,
}

/// Shared by the listener, the connections and the editor.
struct Shared {
    key: String,
    port: u16,
    closed: AtomicBool,
    connections: AtomicUsize,
    /// One external generation at a time.
    busy: AtomicBool,
    requests: AtomicU64,
    mailbox: Mutex<Option<Pending>>,
    pumped: Mutex<Instant>,
    /// Lines for the editor's log: route, status, tokens, time. Never content.
    log: Mutex<Vec<String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Server {
    shared: Arc<Shared>,
    project: String,
    active: Option<Active>,
}

impl Drop for Server {
    fn drop(&mut self) {
        self.shared.closed.store(true, Ordering::SeqCst);
    }
}

struct Challenge {
    value: String,
    project: String,
    model: Loaded,
    at: Instant,
}

/// The session's side of the local API.
#[derive(Default)]
pub struct AiApi {
    loaded: Option<Loaded>,
    challenge: Option<Challenge>,
    server: Option<Server>,
}

/// `aiRuntime.load` succeeded: remember what is loaded. The API is closed, the user opens it for a
/// model they see.
pub(crate) fn loaded(s: &mut Session, model_id: &str, status: &Value) {
    close(s);
    let devices = status["resident_devices"].as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    s.ai_api.loaded = Some(Loaded { model_id: model_id.to_owned(), devices });
}

/// The model is gone (`unload`, `stop`).
pub(crate) fn unloaded(s: &mut Session) {
    close(s);
    s.ai_api.loaded = None;
}

/// Ends the running external generation, telling its client why.
fn end_active(s: &mut Session, why: Refusal) {
    let Some(a) = s.ai_api.server.as_mut().and_then(|v| v.active.take()) else { return };
    infer::abort(s, &a.id);
    let _ = a.events.send(Event::Error(why));
}

/// The user's own generation comes first (13A.6).
pub(crate) fn preempt(s: &mut Session) {
    end_active(s, PREEMPTED);
}

/// Closes the listener and cancels the running external request.
fn close(s: &mut Session) {
    end_active(s, CANCELLED);
    s.ai_api.challenge = None;
    if s.ai_api.server.take().is_some() {
        s.log.push(crate::panels::Level::Info, "aiRuntime.api", "the local API is closed".to_owned());
    }
}

/// The measured machine (13A.8): a GPU-loaded model, and NVIDIA cards only; the CPU is too slow
/// for a long request and AMD and Intel cards have not been measured.
fn allowed(model: &Loaded, report: &Value) -> Result<()> {
    if model.devices.is_empty() || !model.devices.iter().all(|d| d.starts_with("gpu")) {
        return Err(coded("API_NEEDS_GPU", "the local API needs the model loaded on a GPU: on the CPU a long request takes too long"));
    }
    let vendors: Vec<&str> = report["inventory"]["devices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d["kind"].as_str() == Some("gpu"))
        .filter_map(|d| d["vendor"].as_str())
        .filter(|v| *v != "software")
        .collect();
    if vendors.is_empty() || vendors.iter().any(|v| *v != "nvidia") {
        return Err(coded("API_GPU_UNMEASURED", "the local API is not yet offered with this graphics card: it has not been measured"));
    }
    Ok(())
}

fn status_json(s: &Session) -> Value {
    match &s.ai_api.server {
        Some(v) => json!({
            "state": "open",
            "address": format!("http://127.0.0.1:{}/v1", v.shared.port),
            "requests": v.shared.requests.load(Ordering::SeqCst),
            "running": v.active.is_some(),
        }),
        None => json!({"state": "closed"}),
    }
}

/// `human_only`: the first call returns a one-time `challenge`, the second (with it) opens the
/// API and returns the new key, which is shown to nobody else.
pub(crate) fn enable(s: &mut Session, p: &Value) -> Result<Value> {
    let model = s.ai_api.loaded.clone().ok_or_else(|| coded("MODEL_NOT_LOADED", "load the local language model first"))?;
    if !service_alive() {
        return Err(coded("NOT_RUNNING", "the local inference runtime is not running (aiRuntime.start first)"));
    }
    let report = call_service("POST", "/v1/hardware", Some(&json!({"cards": s.prefs.hardware.ai_gpus})), IO_TIMEOUT)?;
    allowed(&model, &report)?;
    let project = s.project.project_uuid.clone();
    let Some(given) = str_p(p, "challenge") else {
        let value = new_token()?;
        s.ai_api.challenge = Some(Challenge { value: value.clone(), project, model, at: Instant::now() });
        return Ok(json!({"challenge": value}));
    };
    let valid = s.ai_api.challenge.take().is_some_and(|c| c.value == given && c.project == project && c.model == model && c.at.elapsed() < CHALLENGE_LIFE);
    if !valid {
        return Err(coded("API_CONFIRM", "the confirmation expired; switch the API on again"));
    }
    close(s);
    let key = new_token()?;
    let server = listen(key.clone(), project).map_err(|e| coded("API_LISTEN", format!("the local API could not be opened: {e}")))?;
    let port = server.shared.port;
    s.ai_api.server = Some(server);
    s.log.push(crate::panels::Level::Info, "aiRuntime.api", format!("the local API is open on 127.0.0.1:{port}"));
    let mut out = status_json(s);
    out["apiKey"] = json!(key);
    Ok(out)
}

pub(crate) fn disable(s: &mut Session, _: &Value) -> Result<Value> {
    close(s);
    Ok(json!({"state": "closed"}))
}

pub(crate) fn status(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(status_json(s))
}

fn request_json(s: &Session, chat: &Chat, model_id: &str) -> Value {
    let messages: Vec<Value> = chat.messages.iter().map(|(role, content)| json!({"role": role, "content": content})).collect();
    json!({
        "job_id": "",
        "model_id": model_id,
        "task": "ChatCompletion",
        "input": {"Chat": {"messages": messages}},
        "options": {"max_output_tokens": chat.max_tokens, "temperature": chat.temperature, "top_p": null, "seed": null,
                    "stop_sequences": [], "stream": true, "structured_output_schema": null},
        "device_preference": "Auto",
        "resource_policy": "Background",
        "deadline_ms": u64::try_from(DEADLINE.as_millis()).unwrap_or(u64::MAX),
        "trace_id": format!("local-api-{}", s.ai_api.server.as_ref().map_or(0, |v| v.shared.requests.load(Ordering::SeqCst))),
    })
}

/// One step of the running generation; `false` when it is over.
fn advance(s: &mut Session, a: &mut Active) -> bool {
    if a.cancel.load(Ordering::SeqCst) || !infer::is_open(s, &a.id) {
        infer::abort(s, &a.id);
        let _ = a.events.send(Event::Error(CANCELLED));
        return false;
    }
    let reply = match infer::step(s, &a.id, a.after) {
        Ok(r) => r,
        Err(_) => {
            let _ = a.events.send(Event::Error(FAILED));
            return false;
        }
    };
    if reply["state"].as_str() == Some("waiting") {
        return true;
    }
    if !a.started {
        a.started = true;
        let _ = a.events.send(Event::Started);
    }
    a.after = reply["next"].as_u64().unwrap_or(a.after);
    let (mut length, mut usage) = (false, None);
    for c in reply["chunks"].as_array().into_iter().flatten() {
        if let Some(t) = c["Text"]["delta"].as_str() {
            let _ = a.events.send(Event::Delta(t.to_owned()));
        }
        let end = &c["Final"];
        if !end.is_null() {
            length = end["finish_reason"].as_str() == Some("LengthLimit");
            usage = end["usage"]["input_tokens"].as_u64().zip(end["usage"]["output_tokens"].as_u64());
        }
    }
    if reply["done"].as_bool() != Some(true) {
        return true;
    }
    let _ = a.events.send(if reply["error"].is_null() { Event::Done { length, usage } } else { Event::Error(FAILED) });
    false
}

/// Called by the GUI's timer while the API is open: starts the waiting request and moves the
/// running one forward.
pub(crate) fn pump(s: &mut Session, _: &Value) -> Result<Value> {
    let Some(v) = s.ai_api.server.as_ref() else { return Ok(status_json(s)) };
    let shared = v.shared.clone();
    if v.project != s.project.project_uuid || !service_alive() {
        close(s);
        return Ok(status_json(s));
    }
    *lock(&shared.pumped) = Instant::now();
    for line in std::mem::take(&mut *lock(&shared.log)) {
        s.log.push(crate::panels::Level::Info, "aiRuntime.api", line);
    }
    if s.ai_api.server.as_ref().is_some_and(|v| v.active.is_none()) {
        let pending = lock(&shared.mailbox).take();
        if let (Some(p), Some(model)) = (pending, s.ai_api.loaded.clone())
            && !p.cancel.load(Ordering::SeqCst)
        {
            let request = request_json(s, &p.chat, &model.model_id);
            match infer::submit(s, request, Class::Background, "AI generation (local API)", true) {
                Ok(id) => {
                    if let Some(v) = s.ai_api.server.as_mut() {
                        v.active = Some(Active { id, after: 0, events: p.events, cancel: p.cancel, started: false });
                    }
                }
                Err(_) => {
                    let _ = p.events.send(Event::Error(UNAVAILABLE));
                }
            }
        }
    }
    if let Some(mut a) = s.ai_api.server.as_mut().and_then(|v| v.active.take())
        && advance(s, &mut a)
        && let Some(v) = s.ai_api.server.as_mut()
    {
        v.active = Some(a);
    }
    Ok(status_json(s))
}

fn listen(key: String, project: String) -> std::io::Result<Server> {
    let listener = TcpListener::bind(SocketAddr::from(([127, 0, 0, 1], 0)))?;
    listener.set_nonblocking(true)?;
    let shared = Arc::new(Shared {
        key,
        port: listener.local_addr()?.port(),
        closed: AtomicBool::new(false),
        connections: AtomicUsize::new(0),
        busy: AtomicBool::new(false),
        requests: AtomicU64::new(0),
        mailbox: Mutex::new(None),
        pumped: Mutex::new(Instant::now()),
        log: Mutex::new(Vec::new()),
    });
    let for_thread = shared.clone();
    std::thread::Builder::new().name("cfa4-local-api".into()).spawn(move || accept(&listener, &for_thread))?;
    Ok(Server { shared, project, active: None })
}

fn accept(listener: &TcpListener, shared: &Arc<Shared>) {
    while !shared.closed.load(Ordering::SeqCst) {
        let Ok((mut stream, _)) = listener.accept() else {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        if stream.set_nonblocking(false).is_err() || stream.set_read_timeout(Some(IO_TIMEOUT)).is_err() || stream.set_write_timeout(Some(IO_TIMEOUT)).is_err() {
            continue;
        }
        if shared.connections.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
            shared.connections.fetch_sub(1, Ordering::SeqCst);
            let _ = write_json(&mut stream, 503, &error_body(UNAVAILABLE));
            continue;
        }
        let one = shared.clone();
        let spawned = std::thread::Builder::new().name("cfa4-local-api-client".into()).spawn(move || {
            // a fault in one connection must not take anything else with it
            let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| serve(stream, &one)));
            one.connections.fetch_sub(1, Ordering::SeqCst);
        });
        if spawned.is_err() {
            shared.connections.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn note(shared: &Shared, line: String) {
    let mut log = lock(&shared.log);
    if log.len() < 100 {
        log.push(line);
    }
}

/// Frees the single generation slot, also after a fault.
struct Slot<'a>(&'a Shared);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        lock(&self.0.mailbox).take();
        self.0.busy.store(false, Ordering::SeqCst);
    }
}

fn serve(mut stream: TcpStream, shared: &Shared) {
    let deadline = Instant::now() + IO_TIMEOUT;
    let refuse = |stream: &mut TcpStream, route: &str, r: Refusal| {
        let _ = write_json(stream, r.status, &error_body(r));
        note(shared, format!("{route}: {} {}", r.status, r.code));
    };
    let accepted = read_head(&mut stream, deadline).and_then(|(head, rest)| check(&head, shared.port, &shared.key).map(|r| (r, rest)));
    match accepted {
        Err(r) => refuse(&mut stream, "request", r),
        Ok((Route::Models, _)) => {
            let _ = write_json(&mut stream, 200, &json!({"object": "list", "data": [{"id": MODEL, "object": "model", "owned_by": "cfa4"}]}));
            note(shared, "GET /v1/models: 200".to_owned());
        }
        Ok((Route::Chat(length), rest)) => match read_body(&mut stream, rest, length, deadline).and_then(|b| parse_chat(&b)) {
            Err(r) => refuse(&mut stream, "POST /v1/chat/completions", r),
            Ok(chat) => {
                if shared.busy.swap(true, Ordering::SeqCst) {
                    return refuse(&mut stream, "POST /v1/chat/completions", refusal(429, "busy", "another request is being answered"));
                }
                let _slot = Slot(shared);
                let (events, answers) = channel();
                let cancel = Arc::new(AtomicBool::new(false));
                let (streaming, started) = (chat.stream, Instant::now());
                shared.requests.fetch_add(1, Ordering::SeqCst);
                *lock(&shared.mailbox) = Some(Pending { chat, events, cancel: cancel.clone() });
                let (status, tokens) = answer(&mut stream, shared, &answers, streaming);
                // whatever ended the exchange, the generation has no reader any more
                cancel.store(true, Ordering::SeqCst);
                note(shared, format!("POST /v1/chat/completions: {status}, {tokens} tokens, {} ms", started.elapsed().as_millis()));
            }
        },
    }
}

/// Whether the client closed its side.
fn gone(stream: &TcpStream) -> bool {
    if stream.set_nonblocking(true).is_err() {
        return true;
    }
    let closed = match stream.peek(&mut [0u8; 1]) {
        Ok(n) => n == 0,
        Err(e) => e.kind() != std::io::ErrorKind::WouldBlock,
    };
    stream.set_nonblocking(false).is_err() || closed
}

fn event(stream: &mut TcpStream, data: &Value) -> std::io::Result<()> {
    write!(stream, "data: {data}\n\n")?;
    stream.flush()
}

/// Passes the editor's events to the client; returns the status and the output tokens for the log.
fn answer(stream: &mut TcpStream, shared: &Shared, answers: &Receiver<Event>, streaming: bool) -> (u16, u64) {
    let began = Instant::now();
    let id = format!("chatcmpl-{}", shared.requests.load(Ordering::SeqCst));
    let created = chrono::DateTime::<chrono::Utc>::from(std::time::SystemTime::now()).timestamp();
    let chunk = |delta: Value, finish: Value| json!({"id": id, "object": "chat.completion.chunk", "created": created, "model": MODEL, "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]});
    let (mut started, mut sent_head, mut text) = (false, false, String::new());
    let fail = |stream: &mut TcpStream, sent_head: bool, r: Refusal| {
        let _ = if sent_head { event(stream, &error_body(r)) } else { write_json(stream, r.status, &error_body(r)) };
        (r.status, 0)
    };
    loop {
        match answers.recv_timeout(TICK) {
            Ok(Event::Started) => started = true,
            Ok(Event::Delta(delta)) if streaming => {
                if !sent_head {
                    sent_head = true;
                    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n";
                    if stream.write_all(head.as_bytes()).is_err() || event(stream, &chunk(json!({"role": "assistant", "content": ""}), Value::Null)).is_err() {
                        return (499, 0);
                    }
                }
                if event(stream, &chunk(json!({"content": delta}), Value::Null)).is_err() {
                    return (499, 0);
                }
            }
            Ok(Event::Delta(delta)) => text.push_str(&delta),
            Ok(Event::Done { length, usage }) => {
                let finish = json!(if length { "length" } else { "stop" });
                if streaming {
                    if !sent_head {
                        let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n");
                    }
                    let _ = event(stream, &chunk(json!({}), finish)).and_then(|()| stream.write_all(b"data: [DONE]\n\n"));
                } else {
                    let mut body = json!({"id": id, "object": "chat.completion", "created": created, "model": MODEL,
                        "choices": [{"index": 0, "message": {"role": "assistant", "content": text}, "finish_reason": finish}]});
                    if let Some((input, output)) = usage {
                        body["usage"] = json!({"prompt_tokens": input, "completion_tokens": output, "total_tokens": input.saturating_add(output)});
                    }
                    let _ = write_json(stream, 200, &body);
                }
                return (200, usage.map_or(0, |u| u.1));
            }
            Ok(Event::Error(r)) => return fail(stream, sent_head, r),
            Err(RecvTimeoutError::Disconnected) => return fail(stream, sent_head, CANCELLED),
            Err(RecvTimeoutError::Timeout) => {}
        }
        if gone(stream) {
            return (499, 0);
        }
        let stale = !started && lock(&shared.pumped).elapsed() > STALE;
        if stale || shared.closed.load(Ordering::SeqCst) || began.elapsed() > DEADLINE {
            return fail(stream, sent_head, UNAVAILABLE);
        }
    }
}

#[cfg(test)]
#[path = "ai_api_tests.rs"]
pub(crate) mod tests;
