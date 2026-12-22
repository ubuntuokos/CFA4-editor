//! Integration and security tests for cfa4-secret-broker (D-SB1, D-SB2, D-SB3, D-5).
//!
//! Runs completely without root, network, or GUI on real Linux Unix domain sockets.

use std::fs;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use cfa4_secret_broker::auth::{
    AllowedHelper, AlwaysDenyAuthorizer, AuthRequest, Authorizer, PassphraseAuthorizer, PeerPolicy, PolkitAuthorizer, WriteOp, current_exe_sha256,
    read_proc_start_time,
};
use cfa4_secret_broker::client::BrokerClient;
use cfa4_secret_broker::error::{BrokerError, ErrorCode};
use cfa4_secret_broker::fd_lease::{create_sealed_memfd, recv_frame, send_frame};
use cfa4_secret_broker::protocol::Request;
use cfa4_secret_broker::server::{BrokerConfig, BrokerServer, DEFAULT_IO_TIMEOUT};
use cfa4_secret_broker::types::{AuditOp, AuditOutcome, ClientRole, MAX_RESPONSE_BYTES, PeerIdentity, SecretBytes, SecretKey};
use cfa4_secret_broker::vault::{KdfParams, Vault};
use tempfile::TempDir;

struct AllowAllAuthorizer;
impl Authorizer for AllowAllAuthorizer {
    fn authorize(&self, _req: &AuthRequest) -> cfa4_secret_broker::Result<()> {
        Ok(())
    }
}

struct TestServer {
    shutdown: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl TestServer {
    fn start(
        socket_path: PathBuf,
        vault_path: PathBuf,
        idle_timeout: Duration,
        audit_log_path: Option<PathBuf>,
        helpers: Vec<AllowedHelper>,
        authorizer: Arc<dyn Authorizer>,
    ) -> Self {
        let config = BrokerConfig {
            socket_path,
            vault_path,
            idle_timeout,
            audit_log_path,
            peer_policy: PeerPolicy::current_user(helpers),
            io_timeout: DEFAULT_IO_TIMEOUT,
        };
        let mut server = BrokerServer::bind(config, authorizer).expect("bind test broker");
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let handle = thread::spawn(move || {
            server.run_until(&flag).expect("broker run_until");
        });
        Self { shutdown, handle: Some(handle) }
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn make_vault(dir: &TempDir, passphrase: &[u8]) -> PathBuf {
    let path = dir.path().join("vault.cfa4vlt");
    let pass = SecretBytes::new_passphrase(passphrase.to_vec()).expect("passphrase");
    let mut v = Vault::init(path.clone(), &pass, KdfParams::fast_for_tests(), Duration::from_secs(60)).expect("init vault");
    v.lock();
    path
}

#[test]
fn vault_init_encrypt_tamper_wrong_passphrase_and_reload() {
    let dir = TempDir::new().expect("tempdir");
    let vault_path = dir.path().join("vault.cfa4vlt");
    let pass = SecretBytes::new_passphrase(b"correct-horse-battery-staple".to_vec()).expect("pass");
    let wrong = SecretBytes::new_passphrase(b"wrong-passphrase".to_vec()).expect("wrong");
    let key = SecretKey::new("oembed:youtube/access_token").expect("key");
    let secret_str = "super-secret-oauth-token-987654321";
    let secret = SecretBytes::new(secret_str.as_bytes().to_vec()).expect("secret");

    let mut vault = Vault::init(vault_path.clone(), &pass, KdfParams::fast_for_tests(), Duration::from_secs(60)).expect("init");
    let meta = vault.put_secret(key.clone(), secret.clone(), Some("youtube".into()), Some("Main".into()), Instant::now()).expect("put");
    assert_eq!(meta.version, 1);

    // File permissions must be 0600 and plaintext must never appear on disk.
    let mode = fs::metadata(&vault_path).expect("meta").permissions().mode() & 0o777;
    assert_eq!(mode, 0o600);
    let raw = fs::read(&vault_path).expect("read vault");
    assert!(!raw.windows(secret_str.len()).any(|w| w == secret_str.as_bytes()));

    // Rotate and reload from disk.
    let rotated = SecretBytes::new(b"rotated-token-value".to_vec()).expect("rotated");
    let meta2 = vault.rotate_secret(&key, rotated.clone(), Instant::now()).expect("rotate");
    assert_eq!(meta2.version, 2);
    vault.lock();
    assert!(vault.is_locked());

    // Wrong passphrase must fail with WrongPassphrase.
    let err = vault.unlock(&wrong, Instant::now()).unwrap_err();
    assert_eq!(err.code(), ErrorCode::WrongPassphrase);

    // Correct passphrase reloads rotated value.
    vault.unlock(&pass, Instant::now()).expect("unlock");
    let (m, val) = vault.get_secret(&key, Instant::now()).expect("get");
    assert_eq!(m.version, 2);
    assert_eq!(val.as_bytes(), b"rotated-token-value");

    // Tampered ciphertext must fail authentication.
    let mut tampered = fs::read(&vault_path).expect("read");
    let last = tampered.len() - 1;
    tampered[last] ^= 0x01;
    fs::write(&vault_path, &tampered).expect("write tampered");
    vault.lock();
    assert_eq!(vault.unlock(&pass, Instant::now()).unwrap_err().code(), ErrorCode::WrongPassphrase);
}

#[test]
fn vault_d5_no_secret_store_when_missing_and_idle_auto_lock() {
    let dir = TempDir::new().expect("tempdir");
    let missing = dir.path().join("does-not-exist.cfa4vlt");
    let mut vault = Vault::new(missing, Duration::from_secs(10));
    let pass = SecretBytes::new_passphrase(b"pass".to_vec()).expect("pass");
    // D-5 invariant: missing vault returns NoSecretStore, never a fallback.
    assert_eq!(vault.unlock(&pass, Instant::now()).unwrap_err().code(), ErrorCode::NoSecretStore);
    assert_eq!(vault.list_meta(Instant::now()).unwrap_err().code(), ErrorCode::NoSecretStore);

    // Idle auto-lock test.
    let path = dir.path().join("idle.cfa4vlt");
    let mut v = Vault::init(path, &pass, KdfParams::fast_for_tests(), Duration::from_millis(50)).expect("init");
    assert!(!v.is_locked());
    let future = Instant::now() + Duration::from_millis(100);
    assert!(v.check_idle_lock(future));
    assert!(v.is_locked());
    assert_eq!(v.secret_count(), None);
    assert_eq!(v.list_meta(future).unwrap_err().code(), ErrorCode::VaultLocked);
}

#[test]
fn secret_bytes_and_auth_request_debug_redact_secrets_and_validate_keys() {
    let secret = SecretBytes::new(b"top-secret-xyz".to_vec()).expect("secret");
    let dbg = format!("{secret:?}");
    assert_eq!(dbg, "<secret>");
    assert!(!dbg.contains("top-secret"));

    let auth_req = AuthRequest {
        op: WriteOp::Put,
        key: SecretKey::new("oembed:vimeo/token").expect("key"),
        peer: PeerIdentity { pid: 1, uid: 1000, gid: 1000, exe_path: None, exe_sha256: None },
        confirmation_passphrase: Some(SecretBytes::new_passphrase(b"my-passphrase-123".to_vec()).expect("pass")),
    };
    let auth_dbg = format!("{auth_req:?}");
    assert!(!auth_dbg.contains("my-passphrase-123"));
    assert!(auth_dbg.contains("<secret>"));

    assert!(SecretKey::new("oembed:youtube/token_1.a-b").is_ok());
    for bad in ["", "/leading", "trailing/", "a//b", "a/../b", "a/./b", "UPPER", "has space"] {
        assert!(SecretKey::new(bad).is_err(), "expected invalid key: {bad}");
    }
}

#[test]
fn sealed_memfd_rejects_writes_and_socket_permissions_are_strict() {
    let fd = create_sealed_memfd(b"immutable-secret").expect("sealed memfd");
    let mut file = fs::File::from(fd);
    // Kernel F_SEAL_WRITE must prevent mutating the leased secret.
    assert!(file.write_all(b"tamper").is_err());

    let dir = TempDir::new().expect("tempdir");
    let runtime_dir = dir.path().join("runtime");
    let sock = runtime_dir.join("broker.sock");
    let vault_path = make_vault(&dir, b"pw");
    let _srv = TestServer::start(sock.clone(), vault_path, Duration::from_secs(60), None, vec![], Arc::new(AllowAllAuthorizer));

    let dir_mode = fs::metadata(&runtime_dir).expect("dir meta").permissions().mode() & 0o777;
    let sock_mode = fs::metadata(&sock).expect("sock meta").permissions().mode() & 0o777;
    assert_eq!(dir_mode, 0o700);
    assert_eq!(sock_mode, 0o600);
}

#[test]
fn unix_socket_scm_rights_lease_and_audit_log_never_leak_secret() {
    let dir = TempDir::new().expect("tempdir");
    let sock = dir.path().join("run/broker.sock");
    let audit_file = dir.path().join("run/audit.jsonl");
    let vault_path = make_vault(&dir, b"vault-pass-1");
    let my_hash = current_exe_sha256().expect("self exe sha256");
    let helper = AllowedHelper::new("test-runner", my_hash).expect("helper");

    let _srv = TestServer::start(sock.clone(), vault_path, Duration::from_secs(60), Some(audit_file.clone()), vec![helper], Arc::new(AllowAllAuthorizer));

    let client = BrokerClient::new(sock.clone());
    let st = client.status().expect("status");
    assert!(st.locked);
    assert!(st.vault_exists);
    assert_eq!(st.role, ClientRole::Helper);

    let pass = SecretBytes::new_passphrase(b"vault-pass-1".to_vec()).expect("pass");
    client.unlock(&pass).expect("unlock");

    let key = SecretKey::new("account:provider/oauth_refresh").expect("key");
    let secret_text = "VERY-SECRET-REFRESH-TOKEN-DO-NOT-LOG-9999";
    let secret = SecretBytes::new(secret_text.as_bytes().to_vec()).expect("secret");
    let stored = client.put(key.clone(), &secret, Some("provider".into()), Some("Work".into()), None).expect("put");
    assert_eq!(stored.version, 1);

    // Lease via BrokerClient and verify exact bytes.
    let (meta, leased) = client.lease(key.clone()).expect("lease");
    assert_eq!(meta.key, key);
    assert_eq!(leased.as_bytes(), secret_text.as_bytes());

    // Also inspect the raw wire JSON of a Lease response to prove secret is ONLY in SCM_RIGHTS FD.
    let stream = UnixStream::connect(&sock).expect("connect raw");
    let req_bytes = serde_json::to_vec(&Request::Lease { key: key.clone() }).expect("ser");
    send_frame(&stream, &req_bytes, &[]).expect("send");
    let (resp_json, recv_fds) = recv_frame(&stream, MAX_RESPONSE_BYTES).expect("recv");
    assert_eq!(recv_fds.len(), 1);
    let resp_str = String::from_utf8_lossy(&resp_json);
    assert!(!resp_str.contains(secret_text), "secret leaked into JSON response!");

    // Rotate and verify.
    let new_secret = SecretBytes::new(b"ROTATED-SECRET-TOKEN-8888".to_vec()).expect("new secret");
    let meta2 = client.rotate(key.clone(), &new_secret, None).expect("rotate");
    assert_eq!(meta2.version, 2);
    let (_, leased2) = client.lease(key.clone()).expect("lease2");
    assert_eq!(leased2.as_bytes(), b"ROTATED-SECRET-TOKEN-8888");

    // Metadata list & audit log (both wire and 0600 file) must never contain any secret value.
    let metas = client.list_meta().expect("list_meta");
    assert_eq!(metas.len(), 1);
    let metas_json = serde_json::to_string(&metas).expect("ser metas");
    assert!(!metas_json.contains(secret_text));
    assert!(!metas_json.contains("ROTATED-SECRET-TOKEN-8888"));

    client.delete(key.clone(), None).expect("delete");
    assert_eq!(client.lease(key).unwrap_err().code(), ErrorCode::NotFound);

    let audit = client.audit_log(None).expect("audit_log");
    assert!(audit.iter().any(|e| e.op == AuditOp::Lease && e.outcome == AuditOutcome::Ok));
    let audit_json = serde_json::to_string(&audit).expect("ser audit");
    assert!(!audit_json.contains(secret_text));
    assert!(!audit_json.contains("ROTATED-SECRET-TOKEN-8888"));

    let audit_disk = fs::read_to_string(&audit_file).expect("read audit file");
    let audit_mode = fs::metadata(&audit_file).expect("audit meta").permissions().mode() & 0o777;
    assert_eq!(audit_mode, 0o600);
    assert!(!audit_disk.contains(secret_text));
    assert!(!audit_disk.contains("ROTATED-SECRET-TOKEN-8888"));
}

#[test]
fn unknown_exe_hash_is_metadata_only_and_denied_secret_ops() {
    let dir = TempDir::new().expect("tempdir");
    let sock = dir.path().join("run/broker.sock");
    let vault_path = make_vault(&dir, b"pw");
    // Pre-populate vault with one secret so list_meta has an item.
    let pass = SecretBytes::new_passphrase(b"pw".to_vec()).expect("pass");
    let mut v = Vault::new(vault_path.clone(), Duration::from_secs(60));
    v.unlock(&pass, Instant::now()).expect("unlock");
    let key = SecretKey::new("oembed:sample/token").expect("key");
    v.put_secret(key.clone(), SecretBytes::new(b"hidden-secret-value".to_vec()).expect("s"), None, None, Instant::now()).expect("put");

    // Bind server with an already-unlocked vault, but allowlist a DIFFERENT exe SHA-256.
    let fake_hash = "0".repeat(64);
    let helper = AllowedHelper::new("other-binary", fake_hash).expect("helper");
    let mut server =
        BrokerServer::bind_with_vault(sock.clone(), v, None, PeerPolicy::current_user(vec![helper]), Arc::new(AllowAllAuthorizer), DEFAULT_IO_TIMEOUT)
            .expect("bind");
    let shutdown = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&shutdown);
    let handle = thread::spawn(move || {
        let _ = server.run_until(&flag);
    });

    let client = BrokerClient::new(sock);
    let st = client.status().expect("status");
    assert_eq!(st.role, ClientRole::Metadata);
    assert!(!st.locked);

    // Metadata operations succeed and never leak secret values.
    let metas = client.list_meta().expect("list_meta");
    assert_eq!(metas.len(), 1);
    assert_eq!(metas[0].key, key);

    // Every secret/write operation MUST fail with PermissionDenied.
    assert_eq!(client.lease(key.clone()).unwrap_err().code(), ErrorCode::PermissionDenied);
    let s = SecretBytes::new(b"x".to_vec()).expect("s");
    assert_eq!(client.put(key.clone(), &s, None, None, None).unwrap_err().code(), ErrorCode::PermissionDenied);
    assert_eq!(client.rotate(key.clone(), &s, None).unwrap_err().code(), ErrorCode::PermissionDenied);
    assert_eq!(client.delete(key, None).unwrap_err().code(), ErrorCode::PermissionDenied);
    let pass = SecretBytes::new_passphrase(b"role-pass".to_vec()).expect("pass");
    assert_eq!(client.unlock(&pass).unwrap_err().code(), ErrorCode::PermissionDenied);
    // Locking reduces privilege (zeroizes memory) and is permitted for Metadata clients (account.lock).
    client.lock().expect("metadata role may lock");
    assert!(client.status().expect("status after lock").locked);

    let audit = client.audit_log(None).expect("audit");
    assert!(audit.iter().any(|e| e.op == AuditOp::Lease && e.outcome == AuditOutcome::Denied));

    shutdown.store(true, Ordering::Relaxed);
    let _ = handle.join();
}

#[test]
fn peer_policy_rejects_mismatched_uid() {
    let policy = PeerPolicy { expected_uid: 1000, helpers: vec![] };
    let other_peer = PeerIdentity { pid: 42, uid: 1001, gid: 1001, exe_path: None, exe_sha256: None };
    let err = policy.classify(&other_peer).unwrap_err();
    assert_eq!(err.code(), ErrorCode::PermissionDenied);
}

#[test]
fn authorizer_denied_and_passphrase_authorizer_enforcement() {
    let dir = TempDir::new().expect("tempdir");
    let sock = dir.path().join("run/broker.sock");
    let vault_path = make_vault(&dir, b"pw-auth");
    let my_hash = current_exe_sha256().expect("self exe sha256");
    let helper = AllowedHelper::new("test-runner", my_hash.clone()).expect("helper");

    // 1. AlwaysDenyAuthorizer blocks put/rotate/delete with AuthorizationDenied.
    {
        let _srv = TestServer::start(sock.clone(), vault_path.clone(), Duration::from_secs(60), None, vec![helper.clone()], Arc::new(AlwaysDenyAuthorizer));
        let client = BrokerClient::new(sock.clone());
        let pass = SecretBytes::new_passphrase(b"pw-auth".to_vec()).expect("pass");
        client.unlock(&pass).expect("unlock");
        let key = SecretKey::new("oembed:deny/key").expect("key");
        let val = SecretBytes::new(b"val".to_vec()).expect("val");
        assert_eq!(client.put(key.clone(), &val, None, None, None).unwrap_err().code(), ErrorCode::AuthorizationDenied);
        assert_eq!(client.rotate(key.clone(), &val, None).unwrap_err().code(), ErrorCode::AuthorizationDenied);
        assert_eq!(client.delete(key, None).unwrap_err().code(), ErrorCode::AuthorizationDenied);
        let audit = client.audit_log(None).expect("audit");
        assert!(audit.iter().any(|e| e.op == AuditOp::Put && e.outcome == AuditOutcome::AuthDenied));
    }

    // 2. PassphraseAuthorizer requires valid vault passphrase FD.
    {
        let _srv =
            TestServer::start(sock.clone(), vault_path.clone(), Duration::from_secs(60), None, vec![helper], Arc::new(PassphraseAuthorizer::new(vault_path)));
        let client = BrokerClient::new(sock);
        let pass = SecretBytes::new_passphrase(b"pw-auth".to_vec()).expect("pass");
        let wrong = SecretBytes::new_passphrase(b"wrong".to_vec()).expect("wrong");
        client.unlock(&pass).expect("unlock");
        let key = SecretKey::new("oembed:passauth/key").expect("key");
        let val = SecretBytes::new(b"secret-1".to_vec()).expect("val");
        let val2 = SecretBytes::new(b"secret-2".to_vec()).expect("val2");

        // Missing or wrong confirmation passphrase fails.
        assert_eq!(client.put(key.clone(), &val, None, None, None).unwrap_err().code(), ErrorCode::AuthorizationDenied);
        assert_eq!(client.put(key.clone(), &val, None, None, Some(&wrong)).unwrap_err().code(), ErrorCode::AuthorizationDenied);

        // Valid confirmation passphrase allows put, rotate, delete.
        client.put(key.clone(), &val, None, None, Some(&pass)).expect("put ok");
        client.rotate(key.clone(), &val2, Some(&pass)).expect("rotate ok");
        client.delete(key, Some(&pass)).expect("delete ok");
    }
}

#[test]
fn polkit_authorizer_invokes_pkcheck_with_process_triple() {
    let dir = TempDir::new().expect("tempdir");
    let allow_script = dir.path().join("mock-pkcheck-allow.sh");
    let deny_script = dir.path().join("mock-pkcheck-deny.sh");
    fs::write(&allow_script, "#!/bin/sh\nexit 0\n").expect("write allow");
    fs::write(&deny_script, "#!/bin/sh\nexit 1\n").expect("write deny");
    fs::set_permissions(&allow_script, fs::Permissions::from_mode(0o700)).expect("chmod");
    fs::set_permissions(&deny_script, fs::Permissions::from_mode(0o700)).expect("chmod");

    let pid = std::process::id();
    assert!(read_proc_start_time(pid).is_some());
    let req = AuthRequest {
        op: WriteOp::Put,
        key: SecretKey::new("oembed:pk/test").expect("key"),
        peer: PeerIdentity { pid, uid: 1000, gid: 1000, exe_path: None, exe_sha256: None },
        confirmation_passphrase: None,
    };

    let ok_auth = PolkitAuthorizer { action_id: "org.cfa4.secret-broker.modify".into(), pkcheck_bin: allow_script.to_string_lossy().into_owned() };
    assert!(ok_auth.authorize(&req).is_ok());

    let deny_auth = PolkitAuthorizer { action_id: "org.cfa4.secret-broker.modify".into(), pkcheck_bin: deny_script.to_string_lossy().into_owned() };
    assert_eq!(deny_auth.authorize(&req).unwrap_err().code(), ErrorCode::AuthorizationDenied);
}

#[test]
fn server_rejects_unknown_json_fields_and_auto_locks_on_idle() {
    let dir = TempDir::new().expect("tempdir");
    let sock = dir.path().join("run/broker.sock");
    let vault_path = make_vault(&dir, b"pw-idle");
    let my_hash = current_exe_sha256().expect("self exe sha256");
    let helper = AllowedHelper::new("test-runner", my_hash).expect("helper");

    let _srv = TestServer::start(sock.clone(), vault_path, Duration::from_millis(80), None, vec![helper], Arc::new(AllowAllAuthorizer));

    // Smuggling a secret in JSON must be rejected by serde(deny_unknown_fields).
    let stream = UnixStream::connect(&sock).expect("connect");
    send_frame(&stream, br#"{"op":"put","key":"a/b","secret":"smuggled"}"#, &[]).expect("send");
    let (resp, _) = recv_frame(&stream, MAX_RESPONSE_BYTES).expect("recv");
    let resp_str = String::from_utf8_lossy(&resp);
    assert!(resp_str.contains("invalid_request"), "expected invalid_request, got: {resp_str}");

    // Unlock and wait for idle auto-lock.
    let client = BrokerClient::new(sock);
    let pass = SecretBytes::new_passphrase(b"pw-idle".to_vec()).expect("pass");
    client.unlock(&pass).expect("unlock");
    assert!(!client.status().expect("status").locked);

    thread::sleep(Duration::from_millis(160));
    let st = client.status().expect("status after idle");
    assert!(st.locked, "vault should have auto-locked after idle timeout");
    let audit = client.audit_log(None).expect("audit");
    assert!(audit.iter().any(|e| e.op == AuditOp::AutoLock && e.outcome == AuditOutcome::Ok));
}

#[test]
fn client_returns_no_secret_store_when_socket_missing() {
    let dir = TempDir::new().expect("tempdir");
    let client = BrokerClient::new(dir.path().join("missing.sock"));
    let err = client.status().unwrap_err();
    assert!(matches!(err, BrokerError::NoSecretStore(_)));
    assert_eq!(err.code(), ErrorCode::NoSecretStore);
}

#[test]
fn metadata_role_can_lock_but_cannot_unlock_lease_or_write() {
    let dir = TempDir::new().expect("tempdir");
    let vault_path = make_vault(&dir, b"meta-lock-pass");
    let sock_path = dir.path().join("broker.sock");

    // Empty helper allowlist => current process connects as ClientRole::Metadata.
    let _srv = TestServer::start(sock_path.clone(), vault_path, Duration::from_secs(60), None, Vec::new(), Arc::new(AlwaysDenyAuthorizer));

    let client = BrokerClient::new(sock_path);
    let st = client.status().expect("status");
    assert_eq!(st.role, ClientRole::Metadata);
    assert!(st.locked);

    // Metadata client MAY lock (privilege-reducing operation).
    client.lock().expect("metadata role can lock");

    // Metadata client MUST still be denied unlock, lease, put, rotate, delete.
    let pass = SecretBytes::new_passphrase(b"meta-lock-pass".to_vec()).expect("pass");
    assert_eq!(client.unlock(&pass).unwrap_err().code(), ErrorCode::PermissionDenied);
    let key = SecretKey::new("provider/test/key").expect("key");
    assert_eq!(client.lease(key.clone()).unwrap_err().code(), ErrorCode::PermissionDenied);
    let val = SecretBytes::new(b"secret".to_vec()).expect("val");
    assert_eq!(client.put(key.clone(), &val, None, None, None).unwrap_err().code(), ErrorCode::PermissionDenied);
    assert_eq!(client.rotate(key.clone(), &val, None).unwrap_err().code(), ErrorCode::PermissionDenied);
    assert_eq!(client.delete(key, None).unwrap_err().code(), ErrorCode::PermissionDenied);
}
