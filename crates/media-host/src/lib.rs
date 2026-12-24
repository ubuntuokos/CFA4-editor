//! Engine-side client of `cfa4-media-host` (CFA4-SECURITY-001 B4, TECH-ADAPTATION-MASTER-001 §5.2).
//!
//! FFmpeg and GStreamer stay out of the engine process: a crash in a C parser ends that one host,
//! and the engine gets an error. The wire is versioned JSON lines (protocol [`PROTOCOL`], same
//! shape as `cfa4-ai-protocol` v3: version, correlation id, op, heartbeat) plus the existing
//! `cfa4-io-core` frame ring for pictures. No `unsafe`.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod client;
pub mod protocol;
pub mod source;

pub use client::{Host, HostError, locate};
pub use protocol::{PROGRAM, PROGRAM_ENV, PROTOCOL};
pub use source::{open_isolated, register_isolated_fallback};

#[cfg(test)]
mod protocol_tests {
    use crate::protocol::{PROTOCOL, Request, parse_request};

    #[test]
    fn rejects_wrong_protocol_and_relative_paths() {
        let mut req = Request::new(1, "hello");
        req.v = PROTOCOL + 1;
        assert!(req.validate().is_err());
        let line = br#"{"v":1,"id":1,"op":"open","path":"relative.mov"}"#;
        assert!(parse_request(line).is_err());
        let line = br#"{"v":1,"id":1,"op":"open","path":"/media/../etc/passwd"}"#;
        assert!(parse_request(line).is_err());
        let line = br#"{"v":1,"id":1,"op":"nope"}"#;
        assert!(parse_request(line).is_err());
        let line = br#"{"v":1,"id":1,"op":"hello"}"#;
        assert!(parse_request(line).is_ok());
    }
}
