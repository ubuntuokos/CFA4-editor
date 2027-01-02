//! `aiRuntime.*` commands (MAGNITUDE-RUNTIME-ADOPTION-001 F6): the only way the editor (GUI, CLI,
//! control channel, MCP) reaches the local inference runtime. They start and stop the separate
//! `cfa4-ai-service` process (CFA4-AI_modules) and ask it for its status over loopback; the GUI
//! never speaks HTTP itself. Nothing is downloaded and nothing leaves this computer.
//!
//! The service is found only through `CFA4_AI_SERVICE` (the `cfa4-ai-service` binary); without it
//! the status is `notInstalled` and `aiRuntime.start` refuses. With `CFA4_MAGNITUDE_INSTALLATION`
//! (its `installation.json`) the service runs Magnitude; without it, the local language model of the
//! `cfa4-llm` package (CFA4-DEV-OPENSET-LLM-002, H6). Starting needs `confirmExpert: true`, the
//! user's yes to the expert-use warning. Experimental, not Verified.

use std::{
    ffi::OsString,
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use serde_json::{Value, json};

use crate::ai_runtime_infer::{cancel, close_all, infer, poll};
use crate::commands::{CommandSpec, always, bool_p};
use crate::{EngineError, Result, Session};

/// Pinned upstream revision handed to the service (`packaging/magnitude-version.env` there).
const UPSTREAM_REVISION: &str = "4df9fb680431bff13e954a5ccfa5dddc2f5b8a7c";
const READY_TIMEOUT: Duration = Duration::from_secs(30);
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);
/// Longest wait for one inference answer (`aiRuntime.infer` with `wait`).
pub(crate) const INFER_TIMEOUT: Duration = Duration::from_secs(600);
const MAX_REPLY_BYTES: u64 = 8 << 20;

struct Running {
    child: Child,
    /// Held open: closing it tells the service to stop.
    stdin: Option<ChildStdin>,
    addr: SocketAddr,
    token: String,
}

static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

fn other<T: std::fmt::Display>(m: T) -> EngineError {
    EngineError::Other(m.to_string())
}

/// A runtime error with a stable code: `AI_RUNTIME_<KIND>: <English text>`. The Qt GUI shows a
/// translated sentence chosen by the code (`python/cfa4_qt/ai_runtime_errors.py`, AC-16); the
/// English text stays for the diagnostics export, the CLI, the control channel and the MCP.
pub(crate) fn coded(kind: &str, message: impl std::fmt::Display) -> EngineError {
    other(format!("AI_RUNTIME_{kind}: {message}"))
}

/// The service's own error kind (`invalid_request`, `license_required`…) as a code suffix. The
/// service is a separate process, so anything but a short `[a-z_]` word is `UNKNOWN`.
fn kind_code(kind: Option<&str>) -> String {
    match kind {
        Some(k) if !k.is_empty() && k.len() <= 40 && k.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') => k.to_ascii_uppercase(),
        _ => "UNKNOWN".to_owned(),
    }
}

struct Paths {
    service: PathBuf,
    /// `None`: the service runs the local language model.
    installation: Option<PathBuf>,
}

fn paths() -> Option<Paths> {
    let service = PathBuf::from(std::env::var_os("CFA4_AI_SERVICE")?);
    let installation = std::env::var_os("CFA4_MAGNITUDE_INSTALLATION").map(PathBuf::from).filter(|p| p.is_file());
    service.is_file().then_some(Paths { service, installation })
}

fn service_args(paths: &Paths, data_dir: &std::path::Path) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec!["--data-dir".into(), data_dir.into()];
    if let Some(installation) = &paths.installation {
        args.extend(["--installation".into(), installation.into(), "--revision".into(), UPSTREAM_REVISION.into()]);
    }
    args
}

pub(crate) fn new_token() -> Result<String> {
    let mut b = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| other(format!("no random source for the service token: {e}")))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// One authenticated request on the loopback service: `(status, body)`.
fn request(addr: SocketAddr, method: &str, path: &str, token: &str, body: Option<&str>, read_timeout: Duration) -> std::io::Result<(u16, String)> {
    if !addr.ip().is_loopback() {
        return Err(std::io::Error::other("the AI service address must be loopback"));
    }
    let mut s = TcpStream::connect_timeout(&addr, HTTP_TIMEOUT)?;
    s.set_read_timeout(Some(read_timeout))?;
    s.set_write_timeout(Some(HTTP_TIMEOUT))?;
    let payload = body.unwrap_or("");
    let head = format!(
        "{method} {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{payload}",
        payload.len()
    );
    s.write_all(head.as_bytes())?;
    let mut out = Vec::new();
    s.take(MAX_REPLY_BYTES).read_to_end(&mut out)?;
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    Ok((status, text.split("\r\n\r\n").nth(1).unwrap_or("").to_owned()))
}

fn get(addr: SocketAddr, path: &str, token: &str) -> std::io::Result<(u16, String)> {
    request(addr, "GET", path, token, None, HTTP_TIMEOUT)
}

/// Runs one call on the running service and returns its JSON body; the service's own error
/// message is passed on as the command error.
pub(crate) fn call_service(method: &str, path: &str, body: Option<&Value>, read_timeout: Duration) -> Result<Value> {
    let (addr, token) = {
        let mut g = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(r) = g.as_mut() else { return Err(coded("NOT_RUNNING", "the local inference runtime is not running (aiRuntime.start first)")) };
        if !matches!(r.child.try_wait(), Ok(None)) {
            return Err(coded("NOT_RUNNING", "the local inference runtime is not running (aiRuntime.start first)"));
        }
        (r.addr, r.token.clone())
    };
    let payload = body.map(Value::to_string);
    let (status, text) = request(addr, method, path, &token, payload.as_deref(), read_timeout)
        .map_err(|e| coded("UNREACHABLE", format!("the AI service could not be reached: {e}")))?;
    let v: Value = serde_json::from_str(&text).map_err(|_| coded("UNREADABLE", format!("the AI service sent an unreadable answer (HTTP {status})")))?;
    if status == 200 {
        Ok(v)
    } else {
        let message = v["error"]["message"].as_str().map_or_else(|| format!("the AI service refused the request (HTTP {status})"), str::to_owned);
        Err(coded(&kind_code(v["error"]["kind"].as_str()), message))
    }
}

fn reap(r: &mut Running) {
    drop(r.stdin.take());
    for _ in 0..50 {
        if matches!(r.child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = r.child.kill();
    let _ = r.child.wait();
}

fn status(_: &mut Session, _: &Value) -> Result<Value> {
    let mut g = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(r) = g.as_mut() {
        if matches!(r.child.try_wait(), Ok(Some(_))) {
            let mut dead = g.take();
            if let Some(d) = dead.as_mut() {
                reap(d);
            }
            return Ok(json!({"state": "stopped", "installed": paths().is_some()}));
        }
        let (addr, token) = (r.addr, r.token.clone());
        drop(g);
        return match get(addr, "/v1/status", &token) {
            Ok((200, body)) => Ok(json!({"state": "running", "installed": true, "service": serde_json::from_str::<Value>(&body).unwrap_or(Value::Null)})),
            Ok((s, _)) => Ok(json!({"state": "unreachable", "installed": true, "httpStatus": s})),
            Err(e) => Ok(json!({"state": "unreachable", "installed": true, "error": e.to_string()})),
        };
    }
    Ok(json!({"state": if paths().is_some() { "stopped" } else { "notInstalled" }, "installed": paths().is_some()}))
}

fn start(_: &mut Session, p: &Value) -> Result<Value> {
    if bool_p(p, "confirmExpert") != Some(true) {
        return Err(coded("EXPERT_CONFIRM", "the expert-use warning must be shown and accepted first: pass `confirmExpert: true` after the user accepted it"));
    }
    let paths =
        paths().ok_or_else(|| coded("NOT_INSTALLED", "the local inference runtime is not installed (CFA4_AI_SERVICE is not set to an existing file)"))?;
    let data_dir = crate::autosave::default_data_dir().map(|d| d.join("ai-runtime")).ok_or_else(|| other("no data directory for the runtime"))?;
    launch(&paths, &data_dir)
}

fn launch(paths: &Paths, data_dir: &std::path::Path) -> Result<Value> {
    let mut g = RUNNING.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(r) = g.as_mut()
        && matches!(r.child.try_wait(), Ok(None))
    {
        return Ok(json!({"state": "running", "port": r.addr.port(), "alreadyRunning": true}));
    }
    let token = new_token()?;
    std::fs::create_dir_all(data_dir).map_err(other)?;
    let mut command = Command::new(&paths.service);
    command.env_clear().env("CFA4_AI_SERVICE_TOKEN", &token).args(service_args(paths, data_dir));
    // the local model's sockets go into the user's private runtime directory
    if let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") {
        command.env("XDG_RUNTIME_DIR", dir);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| coded("START_FAILED", format!("could not start the AI service: {e}")))?;
    let stdin = child.stdin.take();
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        return Err(coded("START_FAILED", "the AI service gave no output"));
    };
    // The ready line arrives on a helper thread so a silent service cannot hang the engine.
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = BufReader::new(out).take(4096).read_line(&mut line);
        let _ = tx.send(line);
    });
    let line = rx.recv_timeout(READY_TIMEOUT).unwrap_or_default();
    let port = line
        .trim()
        .strip_prefix("CFA4_AI_SERVICE_READY ")
        .and_then(|j| serde_json::from_str::<Value>(j).ok())
        .and_then(|v| v["port"].as_u64())
        .and_then(|p| u16::try_from(p).ok());
    let Some(port) = port else {
        let mut r = Running { child, stdin, addr: SocketAddr::from(([127, 0, 0, 1], 0)), token };
        reap(&mut r);
        return Err(coded("START_FAILED", "the AI service did not report ready (is the runtime it should run installed?)"));
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    *g = Some(Running { child, stdin, addr, token });
    Ok(json!({"state": "running", "port": port}))
}

fn stop(s: &mut Session, _: &Value) -> Result<Value> {
    close_all(s);
    let taken = RUNNING.lock().unwrap_or_else(PoisonError::into_inner).take();
    match taken {
        Some(mut r) => {
            reap(&mut r);
            Ok(json!({"state": "stopped"}))
        }
        None => Ok(json!({"state": "stopped", "wasRunning": false})),
    }
}

fn models(_: &mut Session, _: &Value) -> Result<Value> {
    call_service("GET", "/v1/models", None, HTTP_TIMEOUT)
}

/// The service's AHTO view of the machine's devices (CFA4-AMPERITE-INTEGRATION-001 SZ2, D19).
/// The editor's per-card AI switch goes with the request; the service stores nothing.
fn devices(s: &mut Session, _: &Value) -> Result<Value> {
    call_service("POST", "/v1/hardware", Some(&json!({"cards": s.prefs.hardware.ai_gpus})), HTTP_TIMEOUT)
}

fn register(_: &mut Session, p: &Value) -> Result<Value> {
    let manifest = p.get("manifest").ok_or_else(|| other("`manifest` is required"))?;
    call_service("POST", "/v1/models/register", Some(manifest), HTTP_TIMEOUT)
}

fn model_id_param(p: &Value) -> Result<Value> {
    let id = p.get("modelId").and_then(Value::as_str).filter(|s| !s.is_empty()).ok_or_else(|| other("`modelId` is required"))?;
    Ok(json!({"model_id": id}))
}

fn load(_: &mut Session, p: &Value) -> Result<Value> {
    let mut body = model_id_param(p)?;
    if let Some(d) = p.get("device").and_then(Value::as_str) {
        body["device"] = json!(d);
    }
    call_service("POST", "/v1/models/load", Some(&body), Duration::from_secs(120))
}

fn unload(_: &mut Session, p: &Value) -> Result<Value> {
    call_service("POST", "/v1/models/unload", Some(&model_id_param(p)?), HTTP_TIMEOUT)
}

/// `human_only` (R5.12, ADR 0026): accepting a model's licence is a human decision, so only the
/// GUI's own user-gesture path may run this; the control channel, MCP and CLI refuse it.
fn accept_license(_: &mut Session, p: &Value) -> Result<Value> {
    call_service("POST", "/v1/models/accept-license", Some(&model_id_param(p)?), HTTP_TIMEOUT)
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false };
    vec![
        spec("aiRuntime.status", "AI Runtime Status", "{}", status),
        spec("aiRuntime.start", "Start AI Runtime", r#"{"confirmExpert":true}"#, start),
        spec("aiRuntime.stop", "Stop AI Runtime", "{}", stop),
        spec("aiRuntime.devices", "List AI Devices", "{}", devices),
        spec("aiRuntime.models", "List AI Models", "{}", models),
        spec("aiRuntime.register", "Register Local AI Model", r#"{"manifest":{id,display_name,local_path,format,file_size_bytes,sha256?,...}}"#, register),
        spec("aiRuntime.load", "Load AI Model", r#"{"modelId":str,"device"?:str}"#, load),
        spec("aiRuntime.unload", "Unload AI Model", r#"{"modelId":str}"#, unload),
        spec("aiRuntime.infer", "Run AI Inference", r#"{"request":InferenceRequest,"wait"?:bool}"#, infer),
        spec("aiRuntime.inferPoll", "Read AI Answer", r#"{"jobId":str,"after"?:int}"#, poll),
        spec("aiRuntime.acceptLicense", "Accept AI Model Licence", r#"{"modelId":str}"#, accept_license),
        spec("aiRuntime.cancel", "Cancel AI Job", r#"{"jobId":str}"#, cancel),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The service state is process-wide, so these tests must not overlap.
    static SERIAL: Mutex<()> = Mutex::new(());

    fn session() -> Session {
        Session::default()
    }

    #[test]
    fn without_an_installation_it_says_so_and_refuses_to_start() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        // CI machines do not set the two variables; a developer who did is not in the default test run.
        if paths().is_some() {
            return;
        }
        let mut s = session();
        assert_eq!(status(&mut s, &json!({})).unwrap()["state"], "notInstalled");
        let e = start(&mut s, &json!({})).unwrap_err().to_string();
        assert!(e.starts_with("AI_RUNTIME_EXPERT_CONFIRM: ") && e.contains("confirmExpert"), "{e}");
        let e = start(&mut s, &json!({"confirmExpert": true})).unwrap_err().to_string();
        assert!(e.starts_with("AI_RUNTIME_NOT_INSTALLED: ") && e.contains("not installed"), "{e}");
        assert_eq!(stop(&mut s, &json!({})).unwrap()["state"], "stopped");
    }

    #[test]
    fn a_fake_service_is_started_asked_and_stopped_with_its_stdin() {
        let _serial = SERIAL.lock().unwrap_or_else(PoisonError::into_inner);
        let dir = std::env::temp_dir().join(format!("cfa4-ai-rt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let script = dir.join("fake-service.py");
        std::fs::write(
            &script,
            r#"import json, os, socket, sys, threading
seen = []
assert len(os.environ['CFA4_AI_SERVICE_TOKEN']) >= 32
s = socket.socket(); s.bind(('127.0.0.1', 0)); s.listen(4)
print('CFA4_AI_SERVICE_READY {"port": %d}' % s.getsockname()[1], flush=True)
def serve():
    while True:
        c, _ = s.accept()
        req = c.recv(65536).decode()
        path = req.split(' ')[1]
        if path == '/v1/hardware':
            code, b = '200 OK', req.split('\r\n\r\n', 1)[1].encode()
        elif path == '/v1/models/register':
            code, b = '400 Bad Request', b'{"error":{"kind":"invalid_request","message":"no such model"}}'
        elif path == '/v1/infer/start':
            body = req.split('\r\n\r\n', 1)[1]
            if 'broken-model' in body:
                code, b = '400 Bad Request', b'{"error":{"kind":"engine_crashed","message":"the engine died"}}'
            else:
                seen.append(body)
                code, b = '200 OK', b'{"job_id":"j"}'
        elif path == '/v1/infer/poll':
            after = json.loads(req.split('\r\n\r\n', 1)[1])['after']
            parts = [{'Text': {'delta': 'hel'}}, {'Text': {'delta': 'lo'}}]
            done = after >= 1
            b = json.dumps({'chunks': parts[after:after + 1], 'next': after + 1, 'done': done, 'error': None, 'sent': seen[-1]}).encode()
            code = '200 OK'
        elif path == '/v1/cancel':
            code, b = '200 OK', b'{"ok":true}'
        else:
            code, b = '200 OK', b'{"state":"Ready","path":"%s"}' % path.encode()
        c.sendall(('HTTP/1.1 %s\r\nContent-Length: %d\r\n\r\n' % (code, len(b))).encode() + b); c.close()
threading.Thread(target=serve, daemon=True).start()
sys.stdin.read()
"#,
        )
        .unwrap();
        // The launcher runs the service path itself, so wrap the interpreter in an executable script.
        let launcher = dir.join("cfa4-ai-service");
        std::fs::write(&launcher, format!("#!/bin/sh\nexec python3 {}\n", script.display())).unwrap();
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&launcher, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let inst = dir.join("installation.json");
        std::fs::write(&inst, "{}").unwrap();
        let mut s = session();
        let p = Paths { service: launcher, installation: Some(inst) };
        let started = launch(&p, &dir.join("data")).unwrap();
        assert_eq!(started["state"], "running");
        assert_eq!(launch(&p, &dir.join("data")).unwrap()["alreadyRunning"], true);
        let st = status(&mut s, &json!({})).unwrap();
        assert_eq!(st["state"], "running", "{st}");
        assert_eq!(st["service"]["state"], "Ready");
        // the device report carries the user's card switches to the service
        s.prefs.hardware.ai_gpus.insert("0000:07:00.0/10de:24b0".into(), false);
        assert_eq!(devices(&mut s, &json!({})).unwrap()["cards"]["0000:07:00.0/10de:24b0"], false);
        // model commands reach the service, and its error message is passed on
        assert_eq!(models(&mut s, &json!({})).unwrap()["path"], "/v1/models");
        assert_eq!(unload(&mut s, &json!({"modelId": "m"})).unwrap()["path"], "/v1/models/unload");
        assert!(unload(&mut s, &json!({})).unwrap_err().to_string().contains("modelId"));
        assert!(register(&mut s, &json!({})).unwrap_err().to_string().contains("manifest"));
        // the service's error on a started inference reaches the caller (`infer` starts a job since H7)
        let e = infer(&mut s, &json!({"request": {"model_id": "broken-model"}})).unwrap_err().to_string();
        assert!(e.contains("ENGINE_CRASHED"), "{e}");
        // the job commands (MR-25.5) reach their routes
        assert_eq!(s.execute("aiRuntime.jobStart", json!({"modelId": "m", "shape": [1], "data": [1.0]})).unwrap()["path"], "/v1/jobs/start");
        assert_eq!(s.execute("aiRuntime.jobStatus", json!({})).unwrap()["path"], "/v1/jobs/status");
        assert_eq!(s.execute("aiRuntime.jobCancel", json!({"jobId": "j"})).unwrap()["path"], "/v1/jobs/cancel");
        // the service's error kind becomes the stable code the GUI translates (AC-16)
        let e = register(&mut s, &json!({"manifest": {}})).unwrap_err().to_string();
        assert!(e.starts_with("AI_RUNTIME_INVALID_REQUEST: ") && e.contains("no such model"), "{e}");
        generations(&mut s);
        assert_eq!(stop(&mut s, &json!({})).unwrap()["state"], "stopped");
        assert_eq!(stop(&mut s, &json!({})).unwrap()["wasRunning"], false);
        let e = models(&mut s, &json!({})).unwrap_err().to_string();
        assert!(e.starts_with("AI_RUNTIME_NOT_RUNNING: ") && e.contains("not running"), "{e}");
        // without a running service every job command says so
        for (command, params) in [("aiRuntime.jobStatus", json!({})), ("aiRuntime.jobCancel", json!({"jobId": "j"}))] {
            let e = s.execute(command, params).unwrap_err().to_string();
            assert!(e.contains("AI_RUNTIME_NOT_RUNNING"), "{command}: {e}");
        }
        assert!(s.execute("aiRuntime.jobStart", json!({"modelId": "m"})).unwrap_err().to_string().contains("shape"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// H7, against the running fake service: partial answer, cancel, engine failure, task queue.
    fn generations(s: &mut Session) {
        let request = json!({"request": {"job_id": "j", "project_uuid": "forged"}});
        assert_eq!(s.execute("aiRuntime.infer", request.clone()).unwrap()["state"], "running");
        assert!(s.execute("aiRuntime.infer", request.clone()).unwrap_err().to_string().contains("already open"));
        let first = s.execute("aiRuntime.inferPoll", json!({"jobId": "j"})).unwrap();
        assert_eq!((first["state"].as_str(), first["chunks"][0]["Text"]["delta"].as_str()), (Some("running"), Some("hel")), "{first}");
        let sent: Value = serde_json::from_str(first["sent"].as_str().unwrap()).unwrap();
        assert_eq!(sent["project_uuid"], s.project.project_uuid.as_str());
        let last = s.execute("aiRuntime.inferPoll", json!({"jobId": "j", "after": 1})).unwrap();
        assert_eq!(last["state"], "done", "{last}");
        assert!(s.execute("aiRuntime.inferPoll", json!({"jobId": "j"})).is_err());
        let whole = s.execute("aiRuntime.infer", json!({"request": {}, "wait": true})).unwrap();
        assert_eq!(whole["chunks"].as_array().map(Vec::len), Some(2), "{whole}");
        s.execute("aiRuntime.infer", request.clone()).unwrap();
        assert_eq!(s.execute("aiRuntime.cancel", json!({"jobId": "j"})).unwrap()["ok"], true);
        let e = s.execute("aiRuntime.infer", json!({"request": {"model_id": "broken-model"}})).unwrap_err().to_string();
        assert!(e.starts_with("AI_RUNTIME_ENGINE_CRASHED: "), "{e}");
        let states: Vec<cfa4_tasks::State> = s.tasks.tasks().iter().map(|t| t.state).collect();
        for want in [cfa4_tasks::State::Succeeded, cfa4_tasks::State::Cancelled, cfa4_tasks::State::Failed] {
            assert!(states.contains(&want), "{states:?}");
        }
        assert!(!states.contains(&cfa4_tasks::State::Running), "{states:?}");
    }

    #[test]
    fn magnitude_is_not_needed_to_start_the_service() {
        let data = std::path::Path::new("/d");
        let mut p = Paths { service: "/s".into(), installation: None };
        assert_eq!(service_args(&p, data), ["--data-dir", "/d"]);
        p.installation = Some("/i.json".into());
        assert_eq!(service_args(&p, data), ["--data-dir", "/d", "--installation", "/i.json", "--revision", UPSTREAM_REVISION]);
    }

    #[test]
    fn a_service_error_kind_is_only_ever_a_short_upper_case_word() {
        assert_eq!(kind_code(Some("license_required")), "LICENSE_REQUIRED");
        assert_eq!(kind_code(Some("Bad Kind: x")), "UNKNOWN");
        assert_eq!(kind_code(Some("")), "UNKNOWN");
        assert_eq!(kind_code(Some(&"a".repeat(41))), "UNKNOWN");
        assert_eq!(kind_code(None), "UNKNOWN");
    }

    #[test]
    fn accepting_a_model_licence_is_human_only() {
        let mut s = session();
        let err = s.execute("aiRuntime.acceptLicense", json!({"modelId": "m"})).unwrap_err();
        assert!(matches!(err, EngineError::HumanOnlyRefused(_)), "{err}");
        assert!(crate::commands::is_human_only("aiRuntime.acceptLicense"));
        assert!(!crate::commands::is_human_only("aiRuntime.load"));
    }
}
