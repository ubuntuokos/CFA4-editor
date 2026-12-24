//! CLI argument parsing and daemon entrypoints for cfa4-secret-broker.
//!
//! Secrets and passphrases are never accepted via command-line arguments or environment
//! variables; init reads the vault passphrase from stdin (or an explicit FD), and serve
//! transfers all secrets exclusively over SCM_RIGHTS sealed memfd descriptors.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::io::Read;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use cfa4_secret_broker::{
    AllowedHelper, Authorizer, BrokerConfig, BrokerError, BrokerServer, DEFAULT_IDLE_TIMEOUT, DEFAULT_IO_TIMEOUT, KdfParams, PassphraseAuthorizer, PeerPolicy,
    PolkitAuthorizer, PolkitOrPassphraseAuthorizer, Result, SecretBytes, Vault, harden_process,
};
use zeroize::Zeroizing;

/// Broker-side write authorization mode (D-SB3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthMode {
    Polkit,
    Passphrase,
    PolkitOrPassphrase,
}

/// Parsed CLI command for cfa4-secret-broker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Version,
    Help,
    Init {
        vault: PathBuf,
    },
    Serve {
        socket: PathBuf,
        vault: PathBuf,
        idle_timeout: Duration,
        audit_log: Option<PathBuf>,
        allow_helpers: Vec<AllowedHelper>,
        auth_mode: AuthMode,
        polkit_action_id: Option<String>,
    },
}

/// Parse CLI arguments (excluding argv[0]).
pub fn parse_args(args: &[String]) -> Result<Command> {
    let Some(first) = args.first().map(String::as_str) else {
        return Ok(Command::Help);
    };
    match first {
        "--version" | "-V" => Ok(Command::Version),
        "--help" | "-h" | "help" => Ok(Command::Help),
        "init" => parse_init(&args[1..]),
        "serve" => parse_serve(&args[1..]),
        other => Err(BrokerError::InvalidRequest(format!("unknown subcommand: {other}"))),
    }
}

fn parse_init(args: &[String]) -> Result<Command> {
    let mut vault: Option<PathBuf> = None;
    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--vault" => {
                i += 1;
                let val = args.get(i).ok_or_else(|| BrokerError::InvalidRequest("--vault requires a path".into()))?;
                vault = Some(PathBuf::from(val));
            }
            other => return Err(BrokerError::InvalidRequest(format!("unknown init flag: {other}"))),
        }
        i += 1;
    }
    let vault = vault.ok_or_else(|| BrokerError::InvalidRequest("init requires --vault <path>".into()))?;
    Ok(Command::Init { vault })
}

fn parse_serve(args: &[String]) -> Result<Command> {
    let mut socket: Option<PathBuf> = None;
    let mut vault: Option<PathBuf> = None;
    let mut idle_timeout = DEFAULT_IDLE_TIMEOUT;
    let mut audit_log: Option<PathBuf> = None;
    let mut allow_helpers = Vec::new();
    let mut auth_mode = AuthMode::PolkitOrPassphrase;
    let mut polkit_action_id: Option<String> = None;

    let mut i = 0usize;
    while i < args.len() {
        match args[i].as_str() {
            "--socket" => {
                i += 1;
                let val = args.get(i).ok_or_else(|| BrokerError::InvalidRequest("--socket requires a path".into()))?;
                socket = Some(PathBuf::from(val));
            }
            "--vault" => {
                i += 1;
                let val = args.get(i).ok_or_else(|| BrokerError::InvalidRequest("--vault requires a path".into()))?;
                vault = Some(PathBuf::from(val));
            }
            "--idle-timeout-secs" => {
                i += 1;
                let val = args.get(i).ok_or_else(|| BrokerError::InvalidRequest("--idle-timeout-secs requires seconds".into()))?;
                let secs: u64 = val.parse().map_err(|_| BrokerError::InvalidRequest("invalid --idle-timeout-secs".into()))?;
                if secs == 0 {
                    return Err(BrokerError::InvalidRequest("--idle-timeout-secs must be >= 1".into()));
                }
                idle_timeout = Duration::from_secs(secs);
            }
            "--audit-log" => {
                i += 1;
                let val = args.get(i).ok_or_else(|| BrokerError::InvalidRequest("--audit-log requires a path".into()))?;
                audit_log = Some(PathBuf::from(val));
            }
            "--allow-exe-sha256" => {
                i += 1;
                let val = args.get(i).ok_or_else(|| BrokerError::InvalidRequest("--allow-exe-sha256 requires name=hex".into()))?;
                let (name, hash) = val.split_once('=').ok_or_else(|| BrokerError::InvalidRequest("--allow-exe-sha256 must be name=<64-hex>".into()))?;
                allow_helpers.push(AllowedHelper::new(name, hash)?);
            }
            "--auth" => {
                i += 1;
                let val = args.get(i).ok_or_else(|| BrokerError::InvalidRequest("--auth requires a mode".into()))?;
                auth_mode = match val.as_str() {
                    "polkit" => AuthMode::Polkit,
                    "passphrase" => AuthMode::Passphrase,
                    "polkit-or-passphrase" => AuthMode::PolkitOrPassphrase,
                    _ => return Err(BrokerError::InvalidRequest("unknown --auth mode".into())),
                };
            }
            "--polkit-action-id" => {
                i += 1;
                let val = args.get(i).ok_or_else(|| BrokerError::InvalidRequest("--polkit-action-id requires a value".into()))?;
                if val.is_empty() {
                    return Err(BrokerError::InvalidRequest("--polkit-action-id must not be empty".into()));
                }
                polkit_action_id = Some(val.clone());
            }
            other => return Err(BrokerError::InvalidRequest(format!("unknown serve flag: {other}"))),
        }
        i += 1;
    }

    let socket = socket.ok_or_else(|| BrokerError::InvalidRequest("serve requires --socket <path>".into()))?;
    let vault = vault.ok_or_else(|| BrokerError::InvalidRequest("serve requires --vault <path>".into()))?;
    Ok(Command::Serve { socket, vault, idle_timeout, audit_log, allow_helpers, auth_mode, polkit_action_id })
}

/// Read a passphrase from any reader (e.g. stdin), stripping a single trailing newline.
pub fn read_passphrase_from_reader<R: Read>(reader: R) -> Result<SecretBytes> {
    let mut buf = Zeroizing::new(Vec::new());
    let limit = (cfa4_secret_broker::types::MAX_PASSPHRASE_BYTES as u64).saturating_add(2);
    reader.take(limit).read_to_end(&mut buf)?;
    if buf.ends_with(b"\n") {
        let _ = buf.pop();
        if buf.ends_with(b"\r") {
            let _ = buf.pop();
        }
    }
    SecretBytes::new_passphrase(std::mem::take(&mut *buf))
}

/// Initialize a new encrypted vault using a passphrase read from reader.
pub fn run_init<R: Read>(vault_path: PathBuf, reader: R, params: KdfParams) -> Result<()> {
    let pass = read_passphrase_from_reader(reader)?;
    let mut vault = Vault::init(vault_path, &pass, params, DEFAULT_IDLE_TIMEOUT)?;
    vault.lock();
    Ok(())
}

/// Run the hardened secret broker server until shutdown is flagged.
pub fn run_serve(
    socket: PathBuf,
    vault: PathBuf,
    idle_timeout: Duration,
    audit_log: Option<PathBuf>,
    allow_helpers: Vec<AllowedHelper>,
    auth_mode: AuthMode,
    polkit_action_id: Option<String>,
    shutdown: &AtomicBool,
) -> Result<()> {
    let _report = harden_process()?;
    let authorizer: Arc<dyn Authorizer> = match auth_mode {
        AuthMode::Polkit => {
            let mut p = PolkitAuthorizer::default();
            if let Some(id) = polkit_action_id {
                p.action_id = id;
            }
            Arc::new(p)
        }
        AuthMode::Passphrase => Arc::new(PassphraseAuthorizer::new(vault.clone())),
        AuthMode::PolkitOrPassphrase => Arc::new(PolkitOrPassphraseAuthorizer::new(vault.clone(), polkit_action_id)),
    };
    let config = BrokerConfig {
        socket_path: socket,
        vault_path: vault,
        idle_timeout,
        audit_log_path: audit_log,
        peer_policy: PeerPolicy::current_user(allow_helpers),
        io_timeout: DEFAULT_IO_TIMEOUT,
    };
    let mut server = BrokerServer::bind(config, authorizer)?;
    server.run_until(shutdown)
}

/// Usage string for --help.
pub const USAGE: &str = "usage: cfa4-secret-broker <init|serve|--version|--help>\n\
  init  --vault <path>  (reads passphrase from stdin; never argv/env)\n\
  serve --socket <path> --vault <path> [--idle-timeout-secs <n>] [--audit-log <path>] \\\n\
        [--allow-exe-sha256 <name=64hex>...] [--auth polkit|passphrase|polkit-or-passphrase] \\\n\
        [--polkit-action-id <id>]";
