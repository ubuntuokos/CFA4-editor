//! Pure-Rust encrypted secret vault (Argon2id + AES-256-GCM, D-SB2).
//!
//! File format CFA4VLT1:
//! - [0..8]   magic b"CFA4VLT1"
//! - [8]      format version (1)
//! - [9]      KDF identifier (1 = Argon2id)
//! - [10..12] reserved ([0, 0])
//! - [12..16] m_cost_kib (u32 LE)
//! - [16..20] t_cost (u32 LE)
//! - [20..24] p_cost (u32 LE)
//! - [24..40] random 16-byte salt
//! - [40..52] random 12-byte AES-256-GCM nonce
//! - [52..]   AES-256-GCM ciphertext + 16-byte authentication tag (header is AAD)
//!
//! All decrypted secret values and the derived 32-byte key live in Zeroizing buffers and are
//! erased when the vault locks or is dropped (including idle auto-lock).
//! D-5 invariant: there is no plain-text or environment-variable fallback.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use aes_gcm::Aes256Gcm;
use aes_gcm::aead::{Aead, KeyInit, Nonce, Payload};
use argon2::{Algorithm, Argon2, Params as ArgonParams, Version};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::error::{BrokerError, Result};
use crate::types::{SecretBytes, SecretKey, SecretMeta, now_rfc3339, validate_meta_fields};

/// Vault file magic bytes.
pub const VAULT_MAGIC: [u8; 8] = *b"CFA4VLT1";
const VAULT_VERSION: u8 = 1;
const KDF_ARGON2ID: u8 = 1;
const HEADER_LEN: usize = 52;
const TAG_LEN: usize = 16;

/// Upper bounds on KDF parameters accepted from a vault header (prevents DoS on untrusted files).
const MAX_M_KIB: u32 = 1 << 20;
const MAX_T: u32 = 16;
const MAX_P: u32 = 16;

/// Default idle auto-lock timeout (15 minutes).
pub const DEFAULT_IDLE_TIMEOUT: Duration = Duration::from_secs(15 * 60);

/// Argon2id key derivation parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KdfParams {
    pub m_cost_kib: u32,
    pub t_cost: u32,
    pub p_cost: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self { m_cost_kib: 64 * 1024, t_cost: 3, p_cost: 1 }
    }
}

impl KdfParams {
    /// Lightweight parameters for fast deterministic unit and integration tests.
    /// Still runs real Argon2id + AES-256-GCM.
    #[must_use]
    pub const fn fast_for_tests() -> Self {
        Self { m_cost_kib: 64, t_cost: 1, p_cost: 1 }
    }

    pub fn validate(self) -> Result<Self> {
        if !(8..=MAX_M_KIB).contains(&self.m_cost_kib)
            || !(1..=MAX_T).contains(&self.t_cost)
            || !(1..=MAX_P).contains(&self.p_cost)
            || self.m_cost_kib < 8 * self.p_cost
        {
            return Err(BrokerError::InvalidRequest("unsupported Argon2id parameters in vault header".into()));
        }
        Ok(self)
    }
}

#[derive(Clone, Debug)]
struct VaultHeader {
    params: KdfParams,
    salt: [u8; 16],
    nonce: [u8; 12],
}

impl VaultHeader {
    fn to_bytes(&self) -> [u8; HEADER_LEN] {
        let mut b = [0u8; HEADER_LEN];
        b[..8].copy_from_slice(&VAULT_MAGIC);
        b[8] = VAULT_VERSION;
        b[9] = KDF_ARGON2ID;
        b[12..16].copy_from_slice(&self.params.m_cost_kib.to_le_bytes());
        b[16..20].copy_from_slice(&self.params.t_cost.to_le_bytes());
        b[20..24].copy_from_slice(&self.params.p_cost.to_le_bytes());
        b[24..40].copy_from_slice(&self.salt);
        b[40..52].copy_from_slice(&self.nonce);
        b
    }

    fn parse(b: &[u8]) -> Result<Self> {
        if b.len() < HEADER_LEN + TAG_LEN || b[..8] != VAULT_MAGIC {
            return Err(BrokerError::WrongPassphrase);
        }
        if b[8] != VAULT_VERSION || b[9] != KDF_ARGON2ID || b[10] != 0 || b[11] != 0 {
            return Err(BrokerError::WrongPassphrase);
        }
        let m_cost_kib = u32::from_le_bytes([b[12], b[13], b[14], b[15]]);
        let t_cost = u32::from_le_bytes([b[16], b[17], b[18], b[19]]);
        let p_cost = u32::from_le_bytes([b[20], b[21], b[22], b[23]]);
        let params = KdfParams { m_cost_kib, t_cost, p_cost }.validate()?;
        let salt: [u8; 16] = b[24..40].try_into().map_err(|_| BrokerError::WrongPassphrase)?;
        let nonce: [u8; 12] = b[40..52].try_into().map_err(|_| BrokerError::WrongPassphrase)?;
        Ok(Self { params, salt, nonce })
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaintextPayload {
    version: u8,
    entries: BTreeMap<String, PlaintextEntry>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlaintextEntry {
    meta: SecretMeta,
    value: Vec<u8>,
}

struct UnlockedEntry {
    meta: SecretMeta,
    value: SecretBytes,
}

struct UnlockedState {
    derived_key: Zeroizing<[u8; 32]>,
    salt: [u8; 16],
    params: KdfParams,
    entries: BTreeMap<String, UnlockedEntry>,
    last_activity: Instant,
}

/// Pure-Rust encrypted vault with idle auto-lock and atomic 0600 persistence.
pub struct Vault {
    path: PathBuf,
    idle_timeout: Duration,
    state: Option<UnlockedState>,
}

impl Vault {
    /// Open a handle to a vault file (starts locked; does not require the file to exist yet).
    #[must_use]
    pub fn new(path: PathBuf, idle_timeout: Duration) -> Self {
        Self { path, idle_timeout, state: None }
    }

    /// Initialize a brand-new empty vault on disk with 0600 permissions.
    ///
    /// Fails if the vault file already exists or the passphrase is empty.
    pub fn init(path: PathBuf, passphrase: &SecretBytes, params: KdfParams, idle_timeout: Duration) -> Result<Self> {
        let params = params.validate()?;
        if path.exists() {
            return Err(BrokerError::AlreadyExists("vault file already exists".into()));
        }
        let salt: [u8; 16] = random_bytes()?;
        let derived_key = derive_key(passphrase.as_bytes(), &salt, params)?;
        let unlocked = UnlockedState { derived_key, salt, params, entries: BTreeMap::new(), last_activity: Instant::now() };
        write_vault_atomic(&path, &unlocked)?;
        Ok(Self { path, idle_timeout, state: Some(unlocked) })
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    #[must_use]
    pub fn vault_exists(&self) -> bool {
        self.path.is_file()
    }

    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.state.is_none()
    }

    #[must_use]
    pub fn idle_timeout(&self) -> Duration {
        self.idle_timeout
    }

    /// Number of stored secrets when unlocked, or None when locked.
    #[must_use]
    pub fn secret_count(&self) -> Option<usize> {
        self.state.as_ref().map(|s| s.entries.len())
    }

    /// Lock the vault if it has been idle for at least idle_timeout.
    /// Returns true if the vault was unlocked and has now been auto-locked.
    pub fn check_idle_lock(&mut self, now: Instant) -> bool {
        let expired = self.state.as_ref().is_some_and(|s| now.saturating_duration_since(s.last_activity) >= self.idle_timeout);
        if expired {
            self.lock();
            return true;
        }
        false
    }

    /// Explicitly lock the vault, zeroizing the derived key and all decrypted secrets in memory.
    pub fn lock(&mut self) {
        self.state = None;
    }

    /// Unlock the vault using passphrase.
    ///
    /// Returns NoSecretStore if the vault file does not exist (D-5: no fallback).
    pub fn unlock(&mut self, passphrase: &SecretBytes, now: Instant) -> Result<()> {
        let raw = match fs::read(&self.path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(BrokerError::NoSecretStore("vault file does not exist".into()));
            }
            Err(e) => return Err(BrokerError::Io(e)),
        };
        let header = VaultHeader::parse(&raw)?;
        let derived_key = derive_key(passphrase.as_bytes(), &header.salt, header.params)?;
        let entries = decrypt_entries(&derived_key, &header, &raw[HEADER_LEN..])?;
        self.state = Some(UnlockedState { derived_key, salt: header.salt, params: header.params, entries, last_activity: now });
        Ok(())
    }

    /// Verify a confirmation passphrase against the vault on disk without altering lock state.
    pub fn verify_passphrase(&self, passphrase: &SecretBytes) -> Result<()> {
        let raw = match fs::read(&self.path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(BrokerError::NoSecretStore("vault file does not exist".into()));
            }
            Err(e) => return Err(BrokerError::Io(e)),
        };
        let header = VaultHeader::parse(&raw)?;
        let derived_key = derive_key(passphrase.as_bytes(), &header.salt, header.params)?;
        let _entries = decrypt_entries(&derived_key, &header, &raw[HEADER_LEN..])?;
        Ok(())
    }

    fn require_unlocked_mut(&mut self, now: Instant) -> Result<&mut UnlockedState> {
        let _ = self.check_idle_lock(now);
        if !self.vault_exists() && self.state.is_none() {
            return Err(BrokerError::NoSecretStore("vault file does not exist".into()));
        }
        let st = self.state.as_mut().ok_or(BrokerError::VaultLocked)?;
        st.last_activity = now;
        Ok(st)
    }

    /// List metadata for all secrets (never returns secret values).
    pub fn list_meta(&mut self, now: Instant) -> Result<Vec<SecretMeta>> {
        let st = self.require_unlocked_mut(now)?;
        Ok(st.entries.values().map(|e| e.meta.clone()).collect())
    }

    /// Retrieve one secret and its metadata for an FD lease.
    pub fn get_secret(&mut self, key: &SecretKey, now: Instant) -> Result<(SecretMeta, SecretBytes)> {
        key.validate()?;
        let st = self.require_unlocked_mut(now)?;
        let entry = st.entries.get(key.as_str()).ok_or_else(|| BrokerError::NotFound(key.to_string()))?;
        Ok((entry.meta.clone(), entry.value.clone()))
    }

    /// Insert or replace a secret, incrementing its version if it already exists, and persist atomically.
    pub fn put_secret(&mut self, key: SecretKey, value: SecretBytes, provider: Option<String>, label: Option<String>, now: Instant) -> Result<SecretMeta> {
        key.validate()?;
        validate_meta_fields(provider.as_deref(), label.as_deref())?;
        let path = self.path.clone();
        let st = self.require_unlocked_mut(now)?;
        let ts = now_rfc3339();
        let (version, created_at) = match st.entries.get(key.as_str()) {
            Some(existing) => (existing.meta.version.saturating_add(1), existing.meta.created_at.clone()),
            None => (1, ts.clone()),
        };
        let meta = SecretMeta { key: key.clone(), provider, label, version, created_at, updated_at: ts.clone() };
        st.entries.insert(key.as_str().to_string(), UnlockedEntry { meta: meta.clone(), value });
        write_vault_atomic(&path, st)?;
        Ok(meta)
    }

    /// Rotate an existing secret value (preserving provider/label, incrementing version).
    pub fn rotate_secret(&mut self, key: &SecretKey, new_value: SecretBytes, now: Instant) -> Result<SecretMeta> {
        key.validate()?;
        let path = self.path.clone();
        let st = self.require_unlocked_mut(now)?;
        let entry = st.entries.get_mut(key.as_str()).ok_or_else(|| BrokerError::NotFound(key.to_string()))?;
        entry.meta.version = entry.meta.version.saturating_add(1);
        entry.meta.updated_at = now_rfc3339();
        entry.value = new_value;
        let meta = entry.meta.clone();
        write_vault_atomic(&path, st)?;
        Ok(meta)
    }

    /// Delete an existing secret (zeroizing its memory on removal) and persist atomically.
    pub fn delete_secret(&mut self, key: &SecretKey, now: Instant) -> Result<()> {
        key.validate()?;
        let path = self.path.clone();
        let st = self.require_unlocked_mut(now)?;
        if st.entries.remove(key.as_str()).is_none() {
            return Err(BrokerError::NotFound(key.to_string()));
        }
        write_vault_atomic(&path, st)?;
        Ok(())
    }
}

fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).map_err(|e| BrokerError::Internal(format!("OS randomness failed: {e}")))?;
    Ok(b)
}

fn derive_key(passphrase: &[u8], salt: &[u8; 16], params: KdfParams) -> Result<Zeroizing<[u8; 32]>> {
    let argon_params = ArgonParams::new(params.m_cost_kib, params.t_cost, params.p_cost, Some(32))
        .map_err(|e| BrokerError::Internal(format!("invalid Argon2id params: {e}")))?;
    let argon = Argon2::new(Algorithm::Argon2id, Version::V0x13, argon_params);
    let mut key = Zeroizing::new([0u8; 32]);
    argon.hash_password_into(passphrase, salt, key.as_mut()).map_err(|e| BrokerError::Internal(format!("Argon2id derivation failed: {e}")))?;
    Ok(key)
}

fn decrypt_entries(key: &[u8; 32], header: &VaultHeader, ciphertext: &[u8]) -> Result<BTreeMap<String, UnlockedEntry>> {
    let cipher = Aes256Gcm::new_from_slice(key).map_err(|_| BrokerError::Internal("AES-256-GCM init failed".into()))?;
    let aad = header.to_bytes();
    let nonce = Nonce::<Aes256Gcm>::from(header.nonce);
    let plaintext = Zeroizing::new(cipher.decrypt(&nonce, Payload { msg: ciphertext, aad: &aad }).map_err(|_| BrokerError::WrongPassphrase)?);
    let payload: PlaintextPayload = serde_json::from_slice(&plaintext).map_err(|_| BrokerError::WrongPassphrase)?;
    if payload.version != VAULT_VERSION {
        return Err(BrokerError::WrongPassphrase);
    }
    let mut out = BTreeMap::new();
    for (k, entry) in payload.entries {
        if entry.meta.key.as_str() != k || entry.meta.key.validate().is_err() {
            return Err(BrokerError::WrongPassphrase);
        }
        let value = SecretBytes::new(entry.value).map_err(|_| BrokerError::WrongPassphrase)?;
        out.insert(k, UnlockedEntry { meta: entry.meta, value });
    }
    Ok(out)
}

fn write_vault_atomic(path: &Path, st: &UnlockedState) -> Result<()> {
    let parent = path.parent().unwrap_or_else(|| Path::new("."));
    if !parent.exists() {
        fs::create_dir_all(parent)?;
        fs::set_permissions(parent, fs::Permissions::from_mode(0o700))?;
    }

    let mut plain_entries = BTreeMap::new();
    for (k, v) in &st.entries {
        plain_entries.insert(k.clone(), PlaintextEntry { meta: v.meta.clone(), value: v.value.as_bytes().to_vec() });
    }
    let payload = PlaintextPayload { version: VAULT_VERSION, entries: plain_entries };
    let serialized = Zeroizing::new(serde_json::to_vec(&payload).map_err(|e| BrokerError::Internal(format!("vault serialization failed: {e}")))?);

    let nonce_bytes: [u8; 12] = random_bytes()?;
    let header = VaultHeader { params: st.params, salt: st.salt, nonce: nonce_bytes };
    let aad = header.to_bytes();
    let cipher = Aes256Gcm::new_from_slice(st.derived_key.as_ref()).map_err(|_| BrokerError::Internal("AES-256-GCM init failed".into()))?;
    let nonce = Nonce::<Aes256Gcm>::from(nonce_bytes);
    let ciphertext =
        cipher.encrypt(&nonce, Payload { msg: serialized.as_slice(), aad: &aad }).map_err(|_| BrokerError::Internal("vault encryption failed".into()))?;

    let suffix: [u8; 8] = random_bytes()?;
    let mut hex_suffix = String::with_capacity(16);
    for b in suffix {
        use std::fmt::Write as _;
        let _ = write!(&mut hex_suffix, "{b:02x}");
    }
    let tmp_name = format!(".{}.tmp.{hex_suffix}", path.file_name().and_then(|n| n.to_str()).unwrap_or("vault"));
    let tmp_path = parent.join(tmp_name);

    let write_res = (|| -> Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp_path)?;
        file.write_all(&aad)?;
        file.write_all(&ciphertext)?;
        file.sync_all()?;
        fs::set_permissions(&tmp_path, fs::Permissions::from_mode(0o600))?;
        fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if write_res.is_err() {
        let _ = fs::remove_file(&tmp_path);
    }
    write_res
}
