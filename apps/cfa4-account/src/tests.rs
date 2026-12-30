//! A2.4c: the store against the real broker (`BrokerServer`, in this process, on a real Unix socket).

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use cfa4_account_client::SecretRef;
use cfa4_account_client::secret::{SecretError, SecretStore, SecretValue};
use cfa4_secret_broker::auth::{AllowedHelper, AuthRequest, Authorizer, PeerPolicy, current_exe_sha256};
use cfa4_secret_broker::server::{BrokerServer, DEFAULT_IO_TIMEOUT};
use cfa4_secret_broker::types::SecretBytes;
use cfa4_secret_broker::vault::{KdfParams, Vault};
use tempfile::TempDir;

use super::BrokerStore;

const PASS: &[u8] = b"vault-pass-for-the-account-test";

struct AllowAll;
impl Authorizer for AllowAll {
    fn authorize(&self, _: &AuthRequest) -> cfa4_secret_broker::Result<()> {
        Ok(())
    }
}

struct Deny;
impl Authorizer for Deny {
    fn authorize(&self, _: &AuthRequest) -> cfa4_secret_broker::Result<()> {
        Err(cfa4_secret_broker::error::BrokerError::AuthorizationDenied("test".into()))
    }
}

struct Broker {
    _dir: TempDir,
    socket: PathBuf,
    shutdown: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl Broker {
    /// `helper`: the test binary is on the allowlist; `unlocked`: the vault is unlocked.
    fn start(helper: bool, unlocked: bool, authorizer: Arc<dyn Authorizer>) -> Self {
        let dir = TempDir::new().expect("tempdir");
        let socket = dir.path().join("run/broker.sock");
        let vault_path = dir.path().join("vault.cfa4vlt");
        let pass = SecretBytes::new_passphrase(PASS.to_vec()).expect("passphrase");
        let mut vault = Vault::init(vault_path, &pass, KdfParams::fast_for_tests(), Duration::from_secs(60)).expect("init vault");
        if !unlocked {
            vault.lock();
        }
        let helpers = if helper { vec![AllowedHelper::new("test", current_exe_sha256().expect("exe hash")).expect("helper")] } else { Vec::new() };
        let mut server =
            BrokerServer::bind_with_vault(socket.clone(), vault, None, PeerPolicy::current_user(helpers), authorizer, DEFAULT_IO_TIMEOUT).expect("bind broker");
        let shutdown = Arc::new(AtomicBool::new(false));
        let flag = Arc::clone(&shutdown);
        let handle = thread::spawn(move || {
            let _ = server.run_until(&flag);
        });
        Self { _dir: dir, socket, shutdown, handle: Some(handle) }
    }

    fn store(&self) -> BrokerStore {
        BrokerStore::new(self.socket.clone())
    }
}

impl Drop for Broker {
    fn drop(&mut self) {
        self.shutdown.store(true, Ordering::Relaxed);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

fn at(s: &str) -> SecretRef {
    SecretRef(s.to_string())
}

fn value(s: &str) -> SecretValue {
    SecretValue::new(s.as_bytes().to_vec()).expect("value")
}

#[test]
fn put_get_replace_and_delete_go_through_the_real_broker() {
    let b = Broker::start(true, true, Arc::new(AllowAll));
    let s = b.store();
    let r = at("accounts/example/refresh_token");
    assert!(s.get(&r).expect("get").is_none(), "nothing stored yet");
    s.put(&r, &value("first-token-AAAA")).expect("put");
    assert_eq!(s.get(&r).expect("get").expect("some").expose(), b"first-token-AAAA");
    // A second put on the same reference replaces the value (a rotation in the broker).
    s.put(&r, &value("second-token-BBBB")).expect("replace");
    assert_eq!(s.get(&r).expect("get").expect("some").expose(), b"second-token-BBBB");
    s.delete(&r).expect("delete");
    assert!(s.get(&r).expect("get").is_none());
    s.delete(&r).expect("deleting what is not there is not an error");
}

#[test]
fn only_references_under_accounts_are_served() {
    let b = Broker::start(true, true, Arc::new(AllowAll));
    let s = b.store();
    for bad in ["oembed:youtube/access_token", "accounts", "accounts/../x", "accounts//x", "Accounts/x", ""] {
        assert_eq!(s.put(&at(bad), &value("v")), Err(SecretError::Invalid), "{bad}");
        assert_eq!(s.get(&at(bad)).err(), Some(SecretError::Invalid), "{bad}");
        assert_eq!(s.delete(&at(bad)), Err(SecretError::Invalid), "{bad}");
    }
}

#[test]
fn a_locked_vault_is_no_secret_store() {
    let b = Broker::start(true, false, Arc::new(AllowAll));
    let s = b.store();
    assert_eq!(s.get(&at("accounts/x/t")).err(), Some(SecretError::NoSecretStore));
    assert_eq!(s.put(&at("accounts/x/t"), &value("v")), Err(SecretError::NoSecretStore));
}

#[test]
fn a_missing_broker_is_no_secret_store() {
    let dir = TempDir::new().expect("tempdir");
    let s = BrokerStore::new(dir.path().join("none.sock"));
    assert_eq!(s.get(&at("accounts/x/t")).err(), Some(SecretError::NoSecretStore));
    assert_eq!(s.put(&at("accounts/x/t"), &value("v")), Err(SecretError::NoSecretStore));
    assert_eq!(s.delete(&at("accounts/x/t")), Err(SecretError::NoSecretStore));
}

#[test]
fn a_program_not_on_the_allowlist_is_refused() {
    let b = Broker::start(false, true, Arc::new(AllowAll));
    let s = b.store();
    assert_eq!(s.get(&at("accounts/x/t")).err(), Some(SecretError::Refused));
    assert_eq!(s.put(&at("accounts/x/t"), &value("v")), Err(SecretError::Refused));
}

#[test]
fn a_denied_write_authorisation_is_refused_and_stores_nothing() {
    let b = Broker::start(true, true, Arc::new(Deny));
    let s = b.store();
    assert_eq!(s.put(&at("accounts/x/t"), &value("v")), Err(SecretError::Refused));
    assert!(s.get(&at("accounts/x/t")).expect("get").is_none());
}

#[test]
fn the_secret_is_not_in_any_error_or_debug_text() {
    let b = Broker::start(true, true, Arc::new(Deny));
    let s = b.store();
    let v = value("TOKEN-THAT-MUST-NOT-LEAK-12345");
    let err = s.put(&at("accounts/x/t"), &v).expect_err("denied");
    for text in [format!("{err:?}"), format!("{v:?}"), format!("{:?}", err.code())] {
        assert!(!text.contains("TOKEN-THAT-MUST-NOT-LEAK"), "{text}");
    }
}

#[test]
fn from_env_is_none_without_the_variable() {
    // Not set in the test environment: no socket means no store.
    if std::env::var_os(super::SOCKET_ENV).is_none() {
        assert!(BrokerStore::from_env().is_none());
    }
}
