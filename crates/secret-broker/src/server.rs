//! Unix-domain socket Secret Broker server (D-SB1, D-SB2, D-SB3).
//!
//! Binds a 0600 Unix stream socket inside a 0700 runtime directory, verifies every peer with
//! SO_PEERCRED + /proc/<pid>/exe SHA-256, separates Metadata and Helper roles, enforces
//! Authorizer checks before put/rotate/delete, leases secrets strictly over SCM_RIGHTS sealed
//! memfd descriptors, enforces idle auto-lock, and maintains a value-less structured audit log.

use std::collections::VecDeque;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::fs::{FileTypeExt, OpenOptionsExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::auth::{AuthRequest, Authorizer, PeerPolicy, WriteOp, identify_peer};
use crate::error::{BrokerError, ErrorCode, Result};
use crate::fd_lease::{create_sealed_memfd, read_passphrase_fd, read_secret_value_fd, recv_frame, send_frame};
use crate::protocol::{BrokerStatus, Request, Response, ResponseData};
use crate::types::{AuditEntry, AuditOp, AuditOutcome, ClientRole, DEFAULT_AUDIT_CAPACITY, MAX_REQUEST_BYTES, PeerIdentity, SecretKey, now_rfc3339};
use crate::vault::Vault;

/// Default per-connection read/write timeout.
pub const DEFAULT_IO_TIMEOUT: Duration = Duration::from_secs(5);

/// Value-less structured audit log (in-memory ring + optional 0600 JSONL file).
pub struct AuditLog {
    entries: VecDeque<AuditEntry>,
    capacity: usize,
    file_path: Option<PathBuf>,
}

impl AuditLog {
    #[must_use]
    pub fn new(capacity: usize, file_path: Option<PathBuf>) -> Self {
        let cap = capacity.max(1);
        Self { entries: VecDeque::with_capacity(cap), capacity: cap, file_path }
    }

    /// Record an audit event. Never accepts or logs secret values.
    pub fn record(&mut self, entry: AuditEntry) {
        if let Some(path) = &self.file_path
            && let Ok(line) = serde_json::to_string(&entry)
        {
            if let Some(parent) = path.parent()
                && !parent.exists()
            {
                let _ = fs::create_dir_all(parent);
                let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
            }
            if let Ok(mut file) = OpenOptions::new().create(true).append(true).mode(0o600).open(path) {
                let _ = writeln!(file, "{line}");
            }
        }
        if self.entries.len() >= self.capacity {
            let _ = self.entries.pop_front();
        }
        self.entries.push_back(entry);
    }

    /// Return up to limit most recent audit entries (oldest first within the slice).
    #[must_use]
    pub fn recent(&self, limit: Option<usize>) -> Vec<AuditEntry> {
        let max = limit.unwrap_or(self.entries.len()).min(self.entries.len());
        let skip = self.entries.len().saturating_sub(max);
        self.entries.iter().skip(skip).cloned().collect()
    }
}

/// Configuration for BrokerServer.
pub struct BrokerConfig {
    pub socket_path: PathBuf,
    pub vault_path: PathBuf,
    pub idle_timeout: Duration,
    pub audit_log_path: Option<PathBuf>,
    pub peer_policy: PeerPolicy,
    pub io_timeout: Duration,
}

/// Running Secret Broker server bound to a Unix domain socket.
pub struct BrokerServer {
    socket_path: PathBuf,
    listener: UnixListener,
    vault: Vault,
    audit: AuditLog,
    peer_policy: PeerPolicy,
    authorizer: Arc<dyn Authorizer>,
    io_timeout: Duration,
}

impl BrokerServer {
    /// Bind the 0600 Unix domain socket (inside a 0700 parent directory) and prepare the server.
    pub fn bind(config: BrokerConfig, authorizer: Arc<dyn Authorizer>) -> Result<Self> {
        let vault = Vault::new(config.vault_path, config.idle_timeout);
        Self::bind_with_vault(config.socket_path, vault, config.audit_log_path, config.peer_policy, authorizer, config.io_timeout)
    }

    /// Bind the Unix domain socket using an already-constructed Vault (e.g. freshly initialized).
    pub fn bind_with_vault(
        socket_path: PathBuf,
        vault: Vault,
        audit_log_path: Option<PathBuf>,
        peer_policy: PeerPolicy,
        authorizer: Arc<dyn Authorizer>,
        io_timeout: Duration,
    ) -> Result<Self> {
        prepare_socket_dir(&socket_path)?;
        remove_stale_socket(&socket_path)?;
        let listener = UnixListener::bind(&socket_path)?;
        fs::set_permissions(&socket_path, fs::Permissions::from_mode(0o600))?;
        listener.set_nonblocking(true)?;
        let audit = AuditLog::new(DEFAULT_AUDIT_CAPACITY, audit_log_path);
        Ok(Self { socket_path, listener, vault, audit, peer_policy, authorizer, io_timeout })
    }

    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    /// Accept and serve requests until shutdown is set to true.
    pub fn run_until(&mut self, shutdown: &AtomicBool) -> Result<()> {
        while !shutdown.load(Ordering::Relaxed) {
            self.check_idle_auto_lock();
            match self.listener.accept() {
                Ok((stream, _addr)) => {
                    let _ = self.handle_connection(stream);
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(BrokerError::Io(e)),
            }
        }
        self.vault.lock();
        let _ = fs::remove_file(&self.socket_path);
        Ok(())
    }

    fn check_idle_auto_lock(&mut self) {
        if self.vault.check_idle_lock(Instant::now()) {
            self.audit.record(AuditEntry {
                timestamp: now_rfc3339(),
                op: AuditOp::AutoLock,
                key: None,
                caller_pid: None,
                caller_uid: None,
                caller_exe_sha256: None,
                outcome: AuditOutcome::Ok,
                detail: Some("idle_timeout_expired".into()),
            });
        }
    }

    fn handle_connection(&mut self, stream: UnixStream) -> Result<()> {
        stream.set_nonblocking(false)?;
        stream.set_read_timeout(Some(self.io_timeout))?;
        stream.set_write_timeout(Some(self.io_timeout))?;

        let peer = match identify_peer(&stream) {
            Ok(p) => p,
            Err(e) => {
                self.send_error(&stream, &e);
                return Ok(());
            }
        };

        let role = match self.peer_policy.classify(&peer) {
            Ok(r) => r,
            Err(e) => {
                self.record_peer_audit(AuditOp::Status, None, &peer, AuditOutcome::Denied, Some("uid_mismatch"));
                self.send_error(&stream, &e);
                return Ok(());
            }
        };

        let (line, fds) = match recv_frame(&stream, MAX_REQUEST_BYTES) {
            Ok(frame) => frame,
            Err(e) => {
                self.send_error(&stream, &e);
                return Ok(());
            }
        };

        let req: Request = match serde_json::from_slice(&line) {
            Ok(r) => r,
            Err(e) => {
                let err = BrokerError::InvalidRequest(format!("malformed request JSON: {e}"));
                self.send_error(&stream, &err);
                return Ok(());
            }
        };

        self.check_idle_auto_lock();
        let (resp, out_fd) = self.dispatch(req, fds, &peer, role);
        let json = match serde_json::to_vec(&resp) {
            Ok(j) => j,
            Err(e) => {
                let fallback = Response::Err { code: ErrorCode::InternalError, message: format!("response serialization failed: {e}") };
                serde_json::to_vec(&fallback).unwrap_or_default()
            }
        };
        if let Some(fd) = out_fd.as_ref() {
            send_frame(&stream, &json, &[fd.as_fd()])?;
        } else {
            send_frame(&stream, &json, &[])?;
        }
        Ok(())
    }

    fn dispatch(&mut self, req: Request, fds: Vec<OwnedFd>, peer: &PeerIdentity, role: ClientRole) -> (Response, Option<OwnedFd>) {
        let op = request_audit_op(&req);
        let key_opt = request_key(&req).map(|k| k.as_str().to_string());

        if role == ClientRole::Metadata && !matches!(req, Request::Status | Request::ListMeta | Request::AuditLog { .. } | Request::Lock) {
            self.record_peer_audit(op, key_opt, peer, AuditOutcome::Denied, Some("metadata_role_only"));
            return (Response::Err { code: ErrorCode::PermissionDenied, message: "caller executable is not allowlisted for secret operations".into() }, None);
        }

        let now = Instant::now();
        match req {
            Request::Status => {
                let status = BrokerStatus {
                    locked: self.vault.is_locked(),
                    vault_exists: self.vault.vault_exists(),
                    secret_count: self.vault.secret_count(),
                    idle_timeout_secs: self.vault.idle_timeout().as_secs(),
                    role,
                };
                self.record_peer_audit(AuditOp::Status, None, peer, AuditOutcome::Ok, None);
                (Response::Ok { data: ResponseData::Status { status } }, None)
            }
            Request::ListMeta => match self.vault.list_meta(now) {
                Ok(items) => {
                    self.record_peer_audit(AuditOp::ListMeta, None, peer, AuditOutcome::Ok, None);
                    (Response::Ok { data: ResponseData::MetaList { items } }, None)
                }
                Err(e) => self.fail(AuditOp::ListMeta, None, peer, e),
            },
            Request::AuditLog { limit } => {
                self.record_peer_audit(AuditOp::AuditLog, None, peer, AuditOutcome::Ok, None);
                let entries = self.audit.recent(limit);
                (Response::Ok { data: ResponseData::AuditLog { entries } }, None)
            }
            Request::Unlock => {
                let mut iter = fds.into_iter();
                let Some(pass_fd) = iter.next() else {
                    return self.fail(AuditOp::Unlock, None, peer, BrokerError::InvalidRequest("unlock requires passphrase via SCM_RIGHTS FD".into()));
                };
                if iter.next().is_some() {
                    return self.fail(AuditOp::Unlock, None, peer, BrokerError::InvalidRequest("unlock accepts exactly one FD".into()));
                }
                let pass = match read_passphrase_fd(pass_fd) {
                    Ok(p) => p,
                    Err(e) => return self.fail(AuditOp::Unlock, None, peer, e),
                };
                match self.vault.unlock(&pass, now) {
                    Ok(()) => {
                        self.record_peer_audit(AuditOp::Unlock, None, peer, AuditOutcome::Ok, None);
                        (Response::Ok { data: ResponseData::Unlocked }, None)
                    }
                    Err(e) => self.fail(AuditOp::Unlock, None, peer, e),
                }
            }
            Request::Lock => {
                self.vault.lock();
                self.record_peer_audit(AuditOp::Lock, None, peer, AuditOutcome::Ok, None);
                (Response::Ok { data: ResponseData::Locked }, None)
            }
            Request::Lease { key } => {
                if !fds.is_empty() {
                    return self.fail(AuditOp::Lease, Some(key.to_string()), peer, BrokerError::InvalidRequest("lease does not accept input FDs".into()));
                }
                match self.vault.get_secret(&key, now) {
                    Ok((meta, secret)) => match create_sealed_memfd(secret.as_bytes()) {
                        Ok(memfd) => {
                            self.record_peer_audit(AuditOp::Lease, Some(key.to_string()), peer, AuditOutcome::Ok, None);
                            (Response::Ok { data: ResponseData::Leased { meta } }, Some(memfd))
                        }
                        Err(e) => self.fail(AuditOp::Lease, Some(key.to_string()), peer, e),
                    },
                    Err(e) => self.fail(AuditOp::Lease, Some(key.to_string()), peer, e),
                }
            }
            Request::Put { key, provider, label } => {
                if let Err(e) = key.validate() {
                    return self.fail(AuditOp::Put, Some(key.to_string()), peer, e);
                }
                let mut iter = fds.into_iter();
                let Some(secret_fd) = iter.next() else {
                    return self.fail(
                        AuditOp::Put,
                        Some(key.to_string()),
                        peer,
                        BrokerError::InvalidRequest("put requires secret value via SCM_RIGHTS FD".into()),
                    );
                };
                let confirm = match iter.next() {
                    Some(fd) => match read_passphrase_fd(fd) {
                        Ok(p) => Some(p),
                        Err(e) => return self.fail(AuditOp::Put, Some(key.to_string()), peer, e),
                    },
                    None => None,
                };
                let auth_req = AuthRequest { op: WriteOp::Put, key: key.clone(), peer: peer.clone(), confirmation_passphrase: confirm };
                if let Err(e) = self.authorizer.authorize(&auth_req) {
                    return self.fail(AuditOp::Put, Some(key.to_string()), peer, e);
                }
                let secret = match read_secret_value_fd(secret_fd) {
                    Ok(s) => s,
                    Err(e) => return self.fail(AuditOp::Put, Some(key.to_string()), peer, e),
                };
                match self.vault.put_secret(key.clone(), secret, provider, label, now) {
                    Ok(meta) => {
                        self.record_peer_audit(AuditOp::Put, Some(key.to_string()), peer, AuditOutcome::Ok, None);
                        (Response::Ok { data: ResponseData::Stored { meta } }, None)
                    }
                    Err(e) => self.fail(AuditOp::Put, Some(key.to_string()), peer, e),
                }
            }
            Request::Rotate { key } => {
                if let Err(e) = key.validate() {
                    return self.fail(AuditOp::Rotate, Some(key.to_string()), peer, e);
                }
                let mut iter = fds.into_iter();
                let Some(secret_fd) = iter.next() else {
                    return self.fail(
                        AuditOp::Rotate,
                        Some(key.to_string()),
                        peer,
                        BrokerError::InvalidRequest("rotate requires new secret via SCM_RIGHTS FD".into()),
                    );
                };
                let confirm = match iter.next() {
                    Some(fd) => match read_passphrase_fd(fd) {
                        Ok(p) => Some(p),
                        Err(e) => return self.fail(AuditOp::Rotate, Some(key.to_string()), peer, e),
                    },
                    None => None,
                };
                let auth_req = AuthRequest { op: WriteOp::Rotate, key: key.clone(), peer: peer.clone(), confirmation_passphrase: confirm };
                if let Err(e) = self.authorizer.authorize(&auth_req) {
                    return self.fail(AuditOp::Rotate, Some(key.to_string()), peer, e);
                }
                let secret = match read_secret_value_fd(secret_fd) {
                    Ok(s) => s,
                    Err(e) => return self.fail(AuditOp::Rotate, Some(key.to_string()), peer, e),
                };
                match self.vault.rotate_secret(&key, secret, now) {
                    Ok(meta) => {
                        self.record_peer_audit(AuditOp::Rotate, Some(key.to_string()), peer, AuditOutcome::Ok, None);
                        (Response::Ok { data: ResponseData::Stored { meta } }, None)
                    }
                    Err(e) => self.fail(AuditOp::Rotate, Some(key.to_string()), peer, e),
                }
            }
            Request::Delete { key } => {
                if let Err(e) = key.validate() {
                    return self.fail(AuditOp::Delete, Some(key.to_string()), peer, e);
                }
                let mut iter = fds.into_iter();
                let confirm = match iter.next() {
                    Some(fd) => match read_passphrase_fd(fd) {
                        Ok(p) => Some(p),
                        Err(e) => return self.fail(AuditOp::Delete, Some(key.to_string()), peer, e),
                    },
                    None => None,
                };
                if iter.next().is_some() {
                    return self.fail(
                        AuditOp::Delete,
                        Some(key.to_string()),
                        peer,
                        BrokerError::InvalidRequest("delete accepts at most one confirmation FD".into()),
                    );
                }
                let auth_req = AuthRequest { op: WriteOp::Delete, key: key.clone(), peer: peer.clone(), confirmation_passphrase: confirm };
                if let Err(e) = self.authorizer.authorize(&auth_req) {
                    return self.fail(AuditOp::Delete, Some(key.to_string()), peer, e);
                }
                match self.vault.delete_secret(&key, now) {
                    Ok(()) => {
                        self.record_peer_audit(AuditOp::Delete, Some(key.to_string()), peer, AuditOutcome::Ok, None);
                        (Response::Ok { data: ResponseData::Deleted { key } }, None)
                    }
                    Err(e) => self.fail(AuditOp::Delete, Some(key.to_string()), peer, e),
                }
            }
        }
    }

    fn fail(&mut self, op: AuditOp, key: Option<String>, peer: &PeerIdentity, err: BrokerError) -> (Response, Option<OwnedFd>) {
        let outcome = match err.code() {
            ErrorCode::PermissionDenied => AuditOutcome::Denied,
            ErrorCode::AuthorizationDenied => AuditOutcome::AuthDenied,
            ErrorCode::VaultLocked | ErrorCode::NoSecretStore => AuditOutcome::Locked,
            ErrorCode::NotFound => AuditOutcome::NotFound,
            _ => AuditOutcome::Error,
        };
        let detail = format!("{:?}", err.code());
        self.record_peer_audit(op, key, peer, outcome, Some(&detail));
        (Response::Err { code: err.code(), message: err.to_string() }, None)
    }

    fn record_peer_audit(&mut self, op: AuditOp, key: Option<String>, peer: &PeerIdentity, outcome: AuditOutcome, detail: Option<&str>) {
        self.audit.record(AuditEntry {
            timestamp: now_rfc3339(),
            op,
            key,
            caller_pid: Some(peer.pid),
            caller_uid: Some(peer.uid),
            caller_exe_sha256: peer.exe_sha256.clone(),
            outcome,
            detail: detail.map(str::to_string),
        });
    }

    fn send_error(&self, stream: &UnixStream, err: &BrokerError) {
        let resp = Response::Err { code: err.code(), message: err.to_string() };
        if let Ok(json) = serde_json::to_vec(&resp) {
            let _ = send_frame(stream, &json, &[]);
        }
    }
}

fn request_audit_op(req: &Request) -> AuditOp {
    match req {
        Request::Status => AuditOp::Status,
        Request::ListMeta => AuditOp::ListMeta,
        Request::AuditLog { .. } => AuditOp::AuditLog,
        Request::Unlock => AuditOp::Unlock,
        Request::Lock => AuditOp::Lock,
        Request::Lease { .. } => AuditOp::Lease,
        Request::Put { .. } => AuditOp::Put,
        Request::Rotate { .. } => AuditOp::Rotate,
        Request::Delete { .. } => AuditOp::Delete,
    }
}

fn request_key(req: &Request) -> Option<&SecretKey> {
    match req {
        Request::Lease { key } | Request::Put { key, .. } | Request::Rotate { key } | Request::Delete { key } => Some(key),
        _ => None,
    }
}

fn prepare_socket_dir(socket_path: &Path) -> Result<()> {
    let Some(parent) = socket_path.parent() else {
        return Err(BrokerError::InvalidRequest("socket path has no parent directory".into()));
    };
    if parent.as_os_str().is_empty() {
        return Ok(());
    }
    if !parent.exists() {
        fs::create_dir_all(parent)?;
    }
    let meta = fs::symlink_metadata(parent)?;
    if !meta.file_type().is_dir() {
        return Err(BrokerError::InvalidRequest("socket parent is not a directory".into()));
    }
    fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    Ok(())
}

fn remove_stale_socket(socket_path: &Path) -> Result<()> {
    match fs::symlink_metadata(socket_path) {
        Ok(meta) => {
            if meta.file_type().is_socket() {
                fs::remove_file(socket_path)?;
                Ok(())
            } else {
                Err(BrokerError::InvalidRequest("socket path exists and is not a Unix socket".into()))
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(BrokerError::Io(e)),
    }
}
