//! `cfa4-account`: the sign-in to the user's own provider account, in its own confined process
//! (CFA4-ACCOUNT-001 1.2, §3–§5).
//!
//! ```text
//! cfa4-account [--unprotected] [--tag TAG] < request.json      (cfa4_account_client::Request)
//! ```
//!
//! It reads one request from standard input, checks it (no connection for a bad one), binds the
//! loopback listener of a PKCE sign-in, and then confines itself with the `account` profile of
//! `cfa4-sandbox`: HTTPS out, the secret store's socket, no program start. Without the kernel
//! protections it refuses to run; `--unprotected` is the user's explicit opt-in. Progress and the
//! result are JSON lines on standard output (`cfa4_account_client::Event`), nothing secret among
//! them. Exit status: 0 done, 1 failed, 2 bad request, 3 not confined, 4 cancelled or timed out.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::ExitCode;
use std::time::Duration;

use cfa4_account::BrokerStore;
use cfa4_account::flow::{Deps, Failure, SystemClock, exit_code, run};
use cfa4_account::http::UreqHttp;
use cfa4_account_client::pkce::{RandomError, RandomSource};
use cfa4_account_client::secret::{NoStore, SecretStore};
use cfa4_account_client::{ErrorCode, Event, Method, Op, Request};

/// The largest request accepted.
const MAX_REQUEST: u64 = 1024 * 1024;

struct SystemRandom;

impl RandomSource for SystemRandom {
    fn fill(&self, buf: &mut [u8]) -> Result<(), RandomError> {
        getrandom::fill(buf).map_err(|_| RandomError)
    }
}

fn emit(event: &Event) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", event.to_line());
    let _ = out.flush();
}

fn fail(code: ErrorCode, message: &str, status: u8) -> ExitCode {
    emit(&Event::Error { code, message: message.to_string() });
    ExitCode::from(status)
}

fn main() -> ExitCode {
    let mut unprotected = false;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--unprotected" => unprotected = true,
            // accepted for symmetry with cfa4-fetch; this program keeps no files to name apart
            "--tag" => {
                if args.next().is_none() {
                    return fail(ErrorCode::InvalidRequest, "--tag needs a value", 2);
                }
            }
            _ => return fail(ErrorCode::InvalidRequest, "unknown argument", 2),
        }
    }
    let mut body = Vec::new();
    if std::io::stdin().lock().take(MAX_REQUEST + 1).read_to_end(&mut body).is_err() {
        return fail(ErrorCode::InvalidRequest, "the request cannot be read", 2);
    }
    if body.len() as u64 > MAX_REQUEST {
        return fail(ErrorCode::InvalidRequest, "the request is too large", 2);
    }
    let Ok(req) = serde_json::from_slice::<Request>(&body) else {
        return fail(ErrorCode::InvalidRequest, "the request is not a valid account request", 2);
    };
    drop(body);
    if let Err(e) = req.validate() {
        return fail(ErrorCode::InvalidRequest, &e, 2);
    }
    // the loopback listener is bound before the process confines itself (plan §3)
    let listener = if req.op == Op::Login && req.method == Some(Method::Oauth2Pkce) {
        match TcpListener::bind(("127.0.0.1", 0)) {
            Ok(l) => Some(l),
            Err(_) => return fail(ErrorCode::InvalidRequest, "the loopback listener cannot be opened", 1),
        }
    } else {
        None
    };
    if let Err(e) = confine(unprotected) {
        return fail(ErrorCode::NotConfined, &e, 3);
    }
    let http = UreqHttp::new(Duration::from_secs(u64::from(req.timeout()).min(60)));
    let broker = BrokerStore::from_env();
    let store: &dyn SecretStore = match &broker {
        Some(b) => b,
        None => &NoStore,
    };
    let sink = |e: Event| emit(&e);
    let deps = Deps { http: &http, store, rng: &SystemRandom, clock: &SystemClock, emit: &sink };
    match run(&req, listener, &deps) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure { code, message }) => fail(code, message, exit_code(code)),
    }
}

/// The `account` profile: a certificate bundle named by `SSL_CERT_FILE` / `SSL_CERT_DIR` is
/// readable, the secret store's socket is writable, TCP out goes to port 443 only.
fn confine(unprotected: bool) -> Result<(), String> {
    let tls_roots = ["SSL_CERT_FILE", "SSL_CERT_DIR"]
        .iter()
        .filter_map(std::env::var_os)
        .flat_map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
        .filter(|p| p.is_absolute() && p.exists())
        .collect();
    let secret_socket = std::env::var_os(cfa4_account::SOCKET_ENV).map(std::path::PathBuf::from).filter(|p| p.is_absolute());
    let ctx = cfa4_sandbox::Context { secret_socket, tls_roots, ..cfa4_sandbox::Context::default() };
    let profile = cfa4_sandbox::Profile::for_process(cfa4_sandbox::ProcessKind::Account, &ctx);
    let mode = if unprotected { cfa4_sandbox::Mode::Unprotected } else { cfa4_sandbox::Mode::Strict };
    cfa4_sandbox::apply(&profile, mode).map(|_| ()).map_err(|e| format!("the sign-in cannot protect itself, so nothing was done: {e}"))
}
