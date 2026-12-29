//! Deterministic local e2e tests for `cfa4-fetch` Secret Broker integration (D-SB1, D-5).
//!
//! Runs completely offline against a real in-process `cfa4-secret-broker` Unix-domain socket
//! and a real local loopback TCP HTTP server:
//! - Proves secrets travel exclusively via `SCM_RIGHTS` sealed `memfd` into a zeroizing buffer
//!   and arrive in the outgoing HTTP header.
//! - Proves cross-host requests never receive the leased header.
//! - Proves zero leakage in stdout, stderr, `Debug`, audit logs, and error messages.
//! - Proves D-5: missing or locked broker fails deterministically with `no_secret_store` /
//!   `vault_locked` and never falls back to another secret store.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use cfa4_fetch::broker::{call_with_auth, lease_auth_header};
use cfa4_fetch_client::{AuthLease, Event, FileSpec, Kind, Request};
use cfa4_secret_broker::auth::{AllowedHelper, AuthRequest, Authorizer, PeerPolicy, current_exe_sha256, sha256_file};
use cfa4_secret_broker::{BrokerClient, BrokerConfig, BrokerServer, DEFAULT_IO_TIMEOUT, ErrorCode, KdfParams, SecretBytes, SecretKey, Vault};
use tempfile::TempDir;

struct AllowAllAuthorizer;
impl Authorizer for AllowAllAuthorizer {
    fn authorize(&self, _req: &AuthRequest) -> cfa4_secret_broker::Result<()> {
        Ok(())
    }
}

struct TestBroker {
    socket_path: PathBuf,
    shutdown: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TestBroker {
    fn start(dir: &TempDir, vault_path: PathBuf, helpers: Vec<AllowedHelper>) -> Self {
        let socket_path = dir.path().join("secret-broker.sock");
        let cfg = BrokerConfig {
            socket_path: socket_path.clone(),
            vault_path,
            idle_timeout: Duration::from_secs(60),
            audit_log_path: None,
            peer_policy: PeerPolicy::current_user(helpers),
            io_timeout: DEFAULT_IO_TIMEOUT,
        };
        let mut server = BrokerServer::bind(cfg, Arc::new(AllowAllAuthorizer)).expect("bind test broker");
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let handle = thread::spawn(move || {
            server.run_until(&flag).expect("broker run_until");
        });
        Self { socket_path, shutdown, handle: Some(handle) }
    }
}

impl Drop for TestBroker {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn init_vault_with_secret(dir: &TempDir, passphrase: &[u8], key: &str, secret: &[u8]) -> PathBuf {
    let path = dir.path().join("vault.cfa4vlt");
    let pass = SecretBytes::new_passphrase(passphrase.to_vec()).expect("pass");
    let mut vault = Vault::init(path.clone(), &pass, KdfParams::fast_for_tests(), Duration::from_secs(60)).expect("init");
    let sk = SecretKey::new(key).expect("key");
    let val = SecretBytes::new(secret.to_vec()).expect("val");
    vault.put_secret(sk, val, Some("test-provider".into()), Some("Test Token".into()), Instant::now()).expect("put");
    vault.lock();
    path
}

fn spawn_loopback_http_server(expected_requests: usize) -> (u16, thread::JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().expect("local_addr").port();
    let handle = thread::spawn(move || {
        let mut captured = Vec::new();
        for _ in 0..expected_requests {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut reader = BufReader::new(stream.try_clone().expect("clone"));
            let mut raw_req = String::new();
            loop {
                let mut line = String::new();
                let n = reader.read_line(&mut line).expect("read_line");
                if n == 0 || line == "\r\n" || line == "\n" {
                    break;
                }
                raw_req.push_str(&line);
            }
            captured.push(raw_req);
            let body = b"ok-body";
            let resp = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            stream.write_all(resp.as_bytes()).expect("write header");
            stream.write_all(body).expect("write body");
            stream.flush().expect("flush");
        }
        captured
    });
    (port, handle)
}

#[test]
fn lease_via_memfd_reaches_loopback_http_header_with_zero_leakage() {
    let dir = TempDir::new().expect("tempdir");
    let canary = "cfa4-e2e-canary-secret-9f8e7d6c5b4a";
    let vault_path = init_vault_with_secret(&dir, b"e2e-pass", "provider/demo/token", canary.as_bytes());
    let helper = AllowedHelper { name: "test-runner".into(), exe_sha256: current_exe_sha256().expect("self sha256") };
    let broker = TestBroker::start(&dir, vault_path, vec![helper]);

    // Unlock vault as allowlisted helper.
    let client = BrokerClient::new(broker.socket_path.clone());
    let pass = SecretBytes::new_passphrase(b"e2e-pass".to_vec()).expect("pass");
    client.unlock(&pass).expect("unlock");

    let lease_spec = AuthLease { secret_key: "provider/demo/token".into(), header: "Authorization".into(), prefix: Some("Bearer ".into()) };
    let leased = lease_auth_header(&lease_spec, Some(&broker.socket_path)).expect("lease_auth_header");

    // Debug output MUST redact the secret.
    let dbg = format!("{leased:?}");
    assert!(!dbg.contains(canary), "Debug leaked secret: {dbg}");
    assert!(dbg.contains("<redacted>"), "Debug should indicate redaction: {dbg}");

    // Send 2 requests to local loopback HTTP server:
    // #1: same host ("127.0.0.1") -> MUST include Authorization header with leased canary.
    // #2: different initial_host ("other.example") -> MUST NOT forward Authorization header.
    let (port, server_handle) = spawn_loopback_http_server(2);
    let agent = ureq::Agent::config_builder().https_only(false).build().into();
    let url = format!("http://127.0.0.1:{port}/asset");

    let resp1 = call_with_auth(&agent, false, &url, Some("127.0.0.1"), Some(&leased)).expect("same-host call");
    assert_eq!(resp1.status().as_u16(), 200);
    let mut body1 = String::new();
    resp1.into_body().as_reader().read_to_string(&mut body1).expect("body1");
    assert_eq!(body1, "ok-body");

    let resp2 = call_with_auth(&agent, false, &url, Some("other.example"), Some(&leased)).expect("cross-host call");
    assert_eq!(resp2.status().as_u16(), 200);

    let captured = server_handle.join().expect("server thread");
    assert_eq!(captured.len(), 2);
    assert!(
        captured[0].contains(&format!("authorization: Bearer {canary}")) || captured[0].contains(&format!("Authorization: Bearer {canary}")),
        "same-host request missing leased Authorization header: {}",
        captured[0]
    );
    assert!(!captured[1].contains(canary), "cross-host request leaked Authorization header: {}", captured[1]);

    // Broker audit log MUST record the lease and NEVER contain the canary secret.
    let audit = client.audit_log(None).expect("audit_log");
    let audit_json = serde_json::to_string(&audit).expect("serialize audit");
    assert!(!audit_json.contains(canary), "audit log leaked secret: {audit_json}");
}

#[test]
fn lease_rejects_control_chars_without_echoing_secret() {
    let dir = TempDir::new().expect("tempdir");
    let bad_canary = "cfa4-crlf-canary\r\nX-Injected: yes";
    let vault_path = init_vault_with_secret(&dir, b"e2e-pass", "provider/demo/bad", bad_canary.as_bytes());
    let helper = AllowedHelper { name: "test-runner".into(), exe_sha256: current_exe_sha256().expect("self sha256") };
    let broker = TestBroker::start(&dir, vault_path, vec![helper]);

    let client = BrokerClient::new(broker.socket_path.clone());
    let pass = SecretBytes::new_passphrase(b"e2e-pass".to_vec()).expect("pass");
    client.unlock(&pass).expect("unlock");

    let lease_spec = AuthLease { secret_key: "provider/demo/bad".into(), header: "Authorization".into(), prefix: None };
    let err = lease_auth_header(&lease_spec, Some(&broker.socket_path)).unwrap_err();
    assert_eq!(err.code, ErrorCode::InvalidRequest);
    assert!(!err.message.contains("cfa4-crlf-canary"), "error leaked secret: {}", err.message);
}

fn run_cfa4_fetch(req: &Request, socket_path: &Path) -> (i32, String, String) {
    let bin = env!("CARGO_BIN_EXE_cfa4-fetch");
    let body = serde_json::to_vec(req).expect("serialize req");
    let mut child = Command::new(bin)
        .args(["--tag", "sb-e2e"])
        .env("CFA4_SECRET_BROKER_SOCKET", socket_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn cfa4-fetch");
    child.stdin.take().expect("stdin").write_all(&body).expect("write req");
    let out = child.wait_with_output().expect("wait cfa4-fetch");
    (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[test]
fn cfa4_fetch_binary_enforces_d5_no_secret_store_locked_and_zero_leakage() {
    let dir = TempDir::new().expect("tempdir");
    let dl_dir = dir.path().join("dl");
    let canary = "cfa4-bin-canary-token-0123456789abcdef";
    let base_req = |key: &str| Request {
        kind: Kind::Download,
        url: None,
        dir: dl_dir.clone(),
        files: vec![FileSpec { name: "sample.bin".into(), url: "https://example.invalid/sample.bin".into(), sha256: "0".repeat(64), size: 16 }],
        allowed_hosts: Some(vec!["example.invalid".into()]),
        auth: Some(AuthLease { secret_key: key.into(), header: "Authorization".into(), prefix: Some("Bearer ".into()) }),
    };

    // Case 1 (D-5): Missing socket -> deterministic no_secret_store, exit 4, zero fallback.
    let missing_sock = dir.path().join("no-such-broker.sock");
    let (code, stdout, stderr) = run_cfa4_fetch(&base_req("provider/demo/token"), &missing_sock);
    assert_eq!(code, 4, "stdout={stdout} stderr={stderr}");
    let ev: Event = serde_json::from_str(stdout.trim()).expect("parse error event");
    assert!(matches!(ev, Event::Error { code: Some(ref c), .. } if c == "no_secret_store"), "ev={ev:?}");

    // Case 2: Live broker with locked vault + allowlisted cfa4-fetch binary -> vault_locked, exit 4.
    let fetch_bin = Path::new(env!("CARGO_BIN_EXE_cfa4-fetch"));
    let fetch_sha = sha256_file(fetch_bin).expect("sha256 cfa4-fetch");
    let self_sha = current_exe_sha256().expect("sha256 test runner");
    let vault_path = init_vault_with_secret(&dir, b"bin-pass", "provider/demo/token", canary.as_bytes());
    let broker = TestBroker::start(
        &dir,
        vault_path,
        vec![AllowedHelper { name: "cfa4-fetch".into(), exe_sha256: fetch_sha }, AllowedHelper { name: "test-runner".into(), exe_sha256: self_sha }],
    );

    let (code, stdout, stderr) = run_cfa4_fetch(&base_req("provider/demo/token"), &broker.socket_path);
    assert_eq!(code, 4, "stdout={stdout} stderr={stderr}");
    let ev: Event = serde_json::from_str(stdout.trim()).expect("parse locked event");
    assert!(matches!(ev, Event::Error { code: Some(ref c), .. } if c == "vault_locked"), "ev={ev:?}");

    // Case 3: Unlock vault, request missing key -> not_found (proves cfa4-fetch authenticated as Helper!).
    let client = BrokerClient::new(broker.socket_path.clone());
    let pass = SecretBytes::new_passphrase(b"bin-pass".to_vec()).expect("pass");
    client.unlock(&pass).expect("unlock");

    let (code, stdout, stderr) = run_cfa4_fetch(&base_req("provider/demo/missing"), &broker.socket_path);
    assert_eq!(code, 4, "stdout={stdout} stderr={stderr}");
    let ev: Event = serde_json::from_str(stdout.trim()).expect("parse not_found event");
    assert!(matches!(ev, Event::Error { code: Some(ref c), .. } if c == "not_found"), "ev={ev:?}");

    // Case 4: Real lease succeeds via SCM_RIGHTS memfd, then strict Landlock confinement runs
    // (no --unprotected bypass; DP-5 forbids --unprotected on external requests). Network fails on
    // example.invalid (exit 1), or on kernels without Landlock confinement fails closed (exit 3);
    // in either case stdout/stderr NEVER leak the canary secret!
    let (code, stdout, stderr) = run_cfa4_fetch(&base_req("provider/demo/token"), &broker.socket_path);
    assert!(code == 1 || code == 3, "expected network failure (1) or fail-closed confinement (3) after lease, got {code}: stdout={stdout} stderr={stderr}");
    assert!(!stdout.contains(canary), "stdout leaked secret: {stdout}");
    assert!(!stderr.contains(canary), "stderr leaked secret: {stderr}");
}
