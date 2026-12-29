//! CFA4 Secret Broker library (L3, CFA4-ACCOUNT-001 §6, D-SB1..D-SB3).
//!
//! Provides:
//! - Pure-Rust Argon2id + AES-256-GCM encrypted vault with atomic 0600 persistence, zeroize,
//!   idle auto-lock, and value-less structured audit logging (D-SB2).
//! - Linux SO_PEERCRED + /proc/<pid>/exe SHA-256 allowlist and Metadata vs. Helper role
//!   separation (D-SB1).
//! - SCM_RIGHTS sealed memfd single-secret leases so secret values never appear in JSON
//!   payloads, argv, environment variables, stdout/stderr, or logs (D-SB1).
//! - Broker-side write authorization (polkit / passphrase confirmation) via the Authorizer
//!   trait (D-SB3).
//! - Linux process hardening (RLIMIT_CORE = 0, PR_SET_DUMPABLE = 0, umask 0077) with zero
//!   unsafe code.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod auth;
pub mod client;
pub mod error;
pub mod fd_lease;
pub mod hardening;
pub mod protocol;
pub mod server;
pub mod types;
pub mod vault;

pub use auth::{
    AllowedHelper, AlwaysDenyAuthorizer, AuthRequest, Authorizer, DEFAULT_POLKIT_ACTION_ID, PassphraseAuthorizer, PeerPolicy, PolkitAuthorizer,
    PolkitOrPassphraseAuthorizer, WriteOp, current_exe_sha256, identify_peer, sha256_file,
};
pub use client::{BrokerClient, SOCKET_ENV, default_socket_path};
pub use error::{BrokerError, ErrorCode, Result};
pub use hardening::{HardeningReport, harden_process};
pub use protocol::{BrokerStatus, Request, Response, ResponseData};
pub use server::{AuditLog, BrokerConfig, BrokerServer, DEFAULT_IO_TIMEOUT};
pub use types::{AuditEntry, AuditOp, AuditOutcome, ClientRole, PeerIdentity, SecretBytes, SecretKey, SecretMeta};
pub use vault::{DEFAULT_IDLE_TIMEOUT, KdfParams, VAULT_MAGIC, Vault};
