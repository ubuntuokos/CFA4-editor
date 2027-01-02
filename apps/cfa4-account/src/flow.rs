//! The four requests of CFA4-ACCOUNT-001 §5 (`login` with PKCE or device code, `refresh`,
//! `revoke`), written against traits (HTTP, secret store, random source, clock) so the whole flow,
//! including the loopback redirect, is tested without the network. An error text is a fixed
//! sentence: no response body, token, code, verifier, `state` or `client_id` is ever part of it.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::time::Duration;

use cfa4_account_client::device::{Answer, DeviceFlow, Next, answer_from_error, parse_device_response};
use cfa4_account_client::pkce::{Callback, MAX_HEAD, Pkce, RandomSource, Secret, authorization_url, new_state, parse_callback};
use cfa4_account_client::secret::{SecretStore, SecretValue};
use cfa4_account_client::{ErrorCode, Event, Method, Op, Request};

use crate::http::{Http, Reply};
use crate::token::{Tokens, error_field, parse_token_response};

/// The time source, so a test does not wait.
pub trait Clock {
    /// Unix time in seconds.
    fn now(&self) -> u64;
    fn sleep(&self, d: Duration);
}

/// The system clock.
pub struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> u64 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
    }
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

/// Why a request failed: the closed code and a fixed sentence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Failure {
    pub code: ErrorCode,
    pub message: &'static str,
}

fn fail(code: ErrorCode, message: &'static str) -> Failure {
    Failure { code, message }
}

/// What the flows work with.
pub struct Deps<'a> {
    pub http: &'a dyn Http,
    pub store: &'a dyn SecretStore,
    pub rng: &'a dyn RandomSource,
    pub clock: &'a dyn Clock,
    pub emit: &'a dyn Fn(Event),
}

/// The exit status of a failure (plan §4).
pub fn exit_code(code: ErrorCode) -> u8 {
    use cfa4_account_client::exit;
    match code {
        ErrorCode::InvalidRequest => exit::BAD_REQUEST,
        ErrorCode::NotConfined => exit::NOT_CONFINED,
        ErrorCode::Timeout | ErrorCode::Cancelled => exit::CANCELLED,
        _ => exit::FAILED,
    }
}

/// Runs one validated request. `listener` is the loopback listener bound before the process
/// confined itself (needed by `oauth2_pkce` only).
pub fn run(req: &Request, listener: Option<TcpListener>, d: &Deps<'_>) -> Result<(), Failure> {
    match req.op {
        Op::Login => match req.method {
            Some(Method::Oauth2Pkce) => login_pkce(req, listener, d),
            Some(Method::DeviceCode) => login_device(req, d),
            None => Err(fail(ErrorCode::InvalidRequest, "a login needs a method")),
        },
        Op::Refresh => refresh(req, d),
        Op::Revoke => revoke(req, d),
    }
}

fn done(d: &Deps<'_>, t: &Tokens) {
    (d.emit)(Event::Done { account_label: None, scopes: t.scopes(), expires_utc: t.expires_utc.clone() });
}

fn store_failure(e: cfa4_account_client::secret::SecretError) -> Failure {
    fail(e.code(), "the secret store refused the call")
}

fn save(req: &Request, d: &Deps<'_>, t: &Tokens) -> Result<(), Failure> {
    let value = t.to_bytes().and_then(SecretValue::new).ok_or(fail(ErrorCode::InvalidResponse, "the token cannot be stored"))?;
    d.store.put(&req.secret_ref, &value).map_err(store_failure)
}

fn client_secret(req: &Request, d: &Deps<'_>) -> Result<Option<String>, Failure> {
    let Some(r) = &req.client_secret_ref else { return Ok(None) };
    match d.store.get(r).map_err(store_failure)? {
        Some(v) => String::from_utf8(v.expose().to_vec()).map(Some).map_err(|_| fail(ErrorCode::InvalidRequest, "the client secret is not text")),
        None => Err(fail(ErrorCode::InvalidRequest, "the client secret is not stored")),
    }
}

/// Posts a form and reads a successful token answer.
fn exchange(d: &Deps<'_>, url: &str, form: &[(&str, &str)]) -> Result<Tokens, Failure> {
    let reply = d.http.post_form(url, form).map_err(|c| fail(c, "the provider could not be reached or answered badly"))?;
    if reply.status != 200 {
        let code = match error_field(&reply.body).as_deref() {
            Some("access_denied") => ErrorCode::Denied,
            _ => ErrorCode::ProviderError,
        };
        return Err(fail(code, "the provider refused the request"));
    }
    parse_token_response(&reply.body, d.clock.now()).map_err(|c| fail(c, "the provider's answer is not a usable token"))
}

fn url_of(u: &Option<String>) -> Result<&str, Failure> {
    u.as_deref().ok_or(fail(ErrorCode::InvalidRequest, "an endpoint is missing"))
}

fn client_id_of(req: &Request) -> Result<&str, Failure> {
    req.client_id.as_deref().ok_or(fail(ErrorCode::InvalidRequest, "client_id is missing"))
}

// ---- oauth2_pkce ----------------------------------------------------------------------------

const PAGE: &str = "<!doctype html><meta charset=utf-8><title>CFA4</title><p>You can return to CFA4 now.";
const PAGE_DENIED: &str = "<!doctype html><meta charset=utf-8><title>CFA4</title><p>The sign-in was not completed. You can close this tab.";

fn respond(stream: &mut TcpStream, status: &str, body: &str) {
    let text = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(text.as_bytes());
    let _ = stream.flush();
}

/// Reads up to the end of the request head (at most [`MAX_HEAD`] bytes); `None` when it never ends.
fn read_head(stream: &mut TcpStream) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    let mut buf = [0u8; 1024];
    while head.len() <= MAX_HEAD {
        let n = stream.read(&mut buf).ok().filter(|n| *n > 0)?;
        head.extend_from_slice(buf.get(..n)?);
        if let Some(end) = head.windows(4).position(|w| w == b"\r\n\r\n") {
            head.truncate(end + 4);
            return Some(head);
        }
    }
    Some(head)
}

fn wait_callback(listener: &TcpListener, port: u16, state: &Secret, deadline: u64, d: &Deps<'_>) -> Result<Secret, Failure> {
    listener.set_nonblocking(true).map_err(|_| fail(ErrorCode::InvalidRequest, "the loopback listener is unusable"))?;
    loop {
        if d.clock.now() >= deadline {
            return Err(fail(ErrorCode::Timeout, "no answer arrived in time"));
        }
        let mut stream = match listener.accept() {
            Ok((s, _)) => s,
            Err(_) => {
                d.clock.sleep(Duration::from_millis(50));
                continue;
            }
        };
        let _ = stream.set_nonblocking(false);
        let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
        let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
        let Some(head) = read_head(&mut stream) else {
            respond(&mut stream, "400 Bad Request", "Bad request");
            continue;
        };
        match parse_callback(&head, port, state) {
            Callback::Code(c) => {
                respond(&mut stream, "200 OK", PAGE);
                return Ok(c);
            }
            Callback::Denied => {
                respond(&mut stream, "200 OK", PAGE_DENIED);
                return Err(fail(ErrorCode::Denied, "the provider reported that the sign-in was denied"));
            }
            Callback::StateMismatch => {
                respond(&mut stream, "400 Bad Request", "Bad request");
                return Err(fail(ErrorCode::StateMismatch, "the answer does not belong to this sign-in"));
            }
            Callback::Rejected(_) => respond(&mut stream, "400 Bad Request", "Bad request"),
        }
    }
}

fn login_pkce(req: &Request, listener: Option<TcpListener>, d: &Deps<'_>) -> Result<(), Failure> {
    let listener = listener.ok_or(fail(ErrorCode::InvalidRequest, "the loopback listener is missing"))?;
    let port = listener.local_addr().map_err(|_| fail(ErrorCode::InvalidRequest, "the loopback listener is unusable"))?.port();
    let redirect = format!("http://127.0.0.1:{port}/cb");
    let client_id = client_id_of(req)?;
    let secret = client_secret(req, d)?;
    let pkce = Pkce::generate(d.rng).map_err(|_| fail(ErrorCode::RefusedByPolicy, "the system random source failed"))?;
    let state = new_state(d.rng).map_err(|_| fail(ErrorCode::RefusedByPolicy, "the system random source failed"))?;
    let url = authorization_url(url_of(&req.endpoints.authorize_url)?, client_id, &redirect, &req.scopes.join(" "), &state, &pkce.challenge)
        .ok_or(fail(ErrorCode::InvalidRequest, "the authorization address is unusable"))?;
    (d.emit)(Event::OpenUrl { url });
    (d.emit)(Event::Waiting);
    let deadline = d.clock.now().saturating_add(u64::from(req.timeout()));
    let code = wait_callback(&listener, port, &state, deadline, d)?;
    drop(listener);
    (d.emit)(Event::Progress { step: "exchange".into() });
    let mut form: Vec<(&str, &str)> = vec![
        ("grant_type", "authorization_code"),
        ("code", code.expose()),
        ("redirect_uri", &redirect),
        ("client_id", client_id),
        ("code_verifier", pkce.verifier.expose()),
    ];
    if let Some(s) = &secret {
        form.push(("client_secret", s));
    }
    let tokens = exchange(d, url_of(&req.endpoints.token_url)?, &form)?;
    save(req, d, &tokens)?;
    done(d, &tokens);
    Ok(())
}

// ---- device_code ----------------------------------------------------------------------------

fn login_device(req: &Request, d: &Deps<'_>) -> Result<(), Failure> {
    let client_id = client_id_of(req)?;
    let secret = client_secret(req, d)?;
    let scope = req.scopes.join(" ");
    let mut form: Vec<(&str, &str)> = vec![("client_id", client_id)];
    if !scope.is_empty() {
        form.push(("scope", &scope));
    }
    let reply: Reply = d
        .http
        .post_form(url_of(&req.endpoints.device_authorization_url)?, &form)
        .map_err(|c| fail(c, "the provider could not be reached or answered badly"))?;
    if reply.status != 200 {
        return Err(fail(ErrorCode::ProviderError, "the provider refused the request"));
    }
    let code = parse_device_response(&reply.body).map_err(|c| fail(c, "the provider's answer is not a usable device code"))?;
    (d.emit)(Event::DeviceCode { user_code: code.user_code.clone(), verification_uri: code.verification_uri.clone(), expires_in: code.expires_in });
    (d.emit)(Event::Waiting);
    let mut flow = DeviceFlow::new(d.clock.now(), &code, u64::from(req.timeout()));
    let mut next = flow.first();
    let tokens = loop {
        let at = match next {
            Next::Stop(c) => return Err(fail(c, "the device sign-in did not complete")),
            Next::Done => return Err(fail(ErrorCode::ProviderError, "the device sign-in ended without a token")),
            Next::PollAt(t) => t,
        };
        while d.clock.now() < at {
            d.clock.sleep(Duration::from_millis(200));
        }
        let mut poll: Vec<(&str, &str)> =
            vec![("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("device_code", code.device_code()), ("client_id", client_id)];
        if let Some(s) = &secret {
            poll.push(("client_secret", s));
        }
        let reply = d.http.post_form(url_of(&req.endpoints.token_url)?, &poll).map_err(|c| fail(c, "the provider could not be reached or answered badly"))?;
        if reply.status == 200 {
            let t = parse_token_response(&reply.body, d.clock.now()).map_err(|c| fail(c, "the provider's answer is not a usable token"))?;
            break t;
        }
        let answer = error_field(&reply.body).map_or(Answer::Failed, |e| answer_from_error(&e));
        next = flow.on_answer(d.clock.now(), answer);
    };
    save(req, d, &tokens)?;
    done(d, &tokens);
    Ok(())
}

// ---- refresh and revoke -----------------------------------------------------------------------

fn load(req: &Request, d: &Deps<'_>) -> Result<Option<Tokens>, Failure> {
    match d.store.get(&req.secret_ref).map_err(store_failure)? {
        Some(v) => Tokens::from_bytes(v.expose()).map(Some).ok_or(fail(ErrorCode::InvalidResponse, "the stored sign-in is unreadable")),
        None => Ok(None),
    }
}

fn refresh(req: &Request, d: &Deps<'_>) -> Result<(), Failure> {
    let client_id = client_id_of(req)?;
    let secret = client_secret(req, d)?;
    let old = load(req, d)?.ok_or(fail(ErrorCode::Denied, "there is no stored sign-in"))?;
    let rt = old.refresh_token.clone().ok_or(fail(ErrorCode::Denied, "the stored sign-in has no refresh token"))?;
    let mut form: Vec<(&str, &str)> = vec![("grant_type", "refresh_token"), ("refresh_token", &rt), ("client_id", client_id)];
    if let Some(s) = &secret {
        form.push(("client_secret", s));
    }
    let mut new = exchange(d, url_of(&req.endpoints.token_url)?, &form)?;
    // the provider may omit what did not change
    new.refresh_token = new.refresh_token.or(old.refresh_token);
    new.scope = new.scope.or(old.scope);
    save(req, d, &new)?;
    done(d, &new);
    Ok(())
}

fn revoke(req: &Request, d: &Deps<'_>) -> Result<(), Failure> {
    let stored = load(req, d)?;
    if let (Some(url), Some(t)) = (&req.endpoints.revoke_url, &stored) {
        let token = t.refresh_token.as_deref().unwrap_or(&t.access_token);
        let secret = client_secret(req, d)?;
        let mut form: Vec<(&str, &str)> = vec![("token", token)];
        if let Some(id) = &req.client_id {
            form.push(("client_id", id));
        }
        if let Some(s) = &secret {
            form.push(("client_secret", s));
        }
        // the local state is cleaned whatever the provider answers
        let _ = d.http.post_form(url, &form);
    }
    d.store.delete(&req.secret_ref).map_err(store_failure)?;
    (d.emit)(Event::Done { account_label: None, scopes: Vec::new(), expires_utc: None });
    Ok(())
}

#[cfg(test)]
mod tests;
