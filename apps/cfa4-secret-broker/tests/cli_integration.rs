//! End-to-end tests for the cfa4-secret-broker binary (init, serve, hardening, no secret leaks).

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use cfa4_secret_broker::{BrokerClient, SecretBytes, SecretKey, current_exe_sha256};
use cfa4_secret_broker_bin::{AuthMode, Command as CliCmd, parse_args};
use tempfile::TempDir;

#[test]
fn cli_parse_args_validates_flags() {
    let hash = "a".repeat(64);
    let args: Vec<String> = [
        "serve",
        "--socket",
        "/tmp/b.sock",
        "--vault",
        "/tmp/v.cfa4vlt",
        "--idle-timeout-secs",
        "120",
        "--allow-exe-sha256",
        &format!("cfa4-account={hash}"),
        "--auth",
        "passphrase",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let cmd = parse_args(&args).expect("parse serve");
    match cmd {
        CliCmd::Serve { idle_timeout, allow_helpers, auth_mode, .. } => {
            assert_eq!(idle_timeout, Duration::from_secs(120));
            assert_eq!(allow_helpers.len(), 1);
            assert_eq!(auth_mode, AuthMode::Passphrase);
        }
        other => panic!("unexpected command: {other:?}"),
    }

    let bad: Vec<String> = ["serve", "--socket", "/tmp/s", "--vault", "/tmp/v", "--idle-timeout-secs", "0"].into_iter().map(String::from).collect();
    assert!(parse_args(&bad).is_err());
}

#[test]
fn binary_init_and_serve_e2e_hardened_and_silent() {
    let bin = env!("CARGO_BIN_EXE_cfa4-secret-broker");
    let dir = TempDir::new().expect("tempdir");
    let vault = dir.path().join("vault.cfa4vlt");
    let sock = dir.path().join("run/broker.sock");
    let pass_str = "binary-e2e-passphrase-42";
    let secret_str = "BINARY-E2E-SECRET-VALUE-777";

    // 1. init reads passphrase from stdin (never argv/env).
    let mut init_child = Command::new(bin)
        .args(["init", "--vault", vault.to_str().expect("utf8")])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn init");
    init_child.stdin.take().expect("stdin").write_all(format!("{pass_str}\n").as_bytes()).expect("write stdin");
    let init_out = init_child.wait_with_output().expect("wait init");
    assert!(init_out.status.success(), "init failed: {}", String::from_utf8_lossy(&init_out.stderr));
    let mode = fs::metadata(&vault).expect("vault meta").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);

    // 2. serve with our own test exe SHA-256 allowlisted and passphrase auth.
    let my_hash = current_exe_sha256().expect("self sha256");
    let mut serve_child = Command::new(bin)
        .args([
            "serve",
            "--socket",
            sock.to_str().expect("utf8"),
            "--vault",
            vault.to_str().expect("utf8"),
            "--allow-exe-sha256",
            &format!("cli-test={my_hash}"),
            "--auth",
            "passphrase",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn serve");

    // Wait up to 3 seconds for socket to appear.
    for _ in 0..60 {
        if sock.exists() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    assert!(sock.exists(), "broker socket did not appear");

    // Verify Linux hardening on the live broker process via /proc/<pid>/limits.
    let pid = serve_child.id();
    let limits = fs::read_to_string(format!("/proc/{pid}/limits")).expect("read proc limits");
    let core_line = limits.lines().find(|l| l.starts_with("Max core file size")).expect("core limit line");
    assert!(core_line.contains("0                    0"), "expected RLIMIT_CORE=0, got: {core_line}");

    let client = BrokerClient::new(sock);
    let pass = SecretBytes::new_passphrase(pass_str.as_bytes().to_vec()).expect("pass");
    client.unlock(&pass).expect("unlock");

    let key = SecretKey::new("account:e2e/token").expect("key");
    let secret = SecretBytes::new(secret_str.as_bytes().to_vec()).expect("secret");
    client.put(key.clone(), &secret, Some("e2e".into()), None, Some(&pass)).expect("put");
    let (_, leased) = client.lease(key).expect("lease");
    assert_eq!(leased.as_bytes(), secret_str.as_bytes());

    let _ = serve_child.kill();
    let serve_out = serve_child.wait_with_output().expect("wait serve");
    let combined = format!("{}{}", String::from_utf8_lossy(&serve_out.stdout), String::from_utf8_lossy(&serve_out.stderr));
    assert!(!combined.contains(pass_str), "passphrase leaked to stdout/stderr");
    assert!(!combined.contains(secret_str), "secret leaked to stdout/stderr");
}
