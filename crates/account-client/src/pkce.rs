//! The PKCE core of `oauth2_pkce` (RFC 7636, CFA4-ACCOUNT-001 §5.1 steps 2–4): the verifier and
//! challenge, the `state`, the authorization address and the strict reader of the one loopback
//! request. No network and no operating-system call: the random source is a trait, so the logic is
//! tested without it. A secret (`code_verifier`, `state`, `code`) never appears in an error text or
//! in `Debug` output.

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use sha2::{Digest, Sha256};
use std::fmt;

/// Random bytes in a `code_verifier` (86 base64url characters; RFC 7636 allows 43–128).
pub const VERIFIER_BYTES: usize = 64;
/// Random bytes in a `state`.
pub const STATE_BYTES: usize = 32;
/// The longest request head that is read.
pub const MAX_HEAD: usize = 8 * 1024;
/// The most header lines accepted.
pub const MAX_HEADERS: usize = 32;
/// The longest `code` accepted from the provider.
pub const MAX_CODE: usize = 2048;

/// The system random source. A failure is an error: there is no weaker fallback.
pub trait RandomSource {
    fn fill(&self, buf: &mut [u8]) -> Result<(), RandomError>;
}

/// The random source failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RandomError;

impl fmt::Display for RandomError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("the system random source failed")
    }
}

/// A secret text: printed as `<secret>`, compared in constant time.
#[derive(Clone)]
pub struct Secret(String);

impl Secret {
    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<secret>")
    }
}

/// A verifier with its S256 challenge.
#[derive(Clone, Debug)]
pub struct Pkce {
    pub verifier: Secret,
    pub challenge: String,
}

/// `BASE64URL(SHA256(ASCII(verifier)))` (RFC 7636 §4.2).
pub fn s256_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn random_text(rng: &dyn RandomSource, n: usize) -> Result<String, RandomError> {
    let mut buf = vec![0u8; n];
    rng.fill(&mut buf)?;
    // an all-zero answer is what a broken source returns: refuse it
    if buf.iter().all(|b| *b == 0) {
        return Err(RandomError);
    }
    Ok(URL_SAFE_NO_PAD.encode(buf))
}

impl Pkce {
    pub fn generate(rng: &dyn RandomSource) -> Result<Pkce, RandomError> {
        let verifier = random_text(rng, VERIFIER_BYTES)?;
        let challenge = s256_challenge(&verifier);
        Ok(Pkce { verifier: Secret(verifier), challenge })
    }
}

/// A fresh `state`.
pub fn new_state(rng: &dyn RandomSource) -> Result<Secret, RandomError> {
    random_text(rng, STATE_BYTES).map(Secret)
}

/// Constant-time equality of two texts (the length is not secret).
pub fn ct_eq(a: &str, b: &str) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn pct_encode(s: &str, out: &mut String) {
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
}

/// The authorization address: `base` (an `https` address without a query or fragment) plus the
/// parameters of §5.1 step 3. `None` when `base` is not such an address.
pub fn authorization_url(base: &str, client_id: &str, redirect_uri: &str, scope: &str, state: &Secret, challenge: &str) -> Option<String> {
    if !base.starts_with("https://") || base.contains(['?', '#']) || base.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return None;
    }
    let mut url = String::from(base);
    let mut sep = '?';
    let params = [
        ("response_type", "code"),
        ("client_id", client_id),
        ("redirect_uri", redirect_uri),
        ("scope", scope),
        ("state", state.expose()),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
    ];
    for (k, v) in params {
        if k == "scope" && v.is_empty() {
            continue;
        }
        url.push(sep);
        sep = '&';
        url.push_str(k);
        url.push('=');
        pct_encode(v, &mut url);
    }
    Some(url)
}

/// What the one loopback request meant.
#[derive(Debug)]
pub enum Callback {
    /// A valid request carrying the authorization code.
    Code(Secret),
    /// The provider answered `error=…` (the user said no, or the provider refused).
    Denied,
    /// The `state` differs: the flow stops at once.
    StateMismatch,
    /// Not the expected request: answer 400, close, and keep waiting if there is time.
    Rejected(Reject),
}

/// Why a request was rejected (no secret text in it).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reject {
    TooLong,
    TooManyHeaders,
    NotUtf8,
    BadRequestLine,
    BadPath,
    BadHost,
    MissingHost,
    BadQuery,
    DuplicateParam,
    MissingParam,
    CodeTooLong,
}

fn percent_decode(s: &str) -> Option<String> {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'%' => {
                let h = s.get(i + 1..i + 3)?;
                out.push(u8::from_str_radix(h, 16).ok()?);
                i += 3;
            }
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            c => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8(out).ok()
}

/// Reads one request head (everything up to and including the blank line) strictly: `GET /cb?…`
/// only, a `Host` of exactly `127.0.0.1:<port>`, at most [`MAX_HEAD`] bytes and [`MAX_HEADERS`]
/// headers, a bare `\n` or a stray `\r` refused (no request smuggling), every parameter at most
/// once.
pub fn parse_callback(head: &[u8], port: u16, expected_state: &Secret) -> Callback {
    use Reject::*;
    let rej = |r| Callback::Rejected(r);
    if head.len() > MAX_HEAD {
        return rej(TooLong);
    }
    let Ok(text) = std::str::from_utf8(head) else { return rej(NotUtf8) };
    let Some(text) = text.strip_suffix("\r\n\r\n") else { return rej(BadRequestLine) };
    let mut lines = text.split("\r\n");
    let Some(request_line) = lines.next() else { return rej(BadRequestLine) };
    let headers: Vec<&str> = lines.collect();
    if headers.len() > MAX_HEADERS {
        return rej(TooManyHeaders);
    }
    // a lone CR or LF anywhere is a smuggling attempt
    if text.replace("\r\n", "").contains(['\r', '\n']) {
        return rej(BadRequestLine);
    }
    let parts: Vec<&str> = request_line.split(' ').collect();
    let [method, target, version] = parts[..] else { return rej(BadRequestLine) };
    if method != "GET" || !matches!(version, "HTTP/1.1" | "HTTP/1.0") {
        return rej(BadRequestLine);
    }
    let Some((path, query)) = target.split_once('?') else { return rej(BadPath) };
    if path != "/cb" {
        return rej(BadPath);
    }
    let mut host: Option<&str> = None;
    for h in &headers {
        let Some((name, value)) = h.split_once(':') else { return rej(BadRequestLine) };
        if name.eq_ignore_ascii_case("host") {
            if host.is_some() {
                return rej(BadHost);
            }
            host = Some(value.trim());
        }
    }
    let Some(host) = host else { return rej(MissingHost) };
    if host != format!("127.0.0.1:{port}") {
        return rej(BadHost);
    }
    let (mut code, mut state, mut error) = (None, None, None);
    for pair in query.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        let (Some(k), Some(v)) = (percent_decode(k), percent_decode(v)) else { return rej(BadQuery) };
        let slot = match k.as_str() {
            "code" => &mut code,
            "state" => &mut state,
            "error" => &mut error,
            _ => continue,
        };
        if slot.replace(v).is_some() {
            return rej(DuplicateParam);
        }
    }
    let Some(state) = state else { return rej(MissingParam) };
    if !ct_eq(&state, expected_state.expose()) {
        return Callback::StateMismatch;
    }
    if error.is_some() {
        return Callback::Denied;
    }
    match code {
        None => rej(MissingParam),
        Some(c) if c.is_empty() => rej(MissingParam),
        Some(c) if c.len() > MAX_CODE => rej(CodeTooLong),
        Some(c) => Callback::Code(Secret(c)),
    }
}

#[cfg(test)]
mod tests;
