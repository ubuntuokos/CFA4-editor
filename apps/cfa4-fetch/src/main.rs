//! `cfa4-fetch`: the downloads the user asked for, in their own confined process
//! (CFA4-SECURITY-001, decision D5).
//!
//! ```text
//! cfa4-fetch [--unprotected] [--tag TAG] < request.json      (cfa4_fetch_client::Request)
//! ```
//!
//! It reads one request from standard input, checks it, creates the target directory and then
//! confines itself with the `fetch` profile of `cfa4-sandbox`: it may write only beneath the target
//! directory, connect out only to TCP port 443 (Landlock), and start no programs (seccomp). Without
//! the kernel protections it refuses to download (plan D4); `--unprotected` is the user's explicit
//! opt-in to run without them. Each missing file then streams over HTTPS into its own `<name>.<tag>.part` (the tag the engine passes, unique to the download; by default the
//! process id), its
//! size and SHA-256 are checked, and it is renamed into place. Progress, the result and errors are
//! JSON lines on standard output (`cfa4_fetch_client::Event`); exit status 0 means every file is in
//! place.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::io::{Read, Write};
use std::path::Path;
use std::process::ExitCode;

use cfa4_fetch_client::policy::HostPolicy;
use cfa4_fetch_client::{Event, FileSpec, Kind, MAX_REQUEST, Request};
use sha2::Digest;

/// TCP ports the downloader may connect to.
const PORTS: [u16; 1] = [443];

fn emit(e: &Event) -> bool {
    let mut out = std::io::stdout().lock();
    writeln!(out, "{}", e.to_line()).and_then(|()| out.flush()).is_ok()
}

fn fail(message: String, code: u8) -> ExitCode {
    emit(&Event::Error { message });
    ExitCode::from(code)
}

fn main() -> ExitCode {
    let mut unprotected = false;
    let mut tag = std::process::id().to_string();
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        match a.as_str() {
            "--unprotected" => unprotected = true,
            "--tag" => match args.next() {
                Some(t) if cfa4_fetch_client::valid_tag(&t) => tag = t,
                _ => return fail("--tag needs 1 to 64 ASCII letters, digits or '-'".into(), 2),
            },
            "--version" => {
                println!("cfa4-fetch {}", env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            _ => return fail(format!("unknown argument: {a}"), 2),
        }
    }
    let mut body = Vec::new();
    if let Err(e) = std::io::stdin().lock().take(MAX_REQUEST + 1).read_to_end(&mut body) {
        return fail(format!("reading the request: {e}"), 2);
    }
    if body.len() as u64 > MAX_REQUEST {
        return fail(format!("the request is larger than {MAX_REQUEST} bytes"), 2);
    }
    let req: Request = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return fail(format!("unreadable request: {e}"), 2),
    };
    if let Err(e) = req.validate() {
        return fail(e, 2);
    }
    if unprotected && req.is_external() {
        return fail("--unprotected is not allowed for external requests".into(), 2);
    }
    if let Err(e) = std::fs::create_dir_all(&req.dir) {
        return fail(format!("{}: {e}", req.dir.display()), 1);
    }
    // External requests (oEmbed, probe, or allowed_hosts-pinned downloads) never use a proxy (DP-2),
    // so the sandbox only opens port 443 and PublicOnly checks every resolved IP. Model downloads
    // keep environment proxy support (ALL_PROXY, HTTPS_PROXY, HTTP_PROXY).
    let proxy = if req.is_external() { None } else { ureq::Proxy::try_from_env() };
    if let Err(e) = confine(&req.dir, proxy.as_ref(), unprotected) {
        return fail(e, 3);
    }
    let result = match req.kind {
        Kind::Download => download(&req, proxy, &tag),
        Kind::OEmbed | Kind::Probe => ask(&req, proxy),
    };
    match result {
        Ok(()) => {
            emit(&Event::Done);
            ExitCode::SUCCESS
        }
        Err(e) => fail(e, 1),
    }
}

/// The `fetch` profile: write beneath `dir`, TCP out to port 443 (and to the port of `proxy`, the
/// one the agent uses), no program start; a certificate bundle named by `SSL_CERT_FILE` /
/// `SSL_CERT_DIR` is readable, so a system or proxy root outside `/etc` still verifies.
fn confine(dir: &Path, proxy: Option<&ureq::Proxy>, unprotected: bool) -> Result<(), String> {
    let mut ports = PORTS.to_vec();
    ports.extend(proxy.map(ureq::Proxy::port).filter(|p| !ports.contains(p)));
    let tls_roots = ["SSL_CERT_FILE", "SSL_CERT_DIR"]
        .iter()
        .filter_map(std::env::var_os)
        .flat_map(|v| std::env::split_paths(&v).collect::<Vec<_>>())
        .filter(|p| p.is_absolute() && p.exists())
        .collect();
    let ctx = cfa4_sandbox::Context { download_target: Some(dir.to_path_buf()), fetch_ports: ports, tls_roots, ..cfa4_sandbox::Context::default() };
    let profile = cfa4_sandbox::Profile::for_process(cfa4_sandbox::ProcessKind::Fetch, &ctx);
    let mode = if unprotected { cfa4_sandbox::Mode::Unprotected } else { cfa4_sandbox::Mode::Strict };
    cfa4_sandbox::apply(&profile, mode).map(|_| ()).map_err(|e| format!("the downloader cannot protect itself, so nothing was downloaded: {e}"))
}

/// Present with the pinned size and SHA-256.
#[cfg(test)]
fn valid_file(path: &Path, f: &FileSpec) -> bool {
    valid_file_beating(path, f, &mut || {})
}

/// Present with the pinned size and SHA-256, calling `beat` before reading and after every 64 MiB read, so the engine hears
/// from the downloader while it checks a large file on slow storage.
fn valid_file_beating(path: &Path, f: &FileSpec, beat: &mut dyn FnMut()) -> bool {
    let Ok(meta) = std::fs::metadata(path) else { return false };
    if !meta.is_file() || meta.len() != f.size {
        return false;
    }
    let Ok(mut file) = std::fs::File::open(path) else { return false };
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut since_beat = 0usize;
    beat();
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                hasher.update(buf.get(..n).unwrap_or_default());
                since_beat += n;
                if since_beat >= 64 << 20 {
                    since_beat = 0;
                    beat();
                }
            }
            Err(_) => return false,
        }
    }
    hex(&hasher.finalize()).eq_ignore_ascii_case(&f.sha256)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The longest a download may take as a whole (a multi-gigabyte model on a slow link); a server
/// that stops sending is caught sooner by the engine, which stops a downloader that has been
/// silent for [`cfa4_fetch_client::STALL`].
const BODY_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(12 * 3600);

/// Resolves like ureq's own resolver, then refuses a name that has any non-public address (plan
/// §5.2: loopback, private, link-local, CGNAT, multicast), so a host cannot be pointed at the
/// user's network. The addresses checked are the ones ureq connects to (no second lookup).
#[derive(Debug, Default)]
struct PublicOnly {
    inner: ureq::unversioned::resolver::DefaultResolver,
}

impl ureq::unversioned::resolver::Resolver for PublicOnly {
    fn resolve(
        &self,
        uri: &ureq::http::Uri,
        config: &ureq::config::Config,
        timeout: ureq::unversioned::transport::NextTimeout,
    ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
        let addrs = self.inner.resolve(uri, config, timeout)?;
        for a in addrs.iter() {
            if let Err(e) = cfa4_fetch_client::policy::check_address(a.ip()) {
                return Err(ureq::Error::Io(std::io::Error::new(std::io::ErrorKind::PermissionDenied, e.to_string())));
            }
        }
        Ok(addrs)
    }
}

fn build_agent_config(
    root_certs: ureq::tls::RootCerts,
    proxy: Option<ureq::Proxy>,
    restricted: bool,
    connect_timeout: std::time::Duration,
    recv_timeout: std::time::Duration,
    body_timeout: std::time::Duration,
) -> ureq::config::Config {
    // rustls 0.23.48 deprecates the ring `default_provider` only because ring has no post-quantum key
    // exchange; it is still the only public ring constructor (the provider's `Ring` key/random types are
    // private). Keeping ring keeps the dependency and licence picture unchanged (no aws-lc-rs, no C build);
    // the allow is scoped to this one call and goes away if the provider moves to aws-lc-rs.
    #[allow(deprecated)]
    let provider = std::sync::Arc::new(rustls::crypto::ring::default_provider());
    let mut builder = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(root_certs)
                .unversioned_rustls_crypto_provider(provider)
                .build(),
        )
        // redirects (model hosts send downloads to their CDN) stay on HTTPS
        .https_only(true)
        // the one header CFA4 sets (plan §5.2); ureq keeps no cookies and sends no Referer
        .user_agent(cfa4_fetch_client::USER_AGENT)
        .timeout_connect(Some(connect_timeout))
        .timeout_recv_response(Some(recv_timeout))
        .timeout_recv_body(Some(body_timeout));
    // with a host allow-list every redirect is followed here, so each target is checked, and no
    // proxy is ever used (DP-2), so PublicOnly checks every resolved address
    let proxy = if restricted { None } else { proxy };
    if restricted {
        builder = builder.max_redirects(0).http_status_as_error(false);
    }
    builder.proxy(proxy).build()
}

fn agent(proxy: Option<ureq::Proxy>, restricted: bool) -> ureq::Agent {
    let config = build_agent_config(
        ureq::tls::RootCerts::PlatformVerifier,
        proxy,
        restricted,
        std::time::Duration::from_secs(30),
        std::time::Duration::from_secs(60),
        BODY_TIMEOUT,
    );
    if restricted { ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::new(), PublicOnly::default()) } else { config.into() }
}

/// `GET url`, following at most [`cfa4_fetch_client::policy::MAX_REDIRECTS`] redirects when a host
/// policy is set, each target checked like the first address (no downgrade, no other host).
fn get(agent: &ureq::Agent, url: &str, policy: Option<&HostPolicy>) -> Result<ureq::http::Response<ureq::Body>, String> {
    send(agent, false, url, policy)
}

/// `GET` or (`head`) `HEAD`, see [`get`].
fn send(agent: &ureq::Agent, head: bool, url: &str, policy: Option<&HostPolicy>) -> Result<ureq::http::Response<ureq::Body>, String> {
    let call = |u: &str| if head { agent.head(u).call() } else { agent.get(u).call() };
    let Some(policy) = policy else {
        return call(url).map_err(|e| format!("{url}: {e}"));
    };
    let mut current = url.to_string();
    let mut target = policy.check_url(&current).map_err(|e| format!("{current}: {e}"))?;
    for hop in 0..=cfa4_fetch_client::policy::MAX_REDIRECTS {
        let resp = call(&current).map_err(|e| format!("{current}: {e}"))?;
        let status = resp.status().as_u16();
        if !matches!(status, 301 | 302 | 303 | 307 | 308) {
            return if resp.status().is_success() { Ok(resp) } else { Err(format!("{current}: HTTP status {status}")) };
        }
        let location = resp.headers().get("location").and_then(|v| v.to_str().ok()).ok_or_else(|| format!("{current}: a redirect without a Location"))?;
        // an absolute https:// address, or a path on the same host; anything else is refused
        let next = if location.starts_with('/') && !location.starts_with("//") { format!("https://{}{location}", target.host) } else { location.to_string() };
        target = policy.check_redirect(hop + 1, &next).map_err(|e| format!("{current}: redirect to {next:?}: {e}"))?;
        current = next;
    }
    Err(format!("{url}: {}", cfa4_fetch_client::policy::PolicyError::TooManyRedirects))
}

/// An oEmbed or probe request: one call, one answer line.
fn ask(req: &Request, proxy: Option<ureq::Proxy>) -> Result<(), String> {
    let agent = agent(proxy, true);
    ask_with(req, &agent, &mut emit)
}

fn ask_with(req: &Request, agent: &ureq::Agent, emit_event: &mut dyn FnMut(&Event) -> bool) -> Result<(), String> {
    let (Some(url), Some(hosts)) = (&req.url, &req.allowed_hosts) else {
        return Err("an oEmbed or probe request needs a url and allowed_hosts".into());
    };
    let policy = HostPolicy::new(hosts).map_err(|e| e.to_string())?;
    let event = if req.kind == Kind::Probe {
        let resp = send(agent, true, url, Some(&policy))?;
        // the size is required (plan §5.5): without it there is nothing to bound a download by
        let length = resp
            .headers()
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.trim().parse::<u64>().ok())
            .ok_or_else(|| format!("{url}: the server did not announce a Content-Length"))?;
        let kind = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default();
        Event::Probe { content_length: length, content_type: kind.chars().filter(|c| !c.is_control()).take(200).collect() }
    } else {
        let resp = get(agent, url, Some(&policy))?;
        let kind = resp.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or_default().to_ascii_lowercase();
        if !(kind == "application/json" || kind.starts_with("application/json;")) {
            return Err(format!("{url}: the answer is not application/json ({kind:?})"));
        }
        let mut body = Vec::new();
        resp.into_body().as_reader().take(cfa4_fetch_client::MAX_OEMBED + 1).read_to_end(&mut body).map_err(|e| format!("{url}: {e}"))?;
        Event::OEmbed { fields: cfa4_fetch_client::oembed::normalize(&body)? }
    };
    if emit_event(&event) { Ok(()) } else { Err("the engine stopped listening".into()) }
}

fn download(req: &Request, proxy: Option<ureq::Proxy>, tag: &str) -> Result<(), String> {
    let agent = agent(proxy, req.allowed_hosts.is_some());
    download_with(req, &agent, tag, &mut emit)
}

fn download_with(req: &Request, agent: &ureq::Agent, tag: &str, emit_event: &mut dyn FnMut(&Event) -> bool) -> Result<(), String> {
    let dir = &req.dir;
    let missing: Vec<&FileSpec> = req
        .files
        .iter()
        .filter(|f| {
            !valid_file_beating(&dir.join(&f.name), f, &mut || {
                emit_event(&Event::Checking { file: f.name.clone() });
            })
        })
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    // validate() checked that the sizes of all files add up without overflow
    let total: u64 = missing.iter().fold(0u64, |t, f| t.saturating_add(f.size));
    let policy = match &req.allowed_hosts {
        Some(h) => Some(HostPolicy::new(h).map_err(|e| e.to_string())?),
        None => None,
    };
    let mut done = 0u64;
    for f in missing {
        let dest = dir.join(&f.name);
        // this run's own partial file: another download into the same directory has its own
        let part = dir.join(cfa4_fetch_client::part_name(&f.name, tag));
        // created anew, never opened through an existing entry: a symbolic link there is refused,
        // not followed, and so is another run's partial file with the same tag, which is then
        // left alone (nothing is removed when this fails)
        let file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .map_err(|e| format!("{}: {e} (is another download with the same tag running?)", part.display()))?;
        // the first progress line of a file says this run created its partial file: the engine
        // removes, after stopping this process, only the partial files announced this way
        if !emit_event(&Event::Progress { done, total, file: f.name.clone() }) {
            drop(file);
            let _ = std::fs::remove_file(&part);
            return Err("the engine stopped listening".into());
        }
        let r = fetch_one(agent, f, file, &part, done, total, policy.as_ref(), emit_event);
        if let Err(e) = r {
            let _ = std::fs::remove_file(&part);
            return Err(e);
        }
        // on every failure this run removes its own partial file before it reports the error: the
        // engine does not remove it then (it could not tell it from another run's)
        std::fs::rename(&part, &dest).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            format!("{}: {e}", dest.display())
        })?;
        done = done.saturating_add(f.size);
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn fetch_one(
    agent: &ureq::Agent,
    f: &FileSpec,
    file: std::fs::File,
    part: &Path,
    done: u64,
    total: u64,
    policy: Option<&HostPolicy>,
    emit_event: &mut dyn FnMut(&Event) -> bool,
) -> Result<(), String> {
    let resp = get(agent, &f.url, policy)?;
    let mut body = resp.into_body();
    let mut reader = body.as_reader();
    let mut out = std::io::BufWriter::new(file);
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut got = 0u64;
    let mut reported = 0u64;
    loop {
        let n = reader.read(&mut buf).map_err(|e| format!("{}: {e}", f.name))?;
        if n == 0 {
            break;
        }
        let chunk = buf.get(..n).unwrap_or_default();
        got += n as u64;
        // never more than announced: a server sending an endless body stops here
        if got > f.size {
            return Err(format!("{}: larger than the expected {} bytes", f.name, f.size));
        }
        hasher.update(chunk);
        out.write_all(chunk).map_err(|e| format!("{}: {e}", part.display()))?;
        // a progress line per 256 KiB (and at the end of the file) is enough for the engine
        if (got - reported >= 256 << 10 || got == f.size) && !emit_event(&Event::Progress { done: done.saturating_add(got), total, file: f.name.clone() }) {
            return Err("the engine stopped listening".into());
        }
        if got - reported >= 256 << 10 {
            reported = got;
        }
    }
    out.flush().map_err(|e| format!("{}: {e}", part.display()))?;
    drop(out);
    let sha = hex(&hasher.finalize());
    if !sha.eq_ignore_ascii_case(&f.sha256) || got != f.size {
        return Err(format!("{}: checksum mismatch (got {sha}, {got} bytes; expected {}, {} bytes)", f.name, f.sha256, f.size));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_sandbox_allows_the_port_of_the_proxy_the_agent_uses() {
        // confine() allows `Proxy::port`, the port ureq connects to, with the scheme's default
        for (url, port) in [
            ("http://127.0.0.1:37921", 37921),
            ("http://user:pw@proxy.lan:3128/", 3128),
            ("proxy.lan:8080", 8080),
            ("http://proxy.lan", 80),
            ("socks5://[::1]:9050", 9050),
        ] {
            assert_eq!(ureq::Proxy::new(url).unwrap().port(), port, "{url}");
        }
    }

    #[test]
    fn a_file_is_valid_only_with_its_size_and_sha256() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a.bin");
        std::fs::write(&p, b"abc").unwrap();
        let sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let f = FileSpec { name: "a.bin".into(), url: "https://example.org/a.bin".into(), sha256: sha.into(), size: 3 };
        assert!(valid_file(&p, &f));
        assert!(!valid_file(&p, &FileSpec { size: 4, ..f.clone() }));
        assert!(!valid_file(&p, &FileSpec { sha256: sha.replace('b', "c"), ..f.clone() }));
        assert!(!valid_file(&t.path().join("missing"), &f));
        // nothing missing: no network needed
        assert_eq!(
            download(
                &Request { dir: t.path().to_path_buf(), files: vec![f], allowed_hosts: None, kind: cfa4_fetch_client::Kind::Download, url: None },
                None,
                "t"
            ),
            Ok(())
        );
    }

    #[test]
    fn another_runs_partial_file_with_the_same_tag_is_refused_and_left_alone() {
        let t = tempfile::tempdir().unwrap();
        let f = FileSpec { name: "m.bin".into(), url: "https://example.invalid/m.bin".into(), sha256: "0".repeat(64), size: 3 };
        let part = t.path().join(cfa4_fetch_client::part_name("m.bin", "t"));
        std::fs::write(&part, b"theirs").unwrap();
        // the partial file is created before any connection, so this needs no network
        let e = download(
            &Request { dir: t.path().to_path_buf(), files: vec![f], allowed_hosts: None, kind: cfa4_fetch_client::Kind::Download, url: None },
            None,
            "t",
        )
        .unwrap_err();
        assert!(e.contains("same tag"), "{e}");
        assert_eq!(std::fs::read(&part).unwrap(), b"theirs");
        assert!(!t.path().join("m.bin").exists());
    }

    #[test]
    fn a_host_outside_the_list_is_refused_before_any_connection() {
        let policy = HostPolicy::new(&["example.org".to_string()]).unwrap();
        let agent = agent(None, true);
        for url in ["https://evil.example/x", "http://example.org/x", "https://127.0.0.1/x", "https://example.org:8443/x", "https://user@example.org/x"] {
            let e = get(&agent, url, Some(&policy)).unwrap_err();
            assert!(e.contains(url), "{e}");
        }
    }
}

#[cfg(test)]
#[path = "../tests/common/tls_server.rs"]
mod tls_server;

#[cfg(test)]
mod tls_tests {
    use std::net::{IpAddr, Ipv4Addr, SocketAddr};
    use std::time::{Duration, Instant};

    use super::*;
    use crate::tls_server::{MockResponse, TlsTestServer};

    /// Test-only resolver that directs test hostnames to the local loopback TLS server.
    /// Compiled strictly under `#[cfg(test)]`; production builds always use `PublicOnly`.
    #[derive(Debug)]
    struct LoopbackResolver {
        port: u16,
    }

    impl ureq::unversioned::resolver::Resolver for LoopbackResolver {
        fn resolve(
            &self,
            _uri: &ureq::http::Uri,
            _config: &ureq::config::Config,
            _timeout: ureq::unversioned::transport::NextTimeout,
        ) -> Result<ureq::unversioned::resolver::ResolvedSocketAddrs, ureq::Error> {
            let mut out = ureq::unversioned::resolver::ArrayVec::from_fn(|_| SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port));
            out.push(SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), self.port));
            Ok(out)
        }
    }

    fn test_agent(ca_der: &'static [u8], port: u16, restricted: bool, recv_timeout: Duration, body_timeout: Duration) -> ureq::Agent {
        let ca = ureq::tls::Certificate::from_der(ca_der);
        let config = build_agent_config(ureq::tls::RootCerts::new_with_certs(&[ca]), None, restricted, Duration::from_secs(5), recv_timeout, body_timeout);
        ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::new(), LoopbackResolver { port })
    }

    fn sha256_hex(bytes: &[u8]) -> String {
        hex(&sha2::Sha256::digest(bytes))
    }

    /// Plan §14 row 32: inspect every actual outgoing wire header sent by `cfa4-fetch` across
    /// oEmbed GET, Probe HEAD, and Download GET against the local TLS server.
    #[test]
    fn outgoing_headers_match_strict_allowlist() {
        let payload = b"hello-cfa4-binary".to_vec();
        let payload_clone = payload.clone();
        let server = TlsTestServer::start(move |req| match req.target.as_str() {
            "/oembed.json" => MockResponse::ok_json(br#"{"type":"video","version":"1.0","title":"Demo","author_name":"Tester"}"#.to_vec()),
            "/probe.bin" => MockResponse::ok_bytes("application/octet-stream", vec![0u8; 42]),
            "/file.bin" => MockResponse::ok_bytes("application/octet-stream", payload_clone.clone()),
            _ => MockResponse::status(404, "Not Found"),
        });
        let agent = test_agent(server.ca_cert_der(), server.port(), true, Duration::from_secs(5), Duration::from_secs(5));
        let dir = tempfile::tempdir().unwrap();

        // 1. oEmbed GET
        let mut events = Vec::new();
        let req_oembed = Request {
            dir: dir.path().to_path_buf(),
            files: vec![],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::OEmbed,
            url: Some("https://allowed.test/oembed.json".into()),
        };
        ask_with(&req_oembed, &agent, &mut |e| {
            events.push(e.clone());
            true
        })
        .unwrap();

        // 2. Probe HEAD
        let req_probe = Request {
            dir: dir.path().to_path_buf(),
            files: vec![],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::Probe,
            url: Some("https://allowed.test/probe.bin".into()),
        };
        ask_with(&req_probe, &agent, &mut |e| {
            events.push(e.clone());
            true
        })
        .unwrap();

        // 3. Download GET
        let req_dl = Request {
            dir: dir.path().to_path_buf(),
            files: vec![FileSpec {
                name: "file.bin".into(),
                url: "https://allowed.test/file.bin".into(),
                sha256: sha256_hex(&payload),
                size: payload.len() as u64,
            }],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::Download,
            url: None,
        };
        download_with(&req_dl, &agent, "hdr", &mut |_| true).unwrap();

        let recorded = server.recorded_requests();
        assert_eq!(recorded.len(), 3);

        let allowed_names = ["host", "user-agent", "accept", "accept-encoding", "connection"];
        let forbidden_names = ["cookie", "authorization", "proxy-authorization", "proxy-connection", "referer", "x-forwarded-for", "via", "origin"];
        for r in &recorded {
            assert_eq!(r.sni.as_deref(), Some("allowed.test"), "SNI mismatch on {r:?}");
            assert_eq!(r.header("host"), Some("allowed.test"), "Host header mismatch on {r:?}");
            assert_eq!(r.header("user-agent"), Some(cfa4_fetch_client::USER_AGENT), "User-Agent mismatch on {r:?}");
            for (name, value) in &r.headers {
                let lower = name.to_ascii_lowercase();
                assert!(!forbidden_names.contains(&lower.as_str()), "forbidden header {name:?}: {value:?} in {r:?}");
                assert!(!lower.starts_with("proxy-"), "unexpected proxy header {name:?} in {r:?}");
                assert!(allowed_names.contains(&lower.as_str()), "unexpected outgoing header {name:?}: {value:?} in {r:?}");
            }
        }
    }

    #[test]
    fn oembed_200_json_and_validation_rules() {
        let oversized = vec![b'a'; (cfa4_fetch_client::MAX_OEMBED as usize) + 64];
        let server = TlsTestServer::start(move |req| match req.target.as_str() {
            "/ok" => MockResponse::ok_json(
                br#"{"type":"video","version":"1.0","title":"Clip","html":"<script>x</script>","thumbnail_url":"https://cdn.test/t.jpg"}"#.to_vec(),
            ),
            "/not-json" => MockResponse::ok_bytes("text/html", b"<html></html>".to_vec()),
            "/too-big" => MockResponse::ok_json(oversized.clone()),
            _ => MockResponse::status(404, "Not Found"),
        });
        let agent = test_agent(server.ca_cert_der(), server.port(), true, Duration::from_secs(5), Duration::from_secs(5));
        let dir = tempfile::tempdir().unwrap();

        // Valid JSON: html dropped, title & https thumbnail kept
        let mut events = Vec::new();
        let req = Request {
            dir: dir.path().to_path_buf(),
            files: vec![],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::OEmbed,
            url: Some("https://allowed.test/ok".into()),
        };
        ask_with(&req, &agent, &mut |e| {
            events.push(e.clone());
            true
        })
        .unwrap();
        assert_eq!(events.len(), 1);
        match &events[0] {
            Event::OEmbed { fields } => {
                assert_eq!(fields.get("title").map(String::as_str), Some("Clip"));
                assert!(!fields.contains_key("html"));
            }
            other => panic!("expected OEmbed event, got {other:?}"),
        }

        // Non-JSON rejected
        let bad_type = Request { url: Some("https://allowed.test/not-json".into()), ..req.clone() };
        let err = ask_with(&bad_type, &agent, &mut |_| true).unwrap_err();
        assert!(err.contains("application/json"), "{err}");

        // Oversized oEmbed (> MAX_OEMBED) rejected
        let too_big = Request { url: Some("https://allowed.test/too-big".into()), ..req };
        assert!(ask_with(&too_big, &agent, &mut |_| true).is_err());
    }

    #[test]
    fn probe_requires_content_length() {
        let server = TlsTestServer::start(|req| match req.target.as_str() {
            "/with-len" => MockResponse::ok_bytes("video/mp4", vec![0u8; 1234]),
            "/no-len" => MockResponse::ok_without_content_length("video/mp4", vec![0u8; 1234]),
            _ => MockResponse::status(404, "Not Found"),
        });
        let agent = test_agent(server.ca_cert_der(), server.port(), true, Duration::from_secs(5), Duration::from_secs(5));
        let dir = tempfile::tempdir().unwrap();

        let mut events = Vec::new();
        let req_ok = Request {
            dir: dir.path().to_path_buf(),
            files: vec![],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::Probe,
            url: Some("https://allowed.test/with-len".into()),
        };
        ask_with(&req_ok, &agent, &mut |e| {
            events.push(e.clone());
            true
        })
        .unwrap();
        assert_eq!(events, vec![Event::Probe { content_length: 1234, content_type: "video/mp4".into() }]);

        let req_no_len = Request { url: Some("https://allowed.test/no-len".into()), ..req_ok };
        let err = ask_with(&req_no_len, &agent, &mut |_| true).unwrap_err();
        assert!(err.contains("Content-Length"), "{err}");
    }

    #[test]
    fn redirects_allow_listed_hosts_and_refuse_offlist_downgrade_and_excess_hops() {
        let server = TlsTestServer::start(|req| match (req.header("host"), req.target.as_str()) {
            (Some("allowed.test"), "/to-cdn") => MockResponse::redirect(302, "https://cdn.test/final.json"),
            (Some("cdn.test"), "/final.json") => MockResponse::ok_json(br#"{"title":"FromCDN"}"#.to_vec()),
            (Some("allowed.test"), "/rel") => MockResponse::redirect(302, "/rel-target"),
            (Some("allowed.test"), "/rel-target") => MockResponse::ok_json(br#"{"title":"Relative"}"#.to_vec()),
            (Some("allowed.test"), "/to-evil") => MockResponse::redirect(302, "https://evil.test/secret"),
            (Some("allowed.test"), "/downgrade") => MockResponse::redirect(301, "http://allowed.test/plain"),
            (Some("allowed.test"), "/hop1") => MockResponse::redirect(302, "/hop2"),
            (Some("allowed.test"), "/hop2") => MockResponse::redirect(302, "/hop3"),
            (Some("allowed.test"), "/hop3") => MockResponse::redirect(302, "/hop4"),
            (Some("allowed.test"), "/hop4") => MockResponse::redirect(302, "/hop5"),
            _ => MockResponse::status(404, "Not Found"),
        });
        let agent = test_agent(server.ca_cert_der(), server.port(), true, Duration::from_secs(5), Duration::from_secs(5));
        let policy = HostPolicy::new(&["allowed.test".into(), "cdn.test".into()]).unwrap();

        // 1. Allowed host redirect succeeds
        let mut resp = get(&agent, "https://allowed.test/to-cdn", Some(&policy)).unwrap();
        assert_eq!(resp.status().as_u16(), 200);
        assert!(resp.body_mut().read_to_string().unwrap().contains("FromCDN"));

        // 2. Relative redirect on same allowed host succeeds
        let mut resp = get(&agent, "https://allowed.test/rel", Some(&policy)).unwrap();
        assert_eq!(resp.status().as_u16(), 200);
        assert!(resp.body_mut().read_to_string().unwrap().contains("Relative"));

        // 3. Redirect to off-list host is refused without contacting evil.test
        let before = server.recorded_requests().len();
        let err = get(&agent, "https://allowed.test/to-evil", Some(&policy)).unwrap_err();
        assert!(err.contains("evil.test"), "{err}");
        let after_evil = server.recorded_requests();
        assert_eq!(after_evil.len(), before + 1, "evil.test must never be contacted");
        assert!(after_evil.iter().all(|r| r.header("host") != Some("evil.test")));

        // 4. Downgrade redirect to http:// is refused without following
        let before = server.recorded_requests().len();
        let err = get(&agent, "https://allowed.test/downgrade", Some(&policy)).unwrap_err();
        assert!(err.contains("http://allowed.test/plain"), "{err}");
        assert_eq!(server.recorded_requests().len(), before + 1);

        // 5. 4th redirect hop exceeds MAX_REDIRECTS (3) and is refused
        let err = get(&agent, "https://allowed.test/hop1", Some(&policy)).unwrap_err();
        assert!(err.contains("redirect"), "{err}");
    }

    #[test]
    fn slow_headers_and_slow_body_hit_timeout_and_clean_up_part_file() {
        let server = TlsTestServer::start(|req| match req.target.as_str() {
            "/slow-headers" => MockResponse::ok_json(br#"{"title":"Late"}"#.to_vec()).with_header_delay(Duration::from_millis(1500)),
            "/slow-body" => MockResponse::ok_bytes("application/octet-stream", vec![7u8; 32]).with_body_delay(Duration::from_millis(1500)),
            _ => MockResponse::status(404, "Not Found"),
        });
        let agent = test_agent(server.ca_cert_der(), server.port(), true, Duration::from_millis(150), Duration::from_millis(150));
        let policy = HostPolicy::new(&["allowed.test".into()]).unwrap();

        // 1. Slow response headers hit recv_response timeout
        let t0 = Instant::now();
        let err = get(&agent, "https://allowed.test/slow-headers", Some(&policy)).unwrap_err();
        assert!(t0.elapsed() < Duration::from_secs(1), "timeout took too long: {:?} ({err})", t0.elapsed());

        // 2. Slow body hits recv_body timeout and cleans up .part file
        let dir = tempfile::tempdir().unwrap();
        let body = vec![7u8; 32];
        let req = Request {
            dir: dir.path().to_path_buf(),
            files: vec![FileSpec { name: "slow.bin".into(), url: "https://allowed.test/slow-body".into(), sha256: sha256_hex(&body), size: body.len() as u64 }],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::Download,
            url: None,
        };
        let t1 = Instant::now();
        let err = download_with(&req, &agent, "slow", &mut |_| true).unwrap_err();
        assert!(t1.elapsed() < Duration::from_secs(1), "body timeout took too long: {:?} ({err})", t1.elapsed());
        assert!(!dir.path().join("slow.bin").exists());
        assert!(!dir.path().join(cfa4_fetch_client::part_name("slow.bin", "slow")).exists());
    }

    #[test]
    fn download_enforces_max_bytes_and_sha256_and_cleans_up_part_files() {
        let exact = b"exact-verified-payload".to_vec();
        let exact_clone = exact.clone();
        let oversized = vec![0xABu8; 2048];
        let server = TlsTestServer::start(move |req| match req.target.as_str() {
            "/exact.bin" => MockResponse::ok_bytes("application/octet-stream", exact_clone.clone()),
            "/oversized.bin" => MockResponse::ok_without_content_length("application/octet-stream", oversized.clone()),
            "/wrong-sha.bin" => MockResponse::ok_bytes("application/octet-stream", b"corrupted-bytes-222222".to_vec()),
            _ => MockResponse::status(404, "Not Found"),
        });
        let agent = test_agent(server.ca_cert_der(), server.port(), true, Duration::from_secs(5), Duration::from_secs(5));
        let dir = tempfile::tempdir().unwrap();

        // 1. Exact download succeeds and leaves no .part file
        let req_ok = Request {
            dir: dir.path().to_path_buf(),
            files: vec![FileSpec {
                name: "exact.bin".into(),
                url: "https://allowed.test/exact.bin".into(),
                sha256: sha256_hex(&exact),
                size: exact.len() as u64,
            }],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::Download,
            url: None,
        };
        download_with(&req_ok, &agent, "ok", &mut |_| true).unwrap();
        assert_eq!(std::fs::read(dir.path().join("exact.bin")).unwrap(), exact);
        assert!(!dir.path().join(cfa4_fetch_client::part_name("exact.bin", "ok")).exists());

        // 2. Oversized response stops at FileSpec.size and removes .part
        let req_big = Request {
            dir: dir.path().to_path_buf(),
            files: vec![FileSpec { name: "oversized.bin".into(), url: "https://allowed.test/oversized.bin".into(), sha256: "0".repeat(64), size: 64 }],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::Download,
            url: None,
        };
        let err = download_with(&req_big, &agent, "big", &mut |_| true).unwrap_err();
        assert!(err.contains("larger than the expected 64 bytes"), "{err}");
        assert!(!dir.path().join("oversized.bin").exists());
        assert!(!dir.path().join(cfa4_fetch_client::part_name("oversized.bin", "big")).exists());

        // 3. Checksum mismatch removes .part and leaves no final file
        let req_bad_sha = Request {
            dir: dir.path().to_path_buf(),
            files: vec![FileSpec {
                name: "wrong.bin".into(),
                url: "https://allowed.test/wrong-sha.bin".into(),
                sha256: sha256_hex(&exact),
                size: exact.len() as u64,
            }],
            allowed_hosts: Some(vec!["allowed.test".into()]),
            kind: Kind::Download,
            url: None,
        };
        let err = download_with(&req_bad_sha, &agent, "sha", &mut |_| true).unwrap_err();
        assert!(err.contains("checksum mismatch"), "{err}");
        assert!(!dir.path().join("wrong.bin").exists());
        assert!(!dir.path().join(cfa4_fetch_client::part_name("wrong.bin", "sha")).exists());
    }

    #[test]
    fn public_only_resolver_refuses_loopback() {
        let config =
            build_agent_config(ureq::tls::RootCerts::new_with_certs(&[]), None, true, Duration::from_secs(2), Duration::from_secs(2), Duration::from_secs(2));
        let agent = ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::new(), PublicOnly::default());
        let err = agent.get("https://localhost/").call().unwrap_err();
        match err {
            ureq::Error::Io(io_err) => assert_eq!(io_err.kind(), std::io::ErrorKind::PermissionDenied),
            other => panic!("expected PermissionDenied Io error for loopback, got {other:?}"),
        }
    }

    #[test]
    fn untrusted_tls_certificate_is_rejected() {
        let server = TlsTestServer::start(|_| MockResponse::ok_json(br#"{"title":"Secret"}"#.to_vec()));
        // Build agent with empty root certs (does NOT trust TEST_CA_CERT_DER)
        let config =
            build_agent_config(ureq::tls::RootCerts::new_with_certs(&[]), None, true, Duration::from_secs(5), Duration::from_secs(5), Duration::from_secs(5));
        let agent = ureq::Agent::with_parts(config, ureq::unversioned::transport::DefaultConnector::new(), LoopbackResolver { port: server.port() });
        let policy = HostPolicy::new(&["allowed.test".into()]).unwrap();
        assert!(get(&agent, "https://allowed.test/secret", Some(&policy)).is_err());
        assert!(server.recorded_requests().is_empty(), "TLS handshake must fail before any HTTP request");
    }
}
