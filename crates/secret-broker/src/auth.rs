//! Peer verification (D-SB1) and broker-side write authorization (D-SB3).
//!
//! - Peer verification uses kernel SO_PEERCRED (UID/GID/PID) and computes the SHA-256
//!   digest of /proc/<pid>/exe. Allowlisted helpers receive ClientRole::Helper; all other
//!   same-UID peers receive ClientRole::Metadata (status / list_meta / audit_log only).
//! - Write authorization gates put / rotate / delete behind an Authorizer trait with
//!   production Linux polkit (pkcheck) and vault-passphrase confirmation implementations.

use std::fmt;
use std::fs::File;
use std::io::Read;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::process::Command;

use rustix::net::sockopt;
use sha2::{Digest, Sha256};

use crate::error::{BrokerError, Result};
use crate::types::{ClientRole, PeerIdentity, SecretBytes, SecretKey};

/// Default polkit action id for secret broker write operations.
pub const DEFAULT_POLKIT_ACTION_ID: &str = "org.cfa4.secret-broker.modify";

/// An allowlisted helper binary identified by its expected SHA-256 executable digest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllowedHelper {
    pub name: String,
    pub exe_sha256: String,
}

impl AllowedHelper {
    /// Construct and validate an allowlist entry (64 lowercase hex characters).
    pub fn new(name: impl Into<String>, exe_sha256: impl Into<String>) -> Result<Self> {
        let name = name.into();
        let hash = exe_sha256.into().to_ascii_lowercase();
        if name.is_empty() || name.len() > 128 {
            return Err(BrokerError::InvalidRequest("invalid helper name in allowlist".into()));
        }
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(BrokerError::InvalidRequest("helper exe_sha256 must be 64 hex chars".into()));
        }
        Ok(Self { name, exe_sha256: hash })
    }
}

/// Allowlist policy determining which peer UID and executable hashes get ClientRole::Helper.
#[derive(Clone, Debug)]
pub struct PeerPolicy {
    pub expected_uid: u32,
    pub helpers: Vec<AllowedHelper>,
}

impl PeerPolicy {
    /// Create a policy for the current process effective UID with the given allowlisted helpers.
    #[must_use]
    pub fn current_user(helpers: Vec<AllowedHelper>) -> Self {
        let uid = rustix::process::geteuid().as_raw();
        Self { expected_uid: uid, helpers }
    }

    /// Classify a kernel-verified peer into Helper, Metadata, or PermissionDenied.
    pub fn classify(&self, peer: &PeerIdentity) -> Result<ClientRole> {
        if peer.uid != self.expected_uid {
            return Err(BrokerError::PermissionDenied(format!("peer UID {} does not match broker UID {}", peer.uid, self.expected_uid)));
        }
        if let Some(exe_hash) = peer.exe_sha256.as_deref()
            && self.helpers.iter().any(|h| constant_time_eq(h.exe_sha256.as_bytes(), exe_hash.as_bytes()))
        {
            return Ok(ClientRole::Helper);
        }
        Ok(ClientRole::Metadata)
    }
}

/// Compute the lowercase hex SHA-256 digest of a file on disk.
pub fn sha256_file(path: &Path) -> Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hex_lower(&hasher.finalize()))
}

/// Compute the lowercase hex SHA-256 digest of the current process executable (/proc/self/exe).
pub fn current_exe_sha256() -> Result<String> {
    sha256_file(Path::new("/proc/self/exe"))
}

/// Inspect a connected Unix-domain socket peer via SO_PEERCRED and /proc/<pid>/exe.
pub fn identify_peer(stream: &UnixStream) -> Result<PeerIdentity> {
    let cred = sockopt::socket_peercred(stream).map_err(|e| BrokerError::PermissionDenied(format!("SO_PEERCRED failed: {e}")))?;
    let pid = cred.pid.as_raw_nonzero().get() as u32;
    let uid = cred.uid.as_raw();
    let gid = cred.gid.as_raw();
    let proc_exe = format!("/proc/{pid}/exe");
    let proc_exe_path = Path::new(&proc_exe);
    let exe_path = std::fs::read_link(proc_exe_path).ok().map(|p| p.to_string_lossy().into_owned());
    let exe_sha256 = sha256_file(proc_exe_path).ok();
    Ok(PeerIdentity { pid, uid, gid, exe_path, exe_sha256 })
}

/// Write operation kind subject to D-SB3 broker-side authorization.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WriteOp {
    Put,
    Rotate,
    Delete,
}

impl WriteOp {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Put => "put",
            Self::Rotate => "rotate",
            Self::Delete => "delete",
        }
    }
}

/// Context passed to an Authorizer before mutating the vault (D-SB3).
pub struct AuthRequest {
    pub op: WriteOp,
    pub key: SecretKey,
    pub peer: PeerIdentity,
    /// Optional confirmation passphrase received over SCM_RIGHTS FD (never from JSON).
    pub confirmation_passphrase: Option<SecretBytes>,
}

impl fmt::Debug for AuthRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthRequest")
            .field("op", &self.op)
            .field("key", &self.key)
            .field("peer", &self.peer)
            .field("confirmation_passphrase", &self.confirmation_passphrase.as_ref().map(|_| "<secret>"))
            .finish()
    }
}

/// Broker-side authorization gate for put / rotate / delete (D-SB3).
pub trait Authorizer: Send + Sync {
    /// Return Ok(()) to allow the mutation, or Err(BrokerError::AuthorizationDenied(_)) to reject.
    fn authorize(&self, req: &AuthRequest) -> Result<()>;
}

/// Fail-closed authorizer that denies every write operation.
#[derive(Clone, Copy, Debug, Default)]
pub struct AlwaysDenyAuthorizer;

impl Authorizer for AlwaysDenyAuthorizer {
    fn authorize(&self, req: &AuthRequest) -> Result<()> {
        Err(BrokerError::AuthorizationDenied(format!("write operation {} denied by fail-closed policy", req.op.as_str())))
    }
}

/// Linux polkit (pkcheck) authorizer (D-SB3).
///
/// Invokes pkcheck with --action-id <id> --process <pid>,<start_time>,<uid> --allow-user-interaction.
#[derive(Clone, Debug)]
pub struct PolkitAuthorizer {
    pub action_id: String,
    pub pkcheck_bin: String,
}

impl Default for PolkitAuthorizer {
    fn default() -> Self {
        Self { action_id: DEFAULT_POLKIT_ACTION_ID.to_string(), pkcheck_bin: "pkcheck".to_string() }
    }
}

impl Authorizer for PolkitAuthorizer {
    fn authorize(&self, req: &AuthRequest) -> Result<()> {
        let start_time =
            read_proc_start_time(req.peer.pid).ok_or_else(|| BrokerError::AuthorizationDenied("cannot read peer start time for polkit check".into()))?;
        let process_arg = format!("{},{},{}", req.peer.pid, start_time, req.peer.uid);
        let status = Command::new(&self.pkcheck_bin)
            .args(["--action-id", &self.action_id, "--process", &process_arg, "--allow-user-interaction"])
            .status()
            .map_err(|e| BrokerError::AuthorizationDenied(format!("polkit pkcheck failed to run: {e}")))?;
        if status.success() { Ok(()) } else { Err(BrokerError::AuthorizationDenied(format!("polkit denied {} for key {}", req.op.as_str(), req.key))) }
    }
}

/// Vault-passphrase confirmation authorizer (D-SB3).
///
/// Verifies that the caller supplied the vault passphrase via SCM_RIGHTS FD.
pub struct PassphraseAuthorizer {
    vault_path: std::path::PathBuf,
}

impl PassphraseAuthorizer {
    #[must_use]
    pub fn new(vault_path: std::path::PathBuf) -> Self {
        Self { vault_path }
    }
}

impl Authorizer for PassphraseAuthorizer {
    fn authorize(&self, req: &AuthRequest) -> Result<()> {
        let Some(pass) = req.confirmation_passphrase.as_ref() else {
            return Err(BrokerError::AuthorizationDenied("confirmation passphrase FD is required for write operations".into()));
        };
        let vault = crate::vault::Vault::new(self.vault_path.clone(), crate::vault::DEFAULT_IDLE_TIMEOUT);
        vault.verify_passphrase(pass).map_err(|_| BrokerError::AuthorizationDenied("vault passphrase confirmation failed".into()))
    }
}

/// Hybrid D-SB3 authorizer: accepts vault-passphrase confirmation if supplied, otherwise runs polkit.
pub struct PolkitOrPassphraseAuthorizer {
    pub polkit: PolkitAuthorizer,
    pub passphrase: PassphraseAuthorizer,
}

impl PolkitOrPassphraseAuthorizer {
    #[must_use]
    pub fn new(vault_path: std::path::PathBuf, action_id: Option<String>) -> Self {
        let mut polkit = PolkitAuthorizer::default();
        if let Some(id) = action_id {
            polkit.action_id = id;
        }
        Self { polkit, passphrase: PassphraseAuthorizer::new(vault_path) }
    }
}

impl Authorizer for PolkitOrPassphraseAuthorizer {
    fn authorize(&self, req: &AuthRequest) -> Result<()> {
        if req.confirmation_passphrase.is_some() { self.passphrase.authorize(req) } else { self.polkit.authorize(req) }
    }
}

/// Read field 22 (starttime in clock ticks) from /proc/<pid>/stat for polkit --process.
pub fn read_proc_start_time(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    // Process comm (field 2) is enclosed in parentheses and may contain spaces or parens.
    let after_comm = stat.rsplit_once(')')?.1;
    // After ") ", field 3 (state) is index 0, so field 22 (starttime) is index 19.
    after_comm.split_whitespace().nth(19)?.parse::<u64>().ok()
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}
