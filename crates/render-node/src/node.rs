//! The render node: a listener that accepts only paired editors.
//!
//! Off by default: [`Node::start`] refuses unless [`NodeConfig::enabled`] is set. Before a peer has
//! proved itself only `Pair` or `Auth` is accepted, in a small frame, within a short time; afterwards only
//! `Ping` and file transfer (`Put`, `Get`, inside the node folder) are served; render jobs come later in S5b. There is no shell and no external command
//! on this path, and every file the node will touch goes through the [`PathPolicy`].

use crate::pairing::{self, Offer};
use crate::policy::PathPolicy;
use crate::tls::{self, Identity};
use crate::transfer;
use crate::wire::{self, MAX_FRAME, MAX_FRAME_PRE_AUTH, Message, PROTOCOL, WireError};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use std::collections::HashMap;
use std::fmt;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::Duration;

/// Connections served at once; more are closed without an answer.
pub const MAX_CONNECTIONS: usize = 8;
const PRE_AUTH_TIMEOUT: Duration = Duration::from_secs(10);
const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
/// Paired editors one node remembers.
pub const MAX_PAIRED: usize = 64;

#[derive(Debug)]
pub enum NodeError {
    Disabled,
    Setup(String),
}

impl fmt::Display for NodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => f.write_str("the render node is switched off (it is off by default)"),
            Self::Setup(why) => write!(f, "render node: {why}"),
        }
    }
}

impl std::error::Error for NodeError {}

pub struct NodeConfig {
    /// Must be set on purpose; the default is off.
    pub enabled: bool,
    pub bind: SocketAddr,
    /// Where the node keeps its certificate, key and the list of paired editors.
    pub state_dir: PathBuf,
    /// The only folder the node works in.
    pub folder: PathBuf,
    /// The largest single file the node accepts from an editor.
    pub max_file_bytes: u64,
}

/// A sensible default cap for one file: 64 GiB.
pub const DEFAULT_MAX_FILE_BYTES: u64 = 64 << 30;

struct Shared {
    tls: Arc<ServerConfig>,
    fingerprint: String,
    offer: Mutex<Option<Offer>>,
    paired: Mutex<HashMap<String, String>>,
    paired_path: PathBuf,
    policy: PathPolicy,
    max_file_bytes: u64,
    active: AtomicUsize,
    stop: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub struct Node {
    shared: Arc<Shared>,
    addr: SocketAddr,
    handle: Option<JoinHandle<()>>,
}

impl Node {
    pub fn start(config: NodeConfig) -> Result<Self, NodeError> {
        if !config.enabled {
            return Err(NodeError::Disabled);
        }
        let setup = |e: String| NodeError::Setup(e);
        let identity = Identity::load_or_create(&config.state_dir).map_err(setup)?;
        let tls = tls::server_config(&identity).map_err(setup)?;
        let policy = PathPolicy::new(&config.folder).map_err(|e| setup(e.to_string()))?;
        let paired_path = config.state_dir.join("paired.json");
        let paired: HashMap<String, String> = std::fs::read(&paired_path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        let listener = TcpListener::bind(config.bind).map_err(|e| setup(e.to_string()))?;
        listener.set_nonblocking(true).map_err(|e| setup(e.to_string()))?;
        let addr = listener.local_addr().map_err(|e| setup(e.to_string()))?;
        let shared = Arc::new(Shared {
            tls,
            fingerprint: pairing::fingerprint(&identity.cert_der),
            offer: Mutex::new(None),
            paired: Mutex::new(paired),
            paired_path,
            policy,
            max_file_bytes: config.max_file_bytes,
            active: AtomicUsize::new(0),
            stop: AtomicBool::new(false),
        });
        let accept_shared = Arc::clone(&shared);
        let handle = std::thread::Builder::new()
            .name("render-node-accept".into())
            .spawn(move || {
                let _ = catch_unwind(AssertUnwindSafe(|| accept_loop(&listener, &accept_shared)));
            })
            .map_err(|e| setup(e.to_string()))?;
        Ok(Self { shared, addr, handle: Some(handle) })
    }

    pub fn local_addr(&self) -> SocketAddr {
        self.addr
    }

    /// The SHA-256 fingerprint of the node's certificate, as shown next to the pairing code.
    pub fn fingerprint(&self) -> &str {
        &self.shared.fingerprint
    }

    pub fn folder(&self) -> &Path {
        self.shared.policy.root()
    }

    /// A new one-time pairing code; the older one stops working.
    pub fn new_pairing_code(&self) -> Result<String, NodeError> {
        let offer = Offer::new().map_err(NodeError::Setup)?;
        let code = offer.code().to_string();
        *lock(&self.shared.offer) = Some(offer);
        Ok(code)
    }

    pub fn paired_count(&self) -> usize {
        lock(&self.shared.paired).len()
    }

    pub fn stop(mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for Node {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::SeqCst);
    }
}

fn accept_loop(listener: &TcpListener, shared: &Arc<Shared>) {
    while !shared.stop.load(Ordering::SeqCst) {
        match listener.accept() {
            Ok((stream, _)) => {
                if shared.active.fetch_add(1, Ordering::SeqCst) >= MAX_CONNECTIONS {
                    shared.active.fetch_sub(1, Ordering::SeqCst);
                    continue; // dropped: the node does not answer a flood
                }
                let connection = Arc::clone(shared);
                let spawned = std::thread::Builder::new().name("render-node-conn".into()).spawn(move || {
                    let _ = catch_unwind(AssertUnwindSafe(|| serve(stream, &connection)));
                    connection.active.fetch_sub(1, Ordering::SeqCst);
                });
                if spawned.is_err() {
                    shared.active.fetch_sub(1, Ordering::SeqCst);
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => std::thread::sleep(Duration::from_millis(100)),
        }
    }
}

fn deny<S: std::io::Read + std::io::Write>(tls: &mut S, why: &str) {
    let _ = wire::write_frame(tls, &Message::Denied { reason: why.into() });
}

fn serve(stream: TcpStream, shared: &Shared) {
    let _ = stream.set_nodelay(true);
    let _ = stream.set_read_timeout(Some(PRE_AUTH_TIMEOUT));
    let _ = stream.set_write_timeout(Some(PRE_AUTH_TIMEOUT));
    let Ok(conn) = ServerConnection::new(Arc::clone(&shared.tls)) else { return };
    let mut tls = StreamOwned::new(conn, stream);
    let Ok(server_nonce) = pairing::random_hex(16) else { return };
    if wire::write_frame(&mut tls, &Message::Challenge { protocol: PROTOCOL, nonce: server_nonce.clone() }).is_err() {
        return;
    }
    let first = match wire::read_frame(&mut tls, MAX_FRAME_PRE_AUTH) {
        Ok(message) => message,
        Err(_) => return,
    };
    let fp = shared.fingerprint.as_str();
    match first {
        Message::Pair { nonce, proof } => {
            let secret = {
                let mut offer = lock(&shared.offer);
                match offer.as_mut() {
                    Some(o) if o.usable() => o.secret(),
                    _ => {
                        drop(offer);
                        deny(&mut tls, "no pairing offer");
                        return;
                    }
                }
            };
            let expected = pairing::proof(&secret, "pair", fp, &server_nonce, &nonce);
            if !pairing::same(&expected, &proof) {
                if let Some(o) = lock(&shared.offer).as_mut() {
                    o.note_failure();
                }
                deny(&mut tls, "denied");
                return;
            }
            // one use: the offer is gone before the answer is sent
            *lock(&shared.offer) = None;
            let (Ok(id), Ok(token)) = (pairing::random_hex(16), pairing::random_hex(32)) else { return };
            {
                let mut paired = lock(&shared.paired);
                if paired.len() >= MAX_PAIRED {
                    drop(paired);
                    deny(&mut tls, "too many paired editors");
                    return;
                }
                paired.insert(id.clone(), token.clone());
                if let Ok(json) = serde_json::to_vec(&*paired) {
                    let _ = tls::write_private(&shared.paired_path, &json);
                }
            }
            let node_proof = pairing::proof(&secret, "pair-node", fp, &server_nonce, &nonce);
            if wire::write_frame(&mut tls, &Message::Paired { id, token, proof: node_proof }).is_err() {
                return;
            }
        }
        Message::Auth { id, nonce, proof } => {
            let token = lock(&shared.paired).get(&id).cloned();
            let expected = token.as_ref().map(|t| pairing::proof(t.as_bytes(), "auth", fp, &server_nonce, &nonce)).unwrap_or_default();
            if !pairing::same(&expected, &proof) {
                deny(&mut tls, "denied");
                return;
            }
            let secret = token.unwrap_or_default();
            let node_proof = pairing::proof(secret.as_bytes(), "auth-node", fp, &server_nonce, &nonce);
            if wire::write_frame(&mut tls, &Message::Ok { proof: node_proof }).is_err() {
                return;
            }
        }
        _ => {
            deny(&mut tls, "pair or authenticate first");
            return;
        }
    }
    let _ = tls.sock.set_read_timeout(Some(IDLE_TIMEOUT));
    let _ = tls.sock.set_write_timeout(Some(IDLE_TIMEOUT));
    loop {
        match wire::read_frame(&mut tls, MAX_FRAME) {
            Ok(Message::Ping) => {
                if wire::write_frame(&mut tls, &Message::Pong).is_err() {
                    return;
                }
            }
            Ok(Message::Put { name, size, sha256 }) => {
                if !handle_put(&mut tls, shared, &name, size, &sha256) {
                    return;
                }
            }
            Ok(Message::Get { name }) => {
                if !handle_get(&mut tls, shared, &name) {
                    return;
                }
            }
            Ok(_) => {
                deny(&mut tls, "not supported");
                return;
            }
            Err(WireError::Io(_)) | Err(_) => return,
        }
    }
}

/// The suffix of a file being received; a finished file never carries it.
const PART: &str = ".part";

/// Receive one file. `false` when the connection must be closed.
fn handle_put<S: std::io::Read + std::io::Write>(tls: &mut S, shared: &Shared, name: &str, size: u64, sha256: &str) -> bool {
    if name.ends_with(PART) || !transfer::is_sha256(sha256) || size > shared.max_file_bytes {
        deny(tls, "refused");
        return false;
    }
    let Ok(target) = shared.policy.resolve(name) else {
        deny(tls, "path refused");
        return false;
    };
    let Ok(suffix) = pairing::random_hex(8) else { return false };
    let Ok(part) = shared.policy.resolve(&format!("{name}.{suffix}{PART}")) else {
        deny(tls, "path refused");
        return false;
    };
    if let Some(parent) = target.parent()
        && std::fs::create_dir_all(parent).is_err()
    {
        deny(tls, "cannot store");
        return false;
    }
    if wire::write_frame(tls, &Message::PutReady).is_err() {
        return false;
    }
    let received = transfer::receive_body(tls, &part, size, sha256);
    let stored = received.is_ok() && std::fs::rename(&part, &target).is_ok();
    if !stored {
        let _ = std::fs::remove_file(&part);
        deny(tls, "not stored");
        return false;
    }
    wire::write_frame(tls, &Message::Stored { sha256: sha256.to_string() }).is_ok()
}

/// Send one file back. `false` when the connection must be closed.
fn handle_get<S: std::io::Read + std::io::Write>(tls: &mut S, shared: &Shared, name: &str) -> bool {
    let target = match shared.policy.resolve(name) {
        Ok(path) if !name.ends_with(PART) && path.is_file() => path,
        _ => {
            deny(tls, "no such file");
            return false;
        }
    };
    let Ok((size, sha256)) = transfer::digest(&target) else {
        deny(tls, "cannot read");
        return false;
    };
    wire::write_frame(tls, &Message::Blob { size, sha256 }).is_ok() && transfer::send_body(tls, &target, size).is_ok()
}
