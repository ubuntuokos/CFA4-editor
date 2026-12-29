//! Metadata-only `account.*` control-protocol IPC commands (CFA4-ACCOUNT-001 §6, D-SB1, D-SB4, D-5).
//!
//! - `account.status` — Secret Broker & vault availability, lock state, entry count, idle timeout,
//!   caller role, and optional root-hardening detection (0 secret values).
//! - `account.list` — Stored account/secret metadata list (0 secret values).
//! - `account.audit` `{limit?}` — Recent value-less audit log records (0 secret values).
//! - `account.lock` — Immediately lock the Secret Broker vault and zeroize decrypted memory.
//!
//! **Security invariants (D-SB1 / D-SB4 / D-5):**
//! - The engine (`cfa4-cli`) connects strictly as `ClientRole::Metadata` and NEVER receives,
//!   requests, or forwards any raw secret value (token or passphrase).
//! - When the Secret Broker is unavailable, every command returns deterministic `no_secret_store`
//!   metadata with no fallback secret store.

use std::path::Path;

use cfa4_secret_broker::{BrokerClient, BrokerError, ErrorCode, default_socket_path};
use serde_json::{Value, json};

/// Default number of audit log entries returned by `account.audit`.
const DEFAULT_AUDIT_LIMIT: usize = 100;
/// Maximum number of audit log entries returned by `account.audit`.
const MAX_AUDIT_LIMIT: usize = 1024;

/// Systemd unit installed by `cfa4-system-helper secret-vault install` (ADR-0018 §9).
const HARDENING_UNIT_PATH: &str = "/etc/systemd/system/cfa4-secret-vault.service";
/// Hardened vault configuration installed by `cfa4-system-helper secret-vault install`.
const HARDENING_CONF_PATH: &str = "/var/lib/cfa4/vault/vault.conf";

fn error_code_str(code: ErrorCode) -> &'static str {
    match code {
        ErrorCode::NoSecretStore => "no_secret_store",
        ErrorCode::VaultLocked => "vault_locked",
        ErrorCode::WrongPassphrase => "wrong_passphrase",
        ErrorCode::PermissionDenied => "permission_denied",
        ErrorCode::AuthorizationDenied => "authorization_denied",
        ErrorCode::InvalidRequest => "invalid_request",
        ErrorCode::NotFound => "not_found",
        ErrorCode::AlreadyExists => "already_exists",
        ErrorCode::InternalError => "internal_error",
    }
}

/// Read-only check for whether optional `cfa4-system-helper secret-vault` root hardening is present.
fn hardening_available() -> bool {
    Path::new(HARDENING_UNIT_PATH).is_file() || Path::new(HARDENING_CONF_PATH).is_file()
}

fn client_for(socket_override: Option<&Path>) -> Result<BrokerClient, BrokerError> {
    match socket_override {
        Some(p) => Ok(BrokerClient::new(p.to_path_buf())),
        None => default_socket_path()
            .map(BrokerClient::new)
            .ok_or_else(|| BrokerError::NoSecretStore("secret broker socket path unavailable (set CFA4_SECRET_BROKER_SOCKET or XDG_RUNTIME_DIR)".into())),
    }
}

/// `account.status` — query Secret Broker and vault metadata without touching any secret value.
pub fn status(params: &Value) -> Value {
    let _ = params;
    status_with_socket(None)
}

fn status_with_socket(socket_override: Option<&Path>) -> Value {
    let hardening = hardening_available();
    let client = match client_for(socket_override) {
        Ok(c) => c,
        Err(e) => {
            return json!({
                "available": false,
                "code": error_code_str(e.code()),
                "unlocked": false,
                "locked": true,
                "vaultExists": false,
                "entryCount": Value::Null,
                "idleLockSecs": Value::Null,
                "backend": "cfa4-secret-broker",
                "role": Value::Null,
                "hardeningAvailable": hardening,
                "error": e.to_string(),
            });
        }
    };
    match client.status() {
        Ok(st) => json!({
            "available": true,
            "code": "ok",
            "unlocked": !st.locked,
            "locked": st.locked,
            "vaultExists": st.vault_exists,
            "entryCount": st.secret_count,
            "idleLockSecs": st.idle_timeout_secs,
            "backend": "cfa4-secret-broker",
            "role": st.role,
            "hardeningAvailable": hardening,
        }),
        Err(e) => json!({
            "available": false,
            "code": error_code_str(e.code()),
            "unlocked": false,
            "locked": true,
            "vaultExists": false,
            "entryCount": Value::Null,
            "idleLockSecs": Value::Null,
            "backend": "cfa4-secret-broker",
            "role": Value::Null,
            "hardeningAvailable": hardening,
            "error": e.to_string(),
        }),
    }
}

/// `account.list` — list non-secret metadata for all stored accounts/secrets.
pub fn list(params: &Value) -> Value {
    let _ = params;
    list_with_socket(None)
}

fn list_with_socket(socket_override: Option<&Path>) -> Value {
    let client = match client_for(socket_override) {
        Ok(c) => c,
        Err(e) => {
            return json!({
                "available": false,
                "code": error_code_str(e.code()),
                "items": [],
                "error": e.to_string(),
            });
        }
    };
    match client.list_meta() {
        Ok(items) => {
            let mapped: Vec<Value> = items
                .into_iter()
                .map(|m| {
                    json!({
                        "id": m.key.as_str(),
                        "provider": m.provider,
                        "label": m.label,
                        "version": m.version,
                        "scopes": [],
                        "createdAt": m.created_at,
                        "updatedAt": m.updated_at,
                        "expiresAt": Value::Null,
                    })
                })
                .collect();
            json!({
                "available": true,
                "code": "ok",
                "items": mapped,
            })
        }
        Err(e) => {
            let code = e.code();
            json!({
                "available": code == ErrorCode::VaultLocked,
                "code": error_code_str(code),
                "items": [],
                "error": e.to_string(),
            })
        }
    }
}

/// `account.audit` `{limit?}` — read recent value-less audit log records.
pub fn audit(params: &Value) -> Value {
    audit_with_socket(params, None)
}

fn audit_with_socket(params: &Value, socket_override: Option<&Path>) -> Value {
    let limit = params.get("limit").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).map_or(DEFAULT_AUDIT_LIMIT, |n| n.clamp(1, MAX_AUDIT_LIMIT));
    let client = match client_for(socket_override) {
        Ok(c) => c,
        Err(e) => {
            return json!({
                "available": false,
                "code": error_code_str(e.code()),
                "entries": [],
                "error": e.to_string(),
            });
        }
    };
    match client.audit_log(Some(limit)) {
        Ok(entries) => {
            let mapped: Vec<Value> = entries
                .into_iter()
                .map(|e| {
                    json!({
                        "timestamp": e.timestamp,
                        "op": e.op,
                        "key": e.key,
                        "callerPid": e.caller_pid,
                        "callerUid": e.caller_uid,
                        "callerExeSha256": e.caller_exe_sha256,
                        "outcome": e.outcome,
                        "detail": e.detail,
                    })
                })
                .collect();
            json!({
                "available": true,
                "code": "ok",
                "entries": mapped,
            })
        }
        Err(e) => json!({
            "available": false,
            "code": error_code_str(e.code()),
            "entries": [],
            "error": e.to_string(),
        }),
    }
}

/// `account.lock` — immediately lock the Secret Broker vault and zeroize decrypted memory.
pub fn lock(params: &Value) -> Value {
    let _ = params;
    lock_with_socket(None)
}

fn lock_with_socket(socket_override: Option<&Path>) -> Value {
    let client = match client_for(socket_override) {
        Ok(c) => c,
        Err(e) => {
            return json!({
                "available": false,
                "code": error_code_str(e.code()),
                "locked": true,
                "error": e.to_string(),
            });
        }
    };
    match client.lock() {
        Ok(()) => json!({
            "available": true,
            "code": "ok",
            "locked": true,
        }),
        Err(e) => json!({
            "available": false,
            "code": error_code_str(e.code()),
            "locked": true,
            "error": e.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::thread;
    use std::time::{Duration, Instant};

    use cfa4_secret_broker::auth::{AlwaysDenyAuthorizer, PeerPolicy};
    use cfa4_secret_broker::{BrokerServer, DEFAULT_IO_TIMEOUT, KdfParams, SecretBytes, SecretKey, Vault};

    use super::*;

    struct TestBroker {
        socket_path: PathBuf,
        shutdown: Arc<AtomicBool>,
        handle: Option<thread::JoinHandle<()>>,
    }

    impl TestBroker {
        fn start_unlocked(dir: &Path, canary_secret: &[u8]) -> Self {
            let vault_path = dir.join("vault.cfa4vlt");
            let socket_path = dir.join("broker.sock");
            let pass = SecretBytes::new_passphrase(b"ipc-test-pass".to_vec()).expect("pass");
            let mut vault = Vault::init(vault_path.clone(), &pass, KdfParams::fast_for_tests(), Duration::from_secs(60)).expect("init");
            let key = SecretKey::new("provider/hf/token").expect("key");
            let val = SecretBytes::new(canary_secret.to_vec()).expect("val");
            vault.put_secret(key, val, Some("huggingface".into()), Some("HF Token".into()), Instant::now()).expect("put");
            // Pass the unlocked vault directly with an empty helper list (Metadata role only!).
            let mut server = BrokerServer::bind_with_vault(
                socket_path.clone(),
                vault,
                None,
                PeerPolicy::current_user(Vec::new()),
                Arc::new(AlwaysDenyAuthorizer),
                DEFAULT_IO_TIMEOUT,
            )
            .expect("bind_with_vault");
            let shutdown = Arc::new(AtomicBool::new(false));
            let flag = Arc::clone(&shutdown);
            let handle = thread::spawn(move || {
                server.run_until(&flag).expect("run_until");
            });
            Self { socket_path, shutdown, handle: Some(handle) }
        }
    }

    impl Drop for TestBroker {
        fn drop(&mut self) {
            self.shutdown.store(true, Ordering::Relaxed);
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
        }
    }

    #[test]
    fn missing_broker_returns_d5_no_secret_store_for_all_account_ipcs() {
        let missing = PathBuf::from("/tmp/cfa4-nonexistent-secret-broker-test.sock");
        let st = status_with_socket(Some(&missing));
        assert_eq!(st["available"], false);
        assert_eq!(st["code"], "no_secret_store");
        assert_eq!(st["unlocked"], false);
        assert_eq!(st["locked"], true);

        let ls = list_with_socket(Some(&missing));
        assert_eq!(ls["available"], false);
        assert_eq!(ls["code"], "no_secret_store");
        assert_eq!(ls["items"].as_array().map(Vec::len), Some(0));

        let au = audit_with_socket(&json!({"limit": 10}), Some(&missing));
        assert_eq!(au["available"], false);
        assert_eq!(au["code"], "no_secret_store");
        assert_eq!(au["entries"].as_array().map(Vec::len), Some(0));

        let lk = lock_with_socket(Some(&missing));
        assert_eq!(lk["available"], false);
        assert_eq!(lk["code"], "no_secret_store");
    }

    #[test]
    fn live_broker_metadata_ipcs_work_and_never_leak_secret_values() {
        let dir = std::env::temp_dir().join(format!("cfa4-serve-account-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("mkdir");
        let canary = "cfa4-ipc-canary-never-leak-778899";
        let broker = TestBroker::start_unlocked(&dir, canary.as_bytes());

        // 1. account.status (unlocked, metadata role)
        let st = status_with_socket(Some(&broker.socket_path));
        assert_eq!(st["available"], true, "{st}");
        assert_eq!(st["code"], "ok");
        assert_eq!(st["unlocked"], true);
        assert_eq!(st["locked"], false);
        assert_eq!(st["vaultExists"], true);
        assert_eq!(st["entryCount"], 1);
        assert_eq!(st["idleLockSecs"], 60);
        assert_eq!(st["backend"], "cfa4-secret-broker");
        assert_eq!(st["role"], "metadata");
        assert!(!st.to_string().contains(canary), "status leaked secret: {st}");

        // 2. account.list (metadata only, 0 secret values)
        let ls = list_with_socket(Some(&broker.socket_path));
        assert_eq!(ls["available"], true, "{ls}");
        assert_eq!(ls["code"], "ok");
        let items = ls["items"].as_array().expect("items array");
        assert_eq!(items.len(), 1);
        assert_eq!(items[0]["id"], "provider/hf/token");
        assert_eq!(items[0]["provider"], "huggingface");
        assert_eq!(items[0]["label"], "HF Token");
        assert_eq!(items[0]["version"], 1);
        assert!(!ls.to_string().contains(canary), "list leaked secret: {ls}");

        // 3. account.audit (value-less records, respects limit)
        let au = audit_with_socket(&json!({"limit": 5}), Some(&broker.socket_path));
        assert_eq!(au["available"], true, "{au}");
        assert_eq!(au["code"], "ok");
        let entries = au["entries"].as_array().expect("entries array");
        assert!(!entries.is_empty());
        assert!(entries.len() <= 5);
        assert!(!au.to_string().contains(canary), "audit leaked secret: {au}");

        // 4. account.lock (Metadata role can lock vault; subsequent list returns vault_locked)
        let lk = lock_with_socket(Some(&broker.socket_path));
        assert_eq!(lk["available"], true, "{lk}");
        assert_eq!(lk["code"], "ok");
        assert_eq!(lk["locked"], true);
        assert!(!lk.to_string().contains(canary), "lock leaked secret: {lk}");

        let st_after = status_with_socket(Some(&broker.socket_path));
        assert_eq!(st_after["available"], true);
        assert_eq!(st_after["locked"], true);
        assert_eq!(st_after["unlocked"], false);

        let ls_locked = list_with_socket(Some(&broker.socket_path));
        assert_eq!(ls_locked["available"], true);
        assert_eq!(ls_locked["code"], "vault_locked");
        assert_eq!(ls_locked["items"].as_array().map(Vec::len), Some(0));

        drop(broker);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
