//! Integration tests for the F3.6 local TLS test server and for ensuring the production
//! `cfa4-fetch` binary never trusts the test CA or connects to loopback.

#![cfg(target_os = "linux")]
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common {
    pub mod tls_server;
}

use std::io::Write;
use std::process::{Command, Stdio};

use common::tls_server::{MockResponse, TlsTestServer};
use serde_json::{Value, json};

fn run_bin(args: &[&str], stdin: &[u8]) -> (i32, Vec<Value>) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cfa4-fetch"))
        .args(args)
        .env_remove("ALL_PROXY")
        .env_remove("HTTPS_PROXY")
        .env_remove("HTTP_PROXY")
        .env_remove("all_proxy")
        .env_remove("https_proxy")
        .env_remove("http_proxy")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut input = child.stdin.take().unwrap();
    input.write_all(stdin).unwrap();
    drop(input);
    let out = child.wait_with_output().unwrap();
    let events = String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    (out.status.code().unwrap_or(-1), events)
}

#[test]
fn tls_test_server_serves_https_and_records_requests() {
    let server = TlsTestServer::start(|req| match req.target.as_str() {
        "/ping" => MockResponse::ok_json(br#"{"ok":true}"#.to_vec()),
        _ => MockResponse::status(404, "Not Found"),
    });

    #[allow(deprecated)]
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let ca = ureq::tls::Certificate::from_der(server.ca_cert_der());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::new_with_certs(&[ca]))
                .unversioned_rustls_crypto_provider(provider)
                .build(),
        )
        .https_only(true)
        .user_agent(cfa4_fetch_client::USER_AGENT)
        .build()
        .into();

    let url = format!("https://127.0.0.1:{}/ping", server.port());
    let mut resp = agent.get(&url).call().unwrap();
    assert_eq!(resp.status().as_u16(), 200);
    let body = resp.body_mut().read_to_string().unwrap();
    assert_eq!(body, r#"{"ok":true}"#);

    let recorded = server.recorded_requests();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].method, "GET");
    assert_eq!(recorded[0].target, "/ping");
    assert_eq!(recorded[0].header("user-agent"), Some(cfa4_fetch_client::USER_AGENT));
}

#[test]
fn production_binary_refuses_loopback_and_non_443_ports_before_connecting() {
    let server = TlsTestServer::start(|_| MockResponse::ok_json(br#"{"title":"never"}"#.to_vec()));
    let dir = tempfile::tempdir().unwrap();

    // 1. IP literal loopback URL with explicit port (oEmbed)
    let req_ip = json!({
        "dir": dir.path(),
        "kind": "oembed",
        "url": format!("https://127.0.0.1:{}/oembed.json", server.port()),
        "allowed_hosts": ["allowed.test"],
        "files": []
    });
    let (code, events) = run_bin(&[], req_ip.to_string().as_bytes());
    assert_ne!(code, 0, "expected failure for loopback IP, events={events:?}");
    assert!(events.iter().any(|e| e["event"] == "error"), "expected error event: {events:?}");

    // 2. Allowed hostname with non-443 port (oEmbed)
    let req_port = json!({
        "dir": dir.path(),
        "kind": "oembed",
        "url": format!("https://allowed.test:{}/oembed.json", server.port()),
        "allowed_hosts": ["allowed.test"],
        "files": []
    });
    let (code, events) = run_bin(&[], req_port.to_string().as_bytes());
    assert_ne!(code, 0, "expected failure for non-443 port, events={events:?}");
    assert!(events.iter().any(|e| e["event"] == "error"), "expected error event: {events:?}");

    // Neither request may have reached the local TLS server.
    assert!(server.recorded_requests().is_empty(), "production binary must never reach loopback test server");
}
