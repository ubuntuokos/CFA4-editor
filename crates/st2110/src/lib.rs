//! Clean-room SMPTE ST 2110 essence formats for the CFA4 live studio (CFA4-LIVE-STUDIO-001 ST 2110
//! addendum, phases T0, T1 and T1b).
//!
//! - [`rtp`]: the RTP fixed header (RFC 3550) with ST 2110's constraints.
//! - [`sdp`]: session descriptions (RFC 4566 / 8866) with `ts-refclk`, `mediaclk` and `fmtp`.
//! - [`video`], [`mod@format`]: the ST 2110-20 video description (sampling, depth, pgroups, the
//!   `fmtp` parameters with the -21 and -10:2022 additions).
//! - [`clock`]: PTP (TAI) time, the media clock and RTP timestamps aligned to the SMPTE Epoch,
//!   frame and field timestamps (59.94 Hz steps 1501/1502 exactly), `ptp4l` state from `pmc`, and
//!   the sender's `ts-refclk` / `mediaclk` with and without a PTP lock.
//! - [`validate`]: the network rules of ST 2110-10:2022 as a checker over a parsed SDP (reserved
//!   multicast ranges, one RTP session per stream, ST 2022-7 pairs, `MAXUDP`, no JPEG XS).
//! - [`pack`]: ST 2110-20 packetization (General and Block Packing Mode) and reassembly, and
//!   conversion between sample planes and pgroup rows.
//!
//! - [`receiver`]: the receiving side of a -20 stream without sockets: two legs (ST 2022-7), in-order
//!   delivery, the Link Offset Delay and the counters (T3).
//!
//! - [`rtcp`]: RTCP Sender Reports and the media-clock estimate for `mediaclk:sender` streams (T3, V-07).
//!
//! - [`net`]: UDP receiving (one socket and thread per leg, multicast join, big receive buffer) around
//!   a [`receiver::Receiver`] (T3).
//!
//! Only [`net`] opens sockets and starts threads; the other modules are pure. Every input from the
//! network is checked; malformed data is an [`Error`], never a panic.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod clock;
pub mod format;
pub mod net;
pub mod pack;
pub mod receiver;
pub mod rgba;
pub mod rtcp;
pub mod rtp;
pub mod sdp;
pub mod validate;
pub mod video;

pub use format::VideoFormat;
pub use pack::{Depacketizer, Image, Packetizer, Planes, planes_to_rows, rows_to_planes};
pub use receiver::{Leg, Receiver, ReceiverStats};

/// ST 2110-10 Standard UDP Size Limit: the largest UDP datagram, header included.
pub const STANDARD_UDP_LIMIT: usize = 1460;
/// ST 2110-10 Extended UDP Size Limit (signalled with `MAXUDP`).
pub const EXTENDED_UDP_LIMIT: usize = 8960;
/// The UDP header inside the datagram size limit.
pub const UDP_HEADER_LEN: usize = 8;

/// Errors from parsing or building ST 2110 data.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Error {
    #[error("truncated {0}")]
    Truncated(&'static str),
    #[error("invalid: {0}")]
    Invalid(&'static str),
    #[error("missing {0}")]
    Missing(&'static str),
    #[error("unsupported: {0}")]
    Unsupported(String),
}
