//! The read-only GitHub client (plan ch. 10): it can express one request, a `GET` of a REST path
//! on `api.github.com`. Redirects are not followed, so the token goes nowhere else.

use serde_json::Value;

/// The largest response body that is read.
pub const MAX_BODY_BYTES: u64 = 8 * 1024 * 1024;
/// The most pages of 100 items that are read; more makes the list incomplete.
pub const MAX_PAGES: u32 = 10;

/// Why a request gave no data. The text never contains the token or a response body.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum GithubError {
    /// 401, 403, 404 or 429: not allowed to see it, or rate limited.
    #[error("GitHub refused {path} (HTTP {status})")]
    Refused { status: u16, path: String },
    #[error("GitHub is not reachable for {path}: {why}")]
    Unavailable { path: String, why: String },
}

/// Something that can answer a `GET` of an API path such as `/repos/o/r`.
pub trait Transport {
    /// The status code and the body.
    fn get(&self, path: &str) -> Result<(u16, String), GithubError>;
}

/// A fine-grained personal access token. Classic and app tokens are refused: a classic token
/// can carry write scopes, and the client must not hold one.
#[derive(Clone)]
// Without the `github` feature there is no transport that reads the value.
#[cfg_attr(not(feature = "github"), allow(dead_code))]
pub struct Token(String);

impl Token {
    pub fn new(raw: &str) -> Option<Token> {
        let raw = raw.trim();
        let rest = raw.strip_prefix("github_pat_")?;
        (rest.len() >= 20 && rest.len() <= 255 && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')).then(|| Token(raw.to_owned()))
    }

    #[cfg(feature = "github")]
    fn header(&self) -> String {
        format!("Bearer {}", self.0)
    }
}

impl std::fmt::Debug for Token {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Token(<secret>)")
    }
}

/// The items of a paged list and whether that is all of them.
#[derive(Debug, Default)]
pub struct Page {
    pub items: Vec<Value>,
    pub complete: bool,
}

/// One JSON value from `path`.
pub fn get_json(transport: &dyn Transport, path: &str) -> Result<Value, GithubError> {
    let (status, body) = transport.get(path)?;
    if status != 200 {
        return Err(GithubError::Refused { status, path: path.to_owned() });
    }
    serde_json::from_str(&body).map_err(|_| GithubError::Unavailable { path: path.to_owned(), why: "the answer is not JSON".into() })
}

/// All pages of a list; `key` names the array inside an object answer (`workflow_runs`, `jobs`).
pub fn get_list(transport: &dyn Transport, path: &str, key: Option<&str>) -> Result<Page, GithubError> {
    let sep = if path.contains('?') { '&' } else { '?' };
    let mut page = Page::default();
    for number in 1..=MAX_PAGES {
        let value = get_json(transport, &format!("{path}{sep}per_page=100&page={number}"))?;
        let list = match key {
            Some(key) => value.get(key),
            None => Some(&value),
        };
        let Some(list) = list.and_then(Value::as_array) else {
            return Err(GithubError::Unavailable { path: path.to_owned(), why: "the answer is not a list".into() });
        };
        page.items.extend(list.iter().cloned());
        if list.len() < 100 {
            page.complete = true;
            break;
        }
    }
    Ok(page)
}

#[cfg(feature = "github")]
mod http {
    use std::sync::Arc;
    use std::time::Duration;

    use super::{GithubError, MAX_BODY_BYTES, Token, Transport};

    /// HTTPS to `api.github.com`, `GET` only.
    #[derive(Debug)]
    pub struct HttpTransport {
        agent: ureq::Agent,
        base: String,
        token: Option<Token>,
    }

    impl HttpTransport {
        pub fn new(token: Option<Token>) -> HttpTransport {
            HttpTransport::with_base("https://api.github.com".to_owned(), token)
        }

        fn with_base(base: String, token: Option<Token>) -> HttpTransport {
            // Deprecated for lacking a post-quantum key exchange; the same scoped exception as in
            // `cfa4-fetch` (ring stays: no aws-lc-rs, no C build).
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            let tls = ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .unversioned_rustls_crypto_provider(provider)
                .build();
            let config = ureq::Agent::config_builder()
                .tls_config(tls)
                .max_redirects(0)
                .http_status_as_error(false)
                .timeout_global(Some(Duration::from_secs(30)))
                .user_agent("cfa4-assurance")
                .build();
            HttpTransport { agent: config.into(), base, token }
        }
    }

    impl Transport for HttpTransport {
        fn get(&self, path: &str) -> Result<(u16, String), GithubError> {
            let unavailable = |why: String| GithubError::Unavailable { path: path.to_owned(), why };
            if !path.starts_with('/') {
                return Err(unavailable("not an API path".into()));
            }
            let mut request = self.agent.get(format!("{}{path}", self.base)).header("Accept", "application/vnd.github+json");
            if let Some(token) = &self.token {
                request = request.header("Authorization", token.header());
            }
            let mut response = request.call().map_err(|e| unavailable(e.to_string()))?;
            let status = response.status().as_u16();
            let body = response.body_mut().with_config().limit(MAX_BODY_BYTES).read_to_string().map_err(|e| unavailable(e.to_string()))?;
            Ok((status, body))
        }
    }

    #[cfg(test)]
    mod tests {
        use std::io::{Read, Write};

        use super::{HttpTransport, Transport};

        #[test]
        fn sends_get_and_does_not_follow_a_redirect() {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();
            let server = std::thread::spawn(move || {
                let (mut stream, _) = listener.accept().unwrap();
                let mut buffer = [0u8; 2048];
                let n = stream.read(&mut buffer).unwrap();
                stream.write_all(b"HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:9/x\r\nContent-Length: 0\r\nConnection: close\r\n\r\n").unwrap();
                String::from_utf8_lossy(&buffer[..n]).into_owned()
            });
            let answer = HttpTransport::with_base(format!("http://127.0.0.1:{port}"), None).get("/repos/o/r").unwrap();
            assert_eq!(answer.0, 302);
            assert!(server.join().unwrap().starts_with("GET /repos/o/r HTTP/1.1"));
        }
    }
}

#[cfg(feature = "github")]
pub use http::HttpTransport;
