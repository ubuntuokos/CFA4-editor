//! The render node (KDN-14, slice S5 of `CFA4-KDENLIVE-EXECUTION-PLAN-001`, decision D-19, approved 2027-01-01).
//!
//! A render-only machine runs a [`Node`]; the editor talks to it over TLS 1.3 with the node's own
//! self-signed certificate, pinned by fingerprint. The first connection proves a one-time pairing code
//! (16 random characters, single use, expiring, burned by a few wrong tries) and receives a long-term
//! token; later connections prove the token. Nothing here starts a shell or an external command, the
//! node is off unless switched on, and every file it touches is named by a relative path that the
//! [`PathPolicy`] checks. This slice is the secure link; the render jobs that travel over it come next.

pub mod client;
pub mod node;
pub mod pairing;
pub mod policy;
pub mod tls;
pub mod transfer;
pub mod wire;

pub use client::{ClientError, Credentials, PairedNode, Session, connect};
pub use node::{Node, NodeConfig, NodeError};
pub use policy::{PathPolicy, PolicyError};
pub use wire::Message;
