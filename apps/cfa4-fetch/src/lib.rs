//! Library helpers for `cfa4-fetch` (Secret Broker FD-lease integration, D-SB1 / D-5).

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod broker;
