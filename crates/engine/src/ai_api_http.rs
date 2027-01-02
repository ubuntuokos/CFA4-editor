//! The HTTP side of the local API (CFA4-DEV-OPENSET-LLM-002 13A.4/13A.5): a small, bounded reader
//! of one request per connection and the mapping of an OpenAI chat request. Every input is hostile:
//! nothing here panics, every size is limited and error texts are fixed strings.

use std::{
    io::{Read, Write},
    net::TcpStream,
    time::{Duration, Instant},
};

use serde_json::{Value, json};

pub(crate) const MAX_HEAD: usize = 16 << 10;
pub(crate) const MAX_BODY: usize = 1 << 20;
const MAX_MESSAGES: usize = 256;
const MAX_DEPTH: usize = 32;
pub(crate) const DEFAULT_MAX_TOKENS: u32 = 1024;
const MAX_TOKENS: u32 = 4096;
/// Longest time for the whole request to arrive.
pub(crate) const IO_TIMEOUT: Duration = Duration::from_secs(10);
/// The only model name the API knows.
pub(crate) const MODEL: &str = "cfa4-local";

/// A refused request: HTTP status, stable code, fixed English text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    pub status: u16,
    pub code: &'static str,
    pub message: &'static str,
}

pub(crate) const fn refusal(status: u16, code: &'static str, message: &'static str) -> Refusal {
    Refusal { status, code, message }
}

const BAD: Refusal = refusal(400, "invalid_request", "the request is not valid");

#[derive(Debug)]
pub(crate) struct Head {
    pub method: String,
    pub path: String,
    headers: Vec<(String, String)>,
}

impl Head {
    /// The value of a header that may appear at most once.
    fn one(&self, name: &str) -> Result<Option<&str>, Refusal> {
        let mut found = self.headers.iter().filter(|(n, _)| n == name).map(|(_, v)| v.as_str());
        let first = found.next();
        if found.next().is_some() { Err(BAD) } else { Ok(first) }
    }
}

/// Parses the request line and the headers (without the closing empty line).
pub(crate) fn parse_head(bytes: &[u8]) -> Result<Head, Refusal> {
    let text = std::str::from_utf8(bytes).map_err(|_| BAD)?;
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (Some(method), Some(path), Some(version), None) = (first.next(), first.next(), first.next(), first.next()) else { return Err(BAD) };
    if !matches!(version, "HTTP/1.1" | "HTTP/1.0") {
        return Err(BAD);
    }
    let mut headers = Vec::new();
    for line in lines.filter(|l| !l.is_empty()) {
        let (name, value) = line.split_once(':').ok_or(BAD)?;
        if name.is_empty() || name.bytes().any(|b| b <= b' ' || b >= 0x7f) {
            return Err(BAD);
        }
        headers.push((name.to_ascii_lowercase(), value.trim().to_owned()));
    }
    Ok(Head { method: method.to_owned(), path: path.to_owned(), headers })
}

/// Comparison whose time does not depend on where the texts differ.
fn same_secret(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    let mut diff = a.len() ^ b.len();
    for (i, x) in b.iter().enumerate() {
        diff |= usize::from(x ^ a.get(i).copied().unwrap_or(0));
    }
    diff == 0
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum Route {
    Models,
    /// With the length of the body still to read.
    Chat(usize),
}

/// Who may ask and for what: `Host`, `Origin`, the key, then the route. Nothing is answered
/// without the key.
pub(crate) fn check(head: &Head, port: u16, key: &str) -> Result<Route, Refusal> {
    let host = head.one("host")?.unwrap_or("");
    if host != format!("127.0.0.1:{port}") && !host.eq_ignore_ascii_case(&format!("localhost:{port}")) {
        return Err(refusal(403, "forbidden", "the Host header is not this server"));
    }
    if head.headers.iter().any(|(n, _)| n == "origin") {
        return Err(refusal(403, "forbidden", "requests from web pages are refused"));
    }
    let given = head.one("authorization")?.and_then(|v| v.strip_prefix("Bearer ")).unwrap_or("");
    if !same_secret(given, key) {
        return Err(refusal(401, "unauthorized", "a valid API key is required"));
    }
    if head.headers.iter().any(|(n, _)| n == "transfer-encoding") {
        return Err(BAD);
    }
    match (head.method.as_str(), head.path.as_str()) {
        ("GET", "/v1/models") => Ok(Route::Models),
        ("POST", "/v1/chat/completions") => {
            let kind = head.one("content-type")?.unwrap_or("").split(';').next().unwrap_or("").trim();
            if !kind.eq_ignore_ascii_case("application/json") {
                return Err(refusal(415, "unsupported_media_type", "Content-Type must be application/json"));
            }
            let length = head.one("content-length")?.filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()));
            let length = length.ok_or(refusal(411, "length_required", "Content-Length is required"))?;
            match length.parse::<usize>() {
                Ok(n) if n <= MAX_BODY => Ok(Route::Chat(n)),
                _ => Err(refusal(413, "too_large", "the request body is too large")),
            }
        }
        _ => Err(refusal(404, "not_found", "no such route")),
    }
}

/// An accepted chat request.
#[derive(Debug, PartialEq)]
pub(crate) struct Chat {
    /// `(role, content)`.
    pub messages: Vec<(&'static str, String)>,
    pub max_tokens: u32,
    pub temperature: Option<f64>,
    pub stream: bool,
}

/// Deepest nesting of arrays and objects, without parsing.
fn depth(body: &[u8]) -> usize {
    let (mut now, mut most, mut string, mut escaped) = (0usize, 0usize, false, false);
    for &b in body {
        if string {
            match b {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => string = false,
                _ => {}
            }
        } else {
            match b {
                b'"' => string = true,
                b'{' | b'[' => {
                    now = now.saturating_add(1);
                    most = most.max(now);
                }
                b'}' | b']' => now = now.saturating_sub(1),
                _ => {}
            }
        }
    }
    most
}

fn content(v: &Value) -> Result<String, Refusal> {
    if let Some(s) = v.as_str() {
        return Ok(s.to_owned());
    }
    let mut out = String::new();
    for part in v.as_array().ok_or(BAD)? {
        match (part["type"].as_str(), part["text"].as_str()) {
            (Some("text"), Some(t)) => out.push_str(t),
            _ => return Err(refusal(400, "unsupported", "only text content is supported")),
        }
    }
    Ok(out)
}

/// The body of `POST /v1/chat/completions`.
pub(crate) fn parse_chat(body: &[u8]) -> Result<Chat, Refusal> {
    const UNSUPPORTED: Refusal = refusal(400, "unsupported", "the request uses a feature this API does not offer");
    if depth(body) > MAX_DEPTH {
        return Err(BAD);
    }
    let v: Value = serde_json::from_slice(body).map_err(|_| BAD)?;
    let o = v.as_object().ok_or(BAD)?;
    let set = |k: &str| o.get(k).filter(|v| !v.is_null());
    if ["tools", "tool_choice", "functions", "function_call", "stop", "audio"].iter().any(|k| set(k).is_some())
        || set("logprobs").is_some_and(|v| v.as_bool() != Some(false))
        || set("response_format").is_some_and(|v| v["type"].as_str() != Some("text"))
        || set("n").is_some_and(|v| v.as_u64() != Some(1))
        || set("top_p").is_some_and(|v| v.as_f64() != Some(1.0))
        || set("modalities").is_some_and(|v| v != &json!(["text"]))
    {
        return Err(UNSUPPORTED);
    }
    match set("model").and_then(Value::as_str) {
        Some(MODEL) => {}
        Some(_) => return Err(refusal(404, "model_not_found", "the only model is cfa4-local")),
        None => return Err(BAD),
    }
    let list = set("messages").and_then(Value::as_array).filter(|l| !l.is_empty() && l.len() <= MAX_MESSAGES).ok_or(BAD)?;
    let mut messages = Vec::with_capacity(list.len());
    for m in list {
        let role = match m["role"].as_str() {
            Some("system") => "system",
            Some("user") => "user",
            Some("assistant") => "assistant",
            _ => return Err(UNSUPPORTED),
        };
        if !m["tool_calls"].is_null() || !m["function_call"].is_null() {
            return Err(UNSUPPORTED);
        }
        messages.push((role, content(&m["content"])?));
    }
    let max_tokens = match set("max_completion_tokens").or_else(|| set("max_tokens")) {
        None => DEFAULT_MAX_TOKENS,
        Some(v) => v.as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| (1..=MAX_TOKENS).contains(n)).ok_or(BAD)?,
    };
    let temperature = match set("temperature") {
        None => None,
        Some(v) => Some(v.as_f64().filter(|t| (0.0..=2.0).contains(t)).ok_or(BAD)?),
    };
    let stream = match set("stream") {
        None => false,
        Some(v) => v.as_bool().ok_or(BAD)?,
    };
    Ok(Chat { messages, max_tokens, temperature, stream })
}

/// Reads one request head; returns it with the body bytes that arrived with it.
pub(crate) fn read_head(s: &mut TcpStream, deadline: Instant) -> Result<(Head, Vec<u8>), Refusal> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        if let Some(end) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = parse_head(buf.get(..end).unwrap_or_default())?;
            let rest = buf.get(end.saturating_add(4)..).unwrap_or_default().to_vec();
            return Ok((head, rest));
        }
        if buf.len() > MAX_HEAD {
            return Err(refusal(431, "too_large", "the request headers are too large"));
        }
        let n = s.read(&mut chunk).map_err(|_| BAD)?;
        if n == 0 || Instant::now() > deadline {
            return Err(BAD);
        }
        buf.extend_from_slice(chunk.get(..n).unwrap_or_default());
    }
}

/// Reads the rest of a body of `length` bytes.
pub(crate) fn read_body(s: &mut TcpStream, mut body: Vec<u8>, length: usize, deadline: Instant) -> Result<Vec<u8>, Refusal> {
    let mut chunk = [0u8; 8192];
    while body.len() < length {
        let n = s.read(&mut chunk).map_err(|_| BAD)?;
        if n == 0 || Instant::now() > deadline {
            return Err(BAD);
        }
        body.extend_from_slice(chunk.get(..n).unwrap_or_default());
    }
    body.truncate(length);
    Ok(body)
}

pub(crate) fn write_json(s: &mut TcpStream, status: u16, body: &Value) -> std::io::Result<()> {
    let body = body.to_string();
    let reason = match status {
        200 => "OK",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => "Error",
    };
    write!(
        s,
        "HTTP/1.1 {status} {reason}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    s.flush()
}

pub(crate) fn error_body(r: Refusal) -> Value {
    json!({"error": {"message": r.message, "type": r.code, "code": r.code}})
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "0123456789abcdef";

    fn head(extra: &str) -> Head {
        parse_head(format!("POST /v1/chat/completions HTTP/1.1\r\nHost: 127.0.0.1:7\r\nContent-Type: application/json\r\nContent-Length: 2{extra}").as_bytes())
            .unwrap()
    }

    #[test]
    fn only_the_right_key_host_and_no_origin_pass() {
        let auth = format!("\r\nAuthorization: Bearer {KEY}");
        assert_eq!(check(&head(&auth), 7, KEY), Ok(Route::Chat(2)));
        assert_eq!(check(&head(""), 7, KEY).unwrap_err().status, 401);
        assert_eq!(check(&head("\r\nAuthorization: Bearer 0123456789abcdeF"), 7, KEY).unwrap_err().status, 401);
        assert_eq!(check(&head(&auth), 8, KEY).unwrap_err().status, 403);
        assert_eq!(check(&head(&format!("{auth}\r\nOrigin: http://127.0.0.1:7")), 7, KEY).unwrap_err().status, 403);
        assert_eq!(check(&head(&format!("{auth}\r\nHost: evil")), 7, KEY).unwrap_err().status, 400);
        assert_eq!(check(&head(&format!("{auth}\r\nTransfer-Encoding: chunked")), 7, KEY).unwrap_err().status, 400);
        let other = parse_head(format!("OPTIONS /v1/models HTTP/1.1\r\nHost: localhost:7{auth}").as_bytes()).unwrap();
        assert_eq!(check(&other, 7, KEY).unwrap_err().status, 404);
    }

    #[test]
    fn a_chat_request_is_mapped_and_everything_else_refused() {
        let ok = parse_chat(br#"{"model":"cfa4-local","messages":[{"role":"user","content":[{"type":"text","text":"a"},{"type":"text","text":"b"}]}],"stream":true,"user":"x"}"#).unwrap();
        assert_eq!(ok, Chat { messages: vec![("user", "ab".to_owned())], max_tokens: DEFAULT_MAX_TOKENS, temperature: None, stream: true });
        let base = r#""model":"cfa4-local","messages":[{"role":"user","content":"a"}]"#;
        for extra in [
            r#""tools":[]"#,
            r#""stop":"x""#,
            r#""n":2"#,
            r#""top_p":0.5"#,
            r#""logprobs":true"#,
            r#""max_tokens":5000"#,
            r#""temperature":3"#,
            r#""response_format":{"type":"json_object"}"#,
        ] {
            assert_eq!(parse_chat(format!("{{{base},{extra}}}").as_bytes()).unwrap_err().status, 400, "{extra}");
        }
        assert_eq!(parse_chat(br#"{"model":"gpt","messages":[]}"#).unwrap_err().status, 404);
        assert_eq!(parse_chat(br#"{"model":"cfa4-local","messages":[{"role":"tool","content":"a"}]}"#).unwrap_err().status, 400);
        assert_eq!(parse_chat("[".repeat(100_000).as_bytes()).unwrap_err().status, 400);
    }

    proptest::proptest! {
        #[test]
        fn hostile_bytes_never_panic(bytes in proptest::collection::vec(proptest::prelude::any::<u8>(), 0..2048), text in "\\PC{0,300}") {
            if let Ok(h) = parse_head(&bytes) {
                let _ = check(&h, 1, KEY);
            }
            if let Ok(h) = parse_head(text.as_bytes()) {
                let _ = check(&h, 1, KEY);
            }
            let _ = parse_chat(&bytes);
            let _ = parse_chat(format!(r#"{{"model":"cfa4-local","messages":[{{"role":"user","content":{text}}}]}}"#).as_bytes());
        }
    }
}
