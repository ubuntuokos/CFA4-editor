// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Built-in adapter descriptors, compiled in like `crates/route/routing.toml`.

use crate::descriptor::{AdapterDescriptor, parse_descriptor_toml};
use crate::error::AdapterError;

/// File names of the built-in descriptors.
pub const BUILTIN_FILES: &[&str] = &[
    "native.rust-media.toml",
    "gpu.wgpu.toml",
    "fallback.ffmpeg.toml",
    "fallback.gstreamer.toml",
    "worker.usd-import.toml",
    "worker.usd-probe.toml",
    "worker.vdb.toml",
];

const NATIVE_RUST_MEDIA: &str = include_str!("../builtin/native.rust-media.toml");
const GPU_WGPU: &str = include_str!("../builtin/gpu.wgpu.toml");
const FALLBACK_FFMPEG: &str = include_str!("../builtin/fallback.ffmpeg.toml");
const FALLBACK_GSTREAMER: &str = include_str!("../builtin/fallback.gstreamer.toml");
const WORKER_USD_IMPORT: &str = include_str!("../builtin/worker.usd-import.toml");
const WORKER_USD_PROBE: &str = include_str!("../builtin/worker.usd-probe.toml");
const WORKER_VDB: &str = include_str!("../builtin/worker.vdb.toml");

/// Raw TOML of every built-in descriptor, in [`BUILTIN_FILES`] order.
pub fn builtin_toml() -> &'static [&'static str] {
    &[NATIVE_RUST_MEDIA, GPU_WGPU, FALLBACK_FFMPEG, FALLBACK_GSTREAMER, WORKER_USD_IMPORT, WORKER_USD_PROBE, WORKER_VDB]
}

/// Parse and validate every built-in descriptor.
pub fn builtin_descriptors() -> Result<Vec<AdapterDescriptor>, AdapterError> {
    builtin_toml().iter().map(|text| parse_descriptor_toml(text)).collect()
}
