//! Unix-domain socket client for the CFA4 Secret Broker (D-SB1).
//!
//! Transfers secrets and passphrases exclusively via sealed SCM_RIGHTS memfd descriptors.

use std::os::fd::{AsFd, OwnedFd};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::error::{BrokerError, Result};
use crate::fd_lease::{create_sealed_memfd, read_secret_value_fd, recv_frame, send_frame};
use crate::protocol::{BrokerStatus, Request, Response, ResponseData};
use crate::types::{AuditEntry, MAX_RESPONSE_BYTES, SecretBytes, SecretKey, SecretMeta};

/// Environment variable overriding the Secret Broker Unix-domain socket path.
pub const SOCKET_ENV: &str = "CFA4_SECRET_BROKER_SOCKET";

/// Resolve the default Secret Broker Unix-domain socket path on Linux.
///
/// Uses `CFA4_SECRET_BROKER_SOCKET` when set and non-empty; otherwise
/// `$XDG_RUNTIME_DIR/cfa4/secret-broker.sock`. Returns `None` when neither is set.
#[must_use]
pub fn default_socket_path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(SOCKET_ENV).filter(|v| !v.is_empty()) {
        return Some(PathBuf::from(p));
    }
    let runtime_dir = std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty())?;
    Some(PathBuf::from(runtime_dir).join("cfa4").join("secret-broker.sock"))
}

/// Client communicating with a running cfa4-secret-broker over its Unix domain socket.
#[derive(Clone, Debug)]
pub struct BrokerClient {
    socket_path: PathBuf,
    timeout: Duration,
}

impl BrokerClient {
    #[must_use]
    pub fn new(socket_path: PathBuf) -> Self {
        Self { socket_path, timeout: Duration::from_secs(5) }
    }

    /// Construct a client using [`default_socket_path`], returning [`BrokerError::NoSecretStore`]
    /// if no socket path is configured (D-5: no fallback secret store).
    pub fn from_env() -> Result<Self> {
        let path = default_socket_path()
            .ok_or_else(|| BrokerError::NoSecretStore("secret broker socket path unavailable (set CFA4_SECRET_BROKER_SOCKET or XDG_RUNTIME_DIR)".into()))?;
        Ok(Self::new(path))
    }

    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    #[must_use]
    pub fn socket_path(&self) -> &Path {
        &self.socket_path
    }

    fn call(&self, req: &Request, send_fds: &[OwnedFd]) -> Result<(ResponseData, Vec<OwnedFd>)> {
        let stream = UnixStream::connect(&self.socket_path).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound | std::io::ErrorKind::ConnectionRefused => {
                BrokerError::NoSecretStore(format!("secret broker socket unavailable: {e}"))
            }
            _ => BrokerError::Io(e),
        })?;
        stream.set_read_timeout(Some(self.timeout))?;
        stream.set_write_timeout(Some(self.timeout))?;

        let json = serde_json::to_vec(req).map_err(|e| BrokerError::Internal(format!("request serialization failed: {e}")))?;
        let borrowed: Vec<_> = send_fds.iter().map(AsFd::as_fd).collect();
        send_frame(&stream, &json, &borrowed)?;

        let (resp_bytes, recv_fds) = recv_frame(&stream, MAX_RESPONSE_BYTES)?;
        let resp: Response = serde_json::from_slice(&resp_bytes).map_err(|e| BrokerError::Internal(format!("malformed broker response: {e}")))?;
        match resp {
            Response::Ok { data } => Ok((data, recv_fds)),
            Response::Err { code, message } => Err(BrokerError::from_wire(code, message)),
        }
    }

    /// Metadata-only: query broker and vault status.
    pub fn status(&self) -> Result<BrokerStatus> {
        let (data, fds) = self.call(&Request::Status, &[])?;
        if !fds.is_empty() {
            return Err(BrokerError::Internal("unexpected FD on status response".into()));
        }
        match data {
            ResponseData::Status { status } => Ok(status),
            _ => Err(BrokerError::Internal("unexpected response variant for status".into())),
        }
    }

    /// Metadata-only: list non-secret metadata for all keys.
    pub fn list_meta(&self) -> Result<Vec<SecretMeta>> {
        let (data, fds) = self.call(&Request::ListMeta, &[])?;
        if !fds.is_empty() {
            return Err(BrokerError::Internal("unexpected FD on list_meta response".into()));
        }
        match data {
            ResponseData::MetaList { items } => Ok(items),
            _ => Err(BrokerError::Internal("unexpected response variant for list_meta".into())),
        }
    }

    /// Metadata-only: read recent value-less audit log entries.
    pub fn audit_log(&self, limit: Option<usize>) -> Result<Vec<AuditEntry>> {
        let (data, fds) = self.call(&Request::AuditLog { limit }, &[])?;
        if !fds.is_empty() {
            return Err(BrokerError::Internal("unexpected FD on audit_log response".into()));
        }
        match data {
            ResponseData::AuditLog { entries } => Ok(entries),
            _ => Err(BrokerError::Internal("unexpected response variant for audit_log".into())),
        }
    }

    /// Helper-only: unlock the vault via SCM_RIGHTS sealed memfd passphrase.
    pub fn unlock(&self, passphrase: &SecretBytes) -> Result<()> {
        let fd = create_sealed_memfd(passphrase.as_bytes())?;
        let (data, _) = self.call(&Request::Unlock, &[fd])?;
        match data {
            ResponseData::Unlocked => Ok(()),
            _ => Err(BrokerError::Internal("unexpected response variant for unlock".into())),
        }
    }

    /// Metadata or Helper: immediately lock the vault and zeroize decrypted memory.
    pub fn lock(&self) -> Result<()> {
        let (data, _) = self.call(&Request::Lock, &[])?;
        match data {
            ResponseData::Locked => Ok(()),
            _ => Err(BrokerError::Internal("unexpected response variant for lock".into())),
        }
    }

    /// Helper-only: lease one secret via SCM_RIGHTS sealed memfd.
    pub fn lease(&self, key: SecretKey) -> Result<(SecretMeta, SecretBytes)> {
        let (data, mut fds) = self.call(&Request::Lease { key }, &[])?;
        let meta = match data {
            ResponseData::Leased { meta } => meta,
            _ => return Err(BrokerError::Internal("unexpected response variant for lease".into())),
        };
        if fds.len() != 1 {
            return Err(BrokerError::Internal("lease response missing SCM_RIGHTS secret FD".into()));
        }
        let fd = fds.remove(0);
        let secret = read_secret_value_fd(fd)?;
        Ok((meta, secret))
    }

    /// Helper-only + Authorizer: store or update a secret via SCM_RIGHTS sealed memfd.
    pub fn put(
        &self,
        key: SecretKey,
        secret: &SecretBytes,
        provider: Option<String>,
        label: Option<String>,
        confirm_passphrase: Option<&SecretBytes>,
    ) -> Result<SecretMeta> {
        let mut send_fds = vec![create_sealed_memfd(secret.as_bytes())?];
        if let Some(pass) = confirm_passphrase {
            send_fds.push(create_sealed_memfd(pass.as_bytes())?);
        }
        let (data, _) = self.call(&Request::Put { key, provider, label }, &send_fds)?;
        match data {
            ResponseData::Stored { meta } => Ok(meta),
            _ => Err(BrokerError::Internal("unexpected response variant for put".into())),
        }
    }

    /// Helper-only + Authorizer: rotate an existing secret via SCM_RIGHTS sealed memfd.
    pub fn rotate(&self, key: SecretKey, new_secret: &SecretBytes, confirm_passphrase: Option<&SecretBytes>) -> Result<SecretMeta> {
        let mut send_fds = vec![create_sealed_memfd(new_secret.as_bytes())?];
        if let Some(pass) = confirm_passphrase {
            send_fds.push(create_sealed_memfd(pass.as_bytes())?);
        }
        let (data, _) = self.call(&Request::Rotate { key }, &send_fds)?;
        match data {
            ResponseData::Stored { meta } => Ok(meta),
            _ => Err(BrokerError::Internal("unexpected response variant for rotate".into())),
        }
    }

    /// Helper-only + Authorizer: delete an existing secret.
    pub fn delete(&self, key: SecretKey, confirm_passphrase: Option<&SecretBytes>) -> Result<()> {
        let mut send_fds = Vec::new();
        if let Some(pass) = confirm_passphrase {
            send_fds.push(create_sealed_memfd(pass.as_bytes())?);
        }
        let (data, _) = self.call(&Request::Delete { key }, &send_fds)?;
        match data {
            ResponseData::Deleted { .. } => Ok(()),
            _ => Err(BrokerError::Internal("unexpected response variant for delete".into())),
        }
    }
}
