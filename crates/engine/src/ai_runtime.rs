//! `aiRuntime.*` commands (MAGNITUDE-RUNTIME-ADOPTION-001 F6): the only way the editor (GUI, CLI,
//! control channel, MCP) reaches the local inference runtime. They start and stop the separate
//! `cfa4-ai-service` process (CFA4-AI_modules) and ask it for its status over loopback; the GUI
//! never speaks HTTP itself. Nothing is downloaded and nothing leaves this computer.
//!
//! The service is found only through two environment variables, `CFA4_AI_SERVICE` (the
//! `cfa4-ai-service` binary) and `CFA4_MAGNITUDE_INSTALLATION` (its `installation.json`); without
//! both the status is `notInstalled` and `aiRuntime.start` refuses. Starting needs
//! `confirmExpert: true`, the user's yes to the expert-use warning. Experimental, not Verified.

use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{SocketAddr, TcpStream},
    path::PathBuf,
    process::{Child, ChildStdin, Command, Stdio},
    sync::{Mutex, PoisonError},
    time::Duration,
};

use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bool_p};
use crate::{EngineError, Result, Session};

/// Pinned upstream revision handed to the service (`packaging/magnitude-version.env` there).
const UPSTREAM_REVISION: &str = "4df9fb680431bff13e954a5ccfa5dddc2f5b8a7c";
const READY_TIMEOUT: Duration = Duration::from_secs(30);
const HTTP_TIMEOUT: Duration = Duration::from_secs(5);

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

struct Paths {
    service: PathBuf,
    installation: PathBuf,
}

fn paths() -> Option<Paths> {
    let service = PathBuf::from(std::env::var_os("CFA4_AI_SERVICE")?);
    let installation = PathBuf::from(std::env::var_os("CFA4_MAGNITUDE_INSTALLATION")?);
    (service.is_file() && installation.is_file()).then_some(Paths { service, installation })
}

fn new_token() -> Result<String> {
    let mut b = [0u8; 32];
    std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| other(format!("no random source for the service token: {e}")))?;
    Ok(b.iter().map(|x| format!("{x:02x}")).collect())
}

/// One authenticated GET on the loopback service: `(status, body)`.
fn get(addr: SocketAddr, path: &str, token: &str) -> std::io::Result<(u16, String)> {
    if !addr.ip().is_loopback() {
        return Err(std::io::Error::other("the AI service address must be loopback"));
    }
    let mut s = TcpStream::connect_timeout(&addr, HTTP_TIMEOUT)?;
    s.set_read_timeout(Some(HTTP_TIMEOUT))?;
    s.set_write_timeout(Some(HTTP_TIMEOUT))?;
    write!(s, "GET {path} HTTP/1.1\r\nHost: {addr}\r\nAuthorization: Bearer {token}\r\nConnection: close\r\n\r\n")?;
    let mut out = Vec::new();
    s.take(1 << 20).read_to_end(&mut out)?;
    let text = String::from_utf8_lossy(&out).into_owned();
    let status = text.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    Ok((status, text.split("\r\n\r\n").nth(1).unwrap_or("").to_owned()))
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
        return Err(other("the expert-use warning must be shown and accepted first: pass `confirmExpert: true` after the user accepted it"));
    }
    let paths = paths().ok_or_else(|| {
        other("the local inference runtime is not installed (CFA4_AI_SERVICE and CFA4_MAGNITUDE_INSTALLATION are not both set to existing files)")
    })?;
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
    let mut child = Command::new(&paths.service)
        .env_clear()
        .env("CFA4_AI_SERVICE_TOKEN", &token)
        .arg("--installation")
        .arg(&paths.installation)
        .arg("--data-dir")
        .arg(data_dir)
        .arg("--revision")
        .arg(UPSTREAM_REVISION)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| other(format!("could not start the AI service: {e}")))?;
    let stdin = child.stdin.take();
    let Some(out) = child.stdout.take() else {
        let _ = child.kill();
        return Err(other("the AI service gave no output"));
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
        return Err(other("the AI service did not report ready"));
    };
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    *g = Some(Running { child, stdin, addr, token });
    Ok(json!({"state": "running", "port": port}))
}

fn stop(_: &mut Session, _: &Value) -> Result<Value> {
    let taken = RUNNING.lock().unwrap_or_else(PoisonError::into_inner).take();
    match taken {
        Some(mut r) => {
            reap(&mut r);
            Ok(json!({"state": "stopped"}))
        }
        None => Ok(json!({"state": "stopped", "wasRunning": false})),
    }
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false };
    vec![
        spec("aiRuntime.status", "AI Runtime Status", "{}", status),
        spec("aiRuntime.start", "Start AI Runtime", r#"{"confirmExpert":true}"#, start),
        spec("aiRuntime.stop", "Stop AI Runtime", "{}", stop),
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
        assert!(start(&mut s, &json!({})).unwrap_err().to_string().contains("confirmExpert"));
        assert!(start(&mut s, &json!({"confirmExpert": true})).unwrap_err().to_string().contains("not installed"));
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
            "import os, socket, sys, threading\n\
             assert len(os.environ['CFA4_AI_SERVICE_TOKEN']) >= 32\n\
             s = socket.socket(); s.bind(('127.0.0.1', 0)); s.listen(4)\n\
             print('CFA4_AI_SERVICE_READY {\"port\": %d}' % s.getsockname()[1], flush=True)\n\
             def serve():\n\
             \twhile True:\n\
             \t\tc, _ = s.accept(); d = b''\n\
             \t\twhile b'\\r\\n\\r\\n' not in d:\n\
             \t\t\tx = c.recv(4096)\n\
             \t\t\tif not x: break\n\
             \t\t\td += x\n\
             \t\tb = b'{\"state\":\"Ready\"}'\n\
             \t\tc.sendall(b'HTTP/1.1 200 OK\\r\\nContent-Length: %d\\r\\n\\r\\n' % len(b) + b); c.close()\n\
             threading.Thread(target=serve, daemon=True).start()\n\
             sys.stdin.read()\n",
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
        let p = Paths { service: launcher, installation: inst };
        let started = launch(&p, &dir.join("data")).unwrap();
        assert_eq!(started["state"], "running");
        assert_eq!(launch(&p, &dir.join("data")).unwrap()["alreadyRunning"], true);
        let st = status(&mut s, &json!({})).unwrap();
        assert_eq!(st["state"], "running", "{st}");
        assert_eq!(st["service"]["state"], "Ready");
        assert_eq!(stop(&mut s, &json!({})).unwrap()["state"], "stopped");
        assert_eq!(stop(&mut s, &json!({})).unwrap()["wasRunning"], false);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
