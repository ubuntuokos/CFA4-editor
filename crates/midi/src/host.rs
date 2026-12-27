// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Process-isolated CLAP/LV2 host contract (D9 step 2). This crate does not load plugin binaries.

use std::path::{Path, PathBuf};

use crate::error::MidiError;
use crate::sampler::PlanarAudio;

/// Plugin binary family for the second-step host.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PluginKind {
    Clap,
    Lv2,
}

/// Opaque plugin instance id.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PluginId(pub u32);

/// Crash-isolation error model: a plugin fault never panics the editor.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum HostError {
    #[error("plugin host is not available in M4 step 1: {0}")]
    NotAvailable(String),
    #[error("plugin crashed in the isolated process: {plugin}: {detail}")]
    CrashIsolated { plugin: String, detail: String },
    #[error("plugin host timed out")]
    Timeout,
    #[error("plugin host protocol error: {0}")]
    Protocol(String),
    #[error("plugin is not loaded")]
    NotLoaded,
    #[error("plugin path refused: {0}")]
    Path(String),
}

impl From<HostError> for MidiError {
    fn from(value: HostError) -> Self {
        MidiError::Host(value.to_string())
    }
}

/// Isolated plugin host. Implementations run the plugin in another process.
pub trait IsolatedPluginHost {
    fn load(&mut self, kind: PluginKind, path: &Path) -> Result<PluginId, HostError>;
    fn process(&mut self, id: PluginId, input: &PlanarAudio) -> Result<PlanarAudio, HostError>;
    fn unload(&mut self, id: PluginId) -> Result<(), HostError>;
}

/// Step-1 stub: records the contract and refuses to load a binary.
#[derive(Debug, Default)]
pub struct ContractPluginHost;

impl IsolatedPluginHost for ContractPluginHost {
    fn load(&mut self, kind: PluginKind, path: &Path) -> Result<PluginId, HostError> {
        reject_plugin_path(path)?;
        let _ = kind;
        Err(HostError::NotAvailable("CLAP/LV2 process host arrives in D9 step 2 after the R8 audit".into()))
    }

    fn process(&mut self, _id: PluginId, _input: &PlanarAudio) -> Result<PlanarAudio, HostError> {
        Err(HostError::NotLoaded)
    }

    fn unload(&mut self, _id: PluginId) -> Result<(), HostError> {
        Err(HostError::NotLoaded)
    }
}

/// Test double that simulates a plugin crash without taking down the caller.
#[derive(Debug, Default)]
pub struct CrashSimulatingHost {
    loaded: Option<(PluginId, PathBuf)>,
    crash_on_process: bool,
}

impl CrashSimulatingHost {
    pub fn crashing() -> Self {
        Self { loaded: None, crash_on_process: true }
    }
}

impl IsolatedPluginHost for CrashSimulatingHost {
    fn load(&mut self, _kind: PluginKind, path: &Path) -> Result<PluginId, HostError> {
        reject_plugin_path(path)?;
        let id = PluginId(1);
        self.loaded = Some((id, path.to_path_buf()));
        Ok(id)
    }

    fn process(&mut self, id: PluginId, input: &PlanarAudio) -> Result<PlanarAudio, HostError> {
        match &self.loaded {
            Some((loaded, path)) if *loaded == id => {
                if self.crash_on_process {
                    Err(HostError::CrashIsolated { plugin: path.display().to_string(), detail: "simulated worker abort".into() })
                } else {
                    Ok(input.clone())
                }
            }
            _ => Err(HostError::NotLoaded),
        }
    }

    fn unload(&mut self, id: PluginId) -> Result<(), HostError> {
        match &self.loaded {
            Some((loaded, _)) if *loaded == id => {
                self.loaded = None;
                Ok(())
            }
            _ => Err(HostError::NotLoaded),
        }
    }
}

fn reject_plugin_path(path: &Path) -> Result<(), HostError> {
    let s = path.to_string_lossy();
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Err(HostError::Path("remote plugin fetch is refused".into()));
    }
    if s.is_empty() {
        return Err(HostError::Path("empty path".into()));
    }
    Ok(())
}
