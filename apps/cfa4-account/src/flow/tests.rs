//! The flows against a scripted provider, an in-memory store and a fake clock; the PKCE flow also
//! through a real loopback connection made by a "browser" thread. A2.5 (ACCOUNT-001 1.2 §7).

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::time::Duration;

use cfa4_account_client::pkce::{RandomError, RandomSource, s256_challenge};
use cfa4_account_client::secret::{MemoryStore, NoStore, SecretStore, SecretValue};
use cfa4_account_client::{Endpoints, ErrorCode, Event, Method, Op, Request, SecretRef};

use super::{Clock, Deps, Failure, SystemClock, exit_code, run};
use crate::http::{Http, Reply};
use crate::token::{Tokens, parse_token_response};

const TOKEN_URL: &str = "https://auth.example/token";

#[derive(Default)]
struct FakeHttp {
    replies: RefCell<VecDeque<Result<Reply, ErrorCode>>>,
    calls: RefCell<Vec<(String, Vec<(String, String)>)>>,
}

impl FakeHttp {
    fn with(replies: Vec<Result<Reply, ErrorCode>>) -> Self {
        Self { replies: RefCell::new(replies.into()), calls: RefCell::default() }
    }
    fn form(&self, i: usize) -> Vec<(String, String)> {
        self.calls.borrow().get(i).map(|c| c.1.clone()).unwrap_or_default()
    }
    fn field(&self, i: usize, k: &str) -> Option<String> {
        self.form(i).into_iter().find(|(n, _)| n == k).map(|(_, v)| v)
    }
}

impl Http for FakeHttp {
    fn post_form(&self, url: &str, form: &[(&str, &str)]) -> Result<Reply, ErrorCode> {
        self.calls.borrow_mut().push((url.to_string(), form.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect()));
        self.replies.borrow_mut().pop_front().unwrap_or(Err(ErrorCode::ProviderError))
    }
}

fn reply(status: u16, body: &str) -> Result<Reply, ErrorCode> {
    Ok(Reply { status, body: body.as_bytes().to_vec() })
}

const TOKEN_BODY: &str = r#"{"access_token":"ACCESS-TOKEN-1","token_type":"Bearer","refresh_token":"REFRESH-TOKEN-1","expires_in":3600,"scope":"read write"}"#;

struct FakeClock(Cell<u64>);

impl Clock for FakeClock {
    fn now(&self) -> u64 {
        self.0.get() / 1000
    }
    fn sleep(&self, d: Duration) {
        self.0.set(self.0.get() + u64::try_from(d.as_millis()).unwrap_or(0));
    }
}

#[derive(Default)]
struct CountingRandom(Cell<u8>);

impl RandomSource for CountingRandom {
    fn fill(&self, buf: &mut [u8]) -> Result<(), RandomError> {
        let n = self.0.get();
        self.0.set(n.wrapping_add(1));
        for (i, b) in buf.iter_mut().enumerate() {
            *b = u8::try_from(i % 251).unwrap_or(0).wrapping_add(n.wrapping_mul(37));
        }
        Ok(())
    }
}

struct DeadRandom;

impl RandomSource for DeadRandom {
    fn fill(&self, _: &mut [u8]) -> Result<(), RandomError> {
        Err(RandomError)
    }
}

fn request(op: Op, method: Option<Method>) -> Request {
    Request {
        op,
        provider: "oembed:example".into(),
        method,
        endpoints: Endpoints {
            authorize_url: (method == Some(Method::Oauth2Pkce)).then(|| "https://auth.example/authorize".to_string()),
            device_authorization_url: (method == Some(Method::DeviceCode)).then(|| "https://auth.example/device".to_string()),
            token_url: Some(TOKEN_URL.into()),
            revoke_url: Some("https://auth.example/revoke".into()),
        },
        allowed_hosts: vec!["auth.example".into()],
        client_id: Some("my-client-id".into()),
        client_secret_ref: None,
        scopes: vec!["read".into(), "write".into()],
        secret_ref: SecretRef("accounts/example/main".into()),
        timeout_s: Some(60),
    }
}

fn stored(store: &MemoryStore, at: &str) -> Option<Tokens> {
    store.get(&SecretRef(at.into())).ok().flatten().and_then(|v| Tokens::from_bytes(v.expose()))
}

fn put_tokens(store: &MemoryStore, refresh: Option<&str>) {
    let t = Tokens { access_token: "OLD-ACCESS".into(), refresh_token: refresh.map(str::to_string), scope: Some("read".into()), expires_utc: None };
    store.put(&SecretRef("accounts/example/main".into()), &SecretValue::new(t.to_bytes().unwrap_or_default()).unwrap_or_else(unreachable_value)).unwrap_or(());
}

fn unreachable_value() -> SecretValue {
    SecretValue::new(b"x".to_vec()).unwrap_or_else(|| unreachable!())
}

/// No secret text may be in any event the program wrote.
fn assert_no_secrets(events: &[Event], secrets: &[&str]) {
    let all: String = events.iter().map(Event::to_line).collect::<Vec<_>>().join("\n");
    for s in secrets {
        assert!(!all.contains(s), "{s} leaked into the events: {all}");
    }
}

fn run_with(req: &Request, listener: Option<TcpListener>, http: &FakeHttp, store: &dyn SecretStore, clock: &dyn Clock) -> (Result<(), Failure>, Vec<Event>) {
    let events = RefCell::new(Vec::new());
    let emit = |e: Event| events.borrow_mut().push(e);
    let deps = Deps { http, store, rng: &CountingRandom::default(), clock, emit: &emit };
    let result = run(req, listener, &deps);
    (result, events.into_inner())
}

// ---- token answers ------------------------------------------------------------------------------

#[test]
fn a_token_answer_is_read_strictly() {
    let t = parse_token_response(TOKEN_BODY.as_bytes(), 1_000_000).expect("token");
    assert_eq!(t.access_token, "ACCESS-TOKEN-1");
    assert_eq!(t.refresh_token.as_deref(), Some("REFRESH-TOKEN-1"));
    assert_eq!(t.scopes(), vec!["read", "write"]);
    assert_eq!(t.expires_utc.as_deref(), Some("1970-01-12T14:46:40Z"));
    assert!(!format!("{t:?}").contains("ACCESS-TOKEN-1"), "Debug shows no token");
    for bad in [
        r#"{"access_token":"a","token_type":"mac"}"#,
        r#"{"access_token":"","token_type":"bearer"}"#,
        r#"{"access_token":"a b","token_type":"bearer"}"#,
        r#"{"token_type":"bearer"}"#,
        r#"{"access_token":"a","token_type":"bearer","refresh_token":"x y"}"#,
        "not json",
    ] {
        assert_eq!(parse_token_response(bad.as_bytes(), 0).err(), Some(ErrorCode::InvalidResponse), "{bad}");
    }
}

// ---- oauth2_pkce through a real loopback connection ----------------------------------------------

fn param(url: &str, name: &str) -> String {
    let key = format!("{name}=");
    let start = url.find(&key).map_or(0, |i| i + key.len());
    url[start..].split('&').next().unwrap_or_default().to_string()
}

/// The browser: waits for the address, then sends `requests` (path and query) one by one.
fn browser(rx: mpsc::Receiver<String>, make: impl FnOnce(&str, &str) -> Vec<String> + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let Ok(url) = rx.recv_timeout(Duration::from_secs(10)) else { return };
        let state = param(&url, "state");
        let redirect = param(&url, "redirect_uri");
        let port = redirect.split("%3A").nth(2).and_then(|p| p.split("%2F").next()).unwrap_or("0").to_string();
        for target in make(&state, &port) {
            if let Ok(mut s) = TcpStream::connect(format!("127.0.0.1:{port}")) {
                let _ = s.set_read_timeout(Some(Duration::from_secs(3)));
                let _ = write!(s, "GET {target} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n");
                let mut out = Vec::new();
                let _ = s.read_to_end(&mut out);
            }
        }
    })
}

fn pkce_run(
    make: impl FnOnce(&str, &str) -> Vec<String> + Send + 'static,
    http: &FakeHttp,
    store: &dyn SecretStore,
    timeout: u32,
) -> (Result<(), Failure>, Vec<Event>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener");
    let (tx, rx) = mpsc::channel();
    let b = browser(rx, make);
    let mut req = request(Op::Login, Some(Method::Oauth2Pkce));
    req.timeout_s = Some(timeout);
    let events = RefCell::new(Vec::new());
    let emit = |e: Event| {
        if let Event::OpenUrl { url } = &e {
            let _ = tx.send(url.clone());
        }
        events.borrow_mut().push(e);
    };
    let deps = Deps { http, store, rng: &CountingRandom::default(), clock: &SystemClock, emit: &emit };
    let result = run(&req, Some(listener), &deps);
    drop(tx);
    let _ = b.join();
    (result, events.into_inner())
}

#[test]
fn pkce_login_stores_the_token_and_leaks_nothing() {
    let http = FakeHttp::with(vec![reply(200, TOKEN_BODY)]);
    let store = MemoryStore::default();
    let (r, events) = pkce_run(|state, _| vec![format!("/cb?code=THE-CODE-42&state={state}")], &http, &store, 10);
    assert_eq!(r, Ok(()));
    let t = stored(&store, "accounts/example/main").expect("stored");
    assert_eq!((t.access_token.as_str(), t.refresh_token.as_deref()), ("ACCESS-TOKEN-1", Some("REFRESH-TOKEN-1")));
    // the exchange: the code, the verifier whose S256 is the challenge of the address, no redirect
    let url = events.iter().find_map(|e| if let Event::OpenUrl { url } = e { Some(url.clone()) } else { None }).expect("open_url");
    assert!(url.starts_with("https://auth.example/authorize?response_type=code"));
    let verifier = http.field(0, "code_verifier").expect("verifier");
    assert_eq!(s256_challenge(&verifier), param(&url, "code_challenge"));
    assert_eq!(http.field(0, "code").as_deref(), Some("THE-CODE-42"));
    assert_eq!(http.field(0, "grant_type").as_deref(), Some("authorization_code"));
    assert_eq!(http.field(0, "client_id").as_deref(), Some("my-client-id"));
    assert!(matches!(events.last(), Some(Event::Done { scopes, .. }) if scopes == &["read".to_string(), "write".to_string()]));
    assert_no_secrets(&events, &["THE-CODE-42", &verifier, "ACCESS-TOKEN-1", "REFRESH-TOKEN-1"]);
    // the `state` is in the address the browser opens (it must be), and nowhere else
    let others: Vec<Event> = events.iter().filter(|e| !matches!(e, Event::OpenUrl { .. })).cloned().collect();
    assert_no_secrets(&others, &[&param(&url, "state")]);
}

#[test]
fn pkce_a_wrong_state_stops_at_once_and_exchanges_nothing() {
    let http = FakeHttp::default();
    let (r, events) = pkce_run(|_, _| vec!["/cb?code=C&state=WRONG".into()], &http, &MemoryStore::default(), 10);
    assert_eq!(r.err().map(|f| f.code), Some(ErrorCode::StateMismatch));
    assert!(http.calls.borrow().is_empty());
    assert_no_secrets(&events, &["WRONG"]);
}

#[test]
fn pkce_denied_by_the_user() {
    let http = FakeHttp::default();
    let (r, _) = pkce_run(|state, _| vec![format!("/cb?error=access_denied&state={state}")], &http, &MemoryStore::default(), 10);
    assert_eq!(r.err().map(|f| f.code), Some(ErrorCode::Denied));
    assert!(http.calls.borrow().is_empty());
}

#[test]
fn pkce_a_stray_request_does_not_end_the_wait() {
    let http = FakeHttp::with(vec![reply(200, TOKEN_BODY)]);
    let store = MemoryStore::default();
    let (r, _) = pkce_run(|state, _| vec!["/other".into(), "/favicon.ico".into(), format!("/cb?code=C2&state={state}")], &http, &store, 10);
    assert_eq!(r, Ok(()));
    assert_eq!(http.field(0, "code").as_deref(), Some("C2"));
}

#[test]
fn pkce_without_an_answer_times_out() {
    let http = FakeHttp::default();
    let (r, _) = pkce_run(|_, _| Vec::new(), &http, &MemoryStore::default(), 1);
    assert_eq!(r.err().map(|f| f.code), Some(ErrorCode::Timeout));
    assert_eq!(exit_code(ErrorCode::Timeout), 4);
}

#[test]
fn pkce_a_dead_random_source_is_an_error_not_a_weak_secret() {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("listener");
    let http = FakeHttp::default();
    let events = RefCell::new(Vec::new());
    let emit = |e: Event| events.borrow_mut().push(e);
    let store = MemoryStore::default();
    let deps = Deps { http: &http, store: &store, rng: &DeadRandom, clock: &SystemClock, emit: &emit };
    let r = run(&request(Op::Login, Some(Method::Oauth2Pkce)), Some(listener), &deps);
    assert_eq!(r.err().map(|f| f.code), Some(ErrorCode::RefusedByPolicy));
    assert!(events.borrow().is_empty(), "no address was offered");
}

#[test]
fn a_provider_failure_and_a_bad_token_are_refused_without_the_body() {
    for (status, body, code) in [
        (400, r#"{"error":"invalid_grant","error_description":"SECRET-DETAIL"}"#, ErrorCode::ProviderError),
        (400, r#"{"error":"access_denied"}"#, ErrorCode::Denied),
        (200, r#"{"access_token":"T","token_type":"mac"}"#, ErrorCode::InvalidResponse),
        (500, "SECRET-DETAIL", ErrorCode::ProviderError),
    ] {
        let http = FakeHttp::with(vec![reply(status, body)]);
        let (r, events) = pkce_run(|state, _| vec![format!("/cb?code=C&state={state}")], &http, &MemoryStore::default(), 10);
        let f = r.expect_err("failure");
        assert_eq!(f.code, code, "{body}");
        assert!(!f.message.contains("SECRET-DETAIL"));
        assert_no_secrets(&events, &["SECRET-DETAIL"]);
    }
}

// ---- device_code ------------------------------------------------------------------------------------

const DEVICE_BODY: &str =
    r#"{"device_code":"DEVICE-CODE-9","user_code":"WDJB-MJHT","verification_uri":"https://auth.example/activate","expires_in":600,"interval":5}"#;

#[test]
fn device_login_polls_until_the_user_approves() {
    let http = FakeHttp::with(vec![
        reply(200, DEVICE_BODY),
        reply(400, r#"{"error":"authorization_pending"}"#),
        reply(400, r#"{"error":"slow_down"}"#),
        reply(200, TOKEN_BODY),
    ]);
    let store = MemoryStore::default();
    let clock = FakeClock(Cell::new(1_000_000));
    let (r, events) = run_with(&request(Op::Login, Some(Method::DeviceCode)), None, &http, &store, &clock);
    assert_eq!(r, Ok(()));
    assert!(events.iter().any(|e| matches!(e, Event::DeviceCode { user_code, .. } if user_code == "WDJB-MJHT")));
    assert_eq!(http.calls.borrow().len(), 4);
    assert_eq!(http.field(1, "device_code").as_deref(), Some("DEVICE-CODE-9"));
    assert_eq!(http.field(1, "grant_type").as_deref(), Some("urn:ietf:params:oauth:grant-type:device_code"));
    assert!(stored(&store, "accounts/example/main").is_some());
    assert_no_secrets(&events, &["DEVICE-CODE-9", "ACCESS-TOKEN-1", "REFRESH-TOKEN-1"]);
}

#[test]
fn device_login_denied_expired_and_timed_out() {
    for (answer, code) in [
        (r#"{"error":"access_denied"}"#, ErrorCode::Denied),
        (r#"{"error":"expired_token"}"#, ErrorCode::Timeout),
        (r#"{"error":"server_error"}"#, ErrorCode::ProviderError),
    ] {
        let http = FakeHttp::with(vec![reply(200, DEVICE_BODY), reply(400, answer)]);
        let (r, _) = run_with(&request(Op::Login, Some(Method::DeviceCode)), None, &http, &MemoryStore::default(), &FakeClock(Cell::new(0)));
        assert_eq!(r.err().map(|f| f.code), Some(code), "{answer}");
    }
    // the approval never comes: the flow ends at timeout_s
    let mut replies = vec![reply(200, DEVICE_BODY)];
    replies.extend((0..10).map(|_| reply(400, r#"{"error":"authorization_pending"}"#)));
    let http = FakeHttp::with(replies);
    let mut req = request(Op::Login, Some(Method::DeviceCode));
    req.timeout_s = Some(12);
    let (r, _) = run_with(&req, None, &http, &MemoryStore::default(), &FakeClock(Cell::new(0)));
    assert_eq!(r.err().map(|f| f.code), Some(ErrorCode::Timeout));
    assert!(http.calls.borrow().len() <= 4, "polled at the interval only");
}

// ---- refresh and revoke --------------------------------------------------------------------------------

#[test]
fn refresh_replaces_the_token_and_keeps_what_the_provider_omits() {
    let store = MemoryStore::default();
    put_tokens(&store, Some("OLD-REFRESH"));
    let http = FakeHttp::with(vec![reply(200, r#"{"access_token":"NEW-ACCESS","token_type":"bearer","expires_in":60}"#)]);
    let (r, events) = run_with(&request(Op::Refresh, None), None, &http, &store, &FakeClock(Cell::new(5_000)));
    assert_eq!(r, Ok(()));
    assert_eq!(http.field(0, "refresh_token").as_deref(), Some("OLD-REFRESH"));
    assert_eq!(http.field(0, "grant_type").as_deref(), Some("refresh_token"));
    let t = stored(&store, "accounts/example/main").expect("stored");
    assert_eq!((t.access_token.as_str(), t.refresh_token.as_deref(), t.scope.as_deref()), ("NEW-ACCESS", Some("OLD-REFRESH"), Some("read")));
    assert_no_secrets(&events, &["OLD-REFRESH", "NEW-ACCESS"]);
}

#[test]
fn a_failed_refresh_keeps_the_old_token() {
    let store = MemoryStore::default();
    put_tokens(&store, Some("OLD-REFRESH"));
    let http = FakeHttp::with(vec![reply(400, r#"{"error":"invalid_grant"}"#)]);
    let (r, _) = run_with(&request(Op::Refresh, None), None, &http, &store, &FakeClock(Cell::new(0)));
    assert_eq!(r.err().map(|f| f.code), Some(ErrorCode::ProviderError));
    assert_eq!(stored(&store, "accounts/example/main").map(|t| t.access_token), Some("OLD-ACCESS".to_string()));
}

#[test]
fn refresh_without_a_stored_sign_in_or_refresh_token_is_denied() {
    for tokens in [None, Some(None)] {
        let store = MemoryStore::default();
        if let Some(r) = tokens {
            put_tokens(&store, r);
        }
        let http = FakeHttp::default();
        let (r, _) = run_with(&request(Op::Refresh, None), None, &http, &store, &FakeClock(Cell::new(0)));
        assert_eq!(r.err().map(|f| f.code), Some(ErrorCode::Denied));
        assert!(http.calls.borrow().is_empty());
    }
}

#[test]
fn revoke_calls_the_provider_and_always_clears_the_local_secret() {
    for provider_answer in [reply(200, "{}"), reply(500, "oops"), Err(ErrorCode::ProviderError)] {
        let store = MemoryStore::default();
        put_tokens(&store, Some("OLD-REFRESH"));
        let http = FakeHttp::with(vec![provider_answer]);
        let (r, events) = run_with(&request(Op::Revoke, None), None, &http, &store, &FakeClock(Cell::new(0)));
        assert_eq!(r, Ok(()));
        assert_eq!(http.field(0, "token").as_deref(), Some("OLD-REFRESH"));
        assert!(stored(&store, "accounts/example/main").is_none());
        assert!(matches!(events.last(), Some(Event::Done { .. })));
    }
    // nothing stored: nothing to revoke at the provider, still done
    let http = FakeHttp::default();
    let (r, _) = run_with(&request(Op::Revoke, None), None, &http, &MemoryStore::default(), &FakeClock(Cell::new(0)));
    assert_eq!(r, Ok(()));
    assert!(http.calls.borrow().is_empty());
}

// ---- the secret store ----------------------------------------------------------------------------------

#[test]
fn without_a_secret_store_the_login_fails_and_keeps_nothing_else() {
    let http = FakeHttp::with(vec![reply(200, DEVICE_BODY), reply(200, TOKEN_BODY)]);
    let (r, events) = run_with(&request(Op::Login, Some(Method::DeviceCode)), None, &http, &NoStore, &FakeClock(Cell::new(0)));
    let f = r.expect_err("failure");
    assert_eq!(f.code, ErrorCode::NoSecretStore);
    assert_no_secrets(&events, &["ACCESS-TOKEN-1", "REFRESH-TOKEN-1"]);
    assert!(!f.message.contains("TOKEN"));
}

#[test]
fn a_client_secret_is_read_from_the_store_and_sent_but_never_shown() {
    let store = MemoryStore::default();
    store.put(&SecretRef("accounts/example/client".into()), &SecretValue::new(b"CLIENT-SECRET-7".to_vec()).expect("value")).expect("put");
    put_tokens(&store, Some("OLD-REFRESH"));
    let mut req = request(Op::Refresh, None);
    req.client_secret_ref = Some(SecretRef("accounts/example/client".into()));
    let http = FakeHttp::with(vec![reply(200, TOKEN_BODY)]);
    let (r, events) = run_with(&req, None, &http, &store, &FakeClock(Cell::new(0)));
    assert_eq!(r, Ok(()));
    assert_eq!(http.field(0, "client_secret").as_deref(), Some("CLIENT-SECRET-7"));
    assert_no_secrets(&events, &["CLIENT-SECRET-7"]);
    // a missing client secret is a request problem, not a silent sign-in without it
    req.client_secret_ref = Some(SecretRef("accounts/example/none".into()));
    let (r, _) = run_with(&req, None, &FakeHttp::default(), &store, &FakeClock(Cell::new(0)));
    assert_eq!(r.err().map(|f| f.code), Some(ErrorCode::InvalidRequest));
}

#[test]
fn every_failure_has_a_fixed_exit_status() {
    assert_eq!(exit_code(ErrorCode::InvalidRequest), 2);
    assert_eq!(exit_code(ErrorCode::NotConfined), 3);
    assert_eq!(exit_code(ErrorCode::Cancelled), 4);
    for c in [
        ErrorCode::Denied,
        ErrorCode::ProviderError,
        ErrorCode::StateMismatch,
        ErrorCode::NoSecretStore,
        ErrorCode::RefusedByPolicy,
        ErrorCode::InvalidResponse,
    ] {
        assert_eq!(exit_code(c), 1);
    }
}
