//! CFA4 AI runtime (layer L2).
//!
//! One small interface between the AI features (`cfa4-speech`, `cfa4-tts`, later the NPU path of
//! R4) and the accelerators the compute router (`cfa4-route`, ADR 0004) can name. It has three
//! parts:
//!
//! - [`Runtime`] and [`Session`]: a runtime loads one **graph** of a model (the Whisper encoder,
//!   the Kokoro decoder…) onto a device and runs it on named [`Tensor`]s. The candle-CPU
//!   implementation is the first one; Burn on Vulkan (R3.2, R3.3) and the Intel NPU (R4: encoder
//!   only) follow.
//! - [`RuntimeBackend`]: the adapter that registers a runtime in the router as a
//!   [`cfa4_route::Backend`], so a route is chosen, declined and reported like every other.
//! - [`run_routed`]: asks the router for a route, runs the work, and, when the run fails in a way
//!   another device could survive ([`AiError::falls_back`]: out of memory, lost device, a driver
//!   that refuses), moves on with [`cfa4_route::Router::next_after`]. AI work is restartable (a
//!   chunk of audio, a sentence), so a failed chunk simply runs again on the next route. Every
//!   attempt is kept for the UI and `perf.stats`.
//!
//! This crate contains no accelerator code and no `unsafe`; the backends live in the crates that
//! own the models.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use cfa4_route::{Backend, BackendId, Decision, Device, DeviceKind, Inventory, Router, Task, Vendor};

/// Most elements one tensor may hold (hostile model shapes cannot ask for unbounded memory).
pub const MAX_TENSOR_ELEMENTS: usize = 1 << 28;
/// Most tensors in one request or answer.
pub const MAX_TENSORS: usize = 64;
/// Most routes [`run_routed`] tries for one piece of work.
pub const MAX_ATTEMPTS: usize = 8;

/// Errors of the AI runtime. Every failure is reported, never a panic.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AiError {
    /// The device ran out of memory. Another device may have room.
    #[error("the device ran out of memory: {0}")]
    OutOfMemory(String),
    /// The device or its driver went away or stopped answering.
    #[error("the device was lost: {0}")]
    DeviceLost(String),
    /// The backend cannot run this graph on this device (an operator or size it does not support).
    #[error("not supported on this device: {0}")]
    Unsupported(String),
    /// The model file is damaged or does not fit the graph. No other device helps.
    #[error("the model file is damaged: {0}")]
    ModelCorrupt(String),
    /// The input is wrong (shape, size, too long). No other device helps.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The router has no route left.
    #[error("no route: {0}")]
    NoRoute(String),
    /// Anything else, with the backend's own message in English.
    #[error("{0}")]
    Other(String),
}

impl AiError {
    /// Whether a run on another device can still succeed. A damaged model or a wrong input
    /// fails the same way everywhere, so the caller gets that error at once.
    pub fn falls_back(&self) -> bool {
        matches!(self, AiError::OutOfMemory(_) | AiError::DeviceLost(_) | AiError::Unsupported(_) | AiError::Other(_))
    }

    /// A stable code for `perf.stats` and for the Qt error table (R5.2): the engine's English
    /// text is never the main message in the interface.
    pub fn code(&self) -> &'static str {
        match self {
            AiError::OutOfMemory(_) => "ai.out_of_memory",
            AiError::DeviceLost(_) => "ai.device_lost",
            AiError::Unsupported(_) => "ai.unsupported",
            AiError::ModelCorrupt(_) => "ai.model_corrupt",
            AiError::InvalidInput(_) => "ai.invalid_input",
            AiError::NoRoute(_) => "ai.no_route",
            AiError::Other(_) => "ai.other",
        }
    }
}

/// A named n-dimensional array. `f32` activations or `i64` token ids.
#[derive(Debug, Clone, PartialEq)]
pub struct Tensor {
    shape: Vec<usize>,
    data: TensorData,
}

/// The elements of a [`Tensor`].
#[derive(Debug, Clone, PartialEq)]
pub enum TensorData {
    F32(Vec<f32>),
    I64(Vec<i64>),
}

impl Tensor {
    fn checked(shape: Vec<usize>, len: usize) -> Result<Vec<usize>, AiError> {
        let count = shape.iter().try_fold(1usize, |a, d| a.checked_mul(*d));
        match count {
            Some(n) if n == len && n <= MAX_TENSOR_ELEMENTS => Ok(shape),
            Some(n) if n > MAX_TENSOR_ELEMENTS => Err(AiError::InvalidInput(format!("tensor of {n} elements is too large"))),
            _ => Err(AiError::InvalidInput(format!("shape {shape:?} does not match {len} elements"))),
        }
    }

    pub fn f32(shape: Vec<usize>, data: Vec<f32>) -> Result<Tensor, AiError> {
        let shape = Tensor::checked(shape, data.len())?;
        Ok(Tensor { shape, data: TensorData::F32(data) })
    }

    pub fn i64(shape: Vec<usize>, data: Vec<i64>) -> Result<Tensor, AiError> {
        let shape = Tensor::checked(shape, data.len())?;
        Ok(Tensor { shape, data: TensorData::I64(data) })
    }

    pub fn shape(&self) -> &[usize] {
        &self.shape
    }

    pub fn data(&self) -> &TensorData {
        &self.data
    }

    pub fn as_f32(&self) -> Option<&[f32]> {
        match &self.data {
            TensorData::F32(v) => Some(v),
            TensorData::I64(_) => None,
        }
    }

    pub fn as_i64(&self) -> Option<&[i64]> {
        match &self.data {
            TensorData::I64(v) => Some(v),
            TensorData::F32(_) => None,
        }
    }
}

/// Named tensors: the inputs or the outputs of one run.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tensors(BTreeMap<String, Tensor>);

impl Tensors {
    pub fn new() -> Tensors {
        Tensors::default()
    }

    /// Adds a tensor. At most [`MAX_TENSORS`], names unique.
    pub fn insert(&mut self, name: &str, tensor: Tensor) -> Result<(), AiError> {
        if self.0.len() >= MAX_TENSORS && !self.0.contains_key(name) {
            return Err(AiError::InvalidInput(format!("more than {MAX_TENSORS} tensors")));
        }
        self.0.insert(name.to_owned(), tensor);
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&Tensor> {
        self.0.get(name)
    }

    /// The tensor `name`, or an [`AiError::InvalidInput`] naming it.
    pub fn require(&self, name: &str) -> Result<&Tensor, AiError> {
        self.get(name).ok_or_else(|| AiError::InvalidInput(format!("missing tensor `{name}`")))
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// What to load: one graph of one model, from files already downloaded and checked
/// (`cfa4-fetch`, sha256 pinned; the runtime does not download).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModelRef {
    /// The model id of the catalogue (`whisper-small`).
    pub model: String,
    /// The graph of the model (`encoder`, `decoder`, `kokoro.decoder`).
    pub graph: String,
    pub files: Vec<PathBuf>,
    /// The memory the graph needs on the device, in MiB (weights and working set); the router's
    /// memory budget comes from the routing table, this lets a backend decline early.
    pub needs_memory_mb: u64,
}

/// What a loaded session runs on, for the UI and `perf.stats`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceInfo {
    pub backend: BackendId,
    pub device: String,
    pub name: String,
}

/// One graph loaded on one device.
pub trait Session: Send {
    fn device_info(&self) -> DeviceInfo;

    /// Runs the graph. May be called again after an error only on a new session.
    fn run(&mut self, inputs: &Tensors) -> Result<Tensors, AiError>;
}

/// An accelerator backend of the AI family: knows its router identity, which devices it can use,
/// whether it takes a task there, and how to load a graph onto a device.
pub trait Runtime: Send + Sync {
    fn backend_id(&self) -> &BackendId;

    /// The kinds of device this runtime uses (`Cpu` for candle, `Gpu` for Burn on Vulkan).
    fn device_kinds(&self) -> &[DeviceKind];

    /// Restrict to some makers' devices (empty: any maker; the vendor-neutral Vulkan path).
    fn vendors(&self) -> &[Vendor] {
        &[]
    }

    /// Cheap check, nothing is loaded: `Err` carries the English reason shown as "declined".
    fn accepts(&self, task: &Task, device: &Device) -> Result<(), String> {
        let _ = (task, device);
        Ok(())
    }

    fn load(&self, model: &ModelRef, device: &Device) -> Result<Box<dyn Session>, AiError>;
}

/// Registers a [`Runtime`] in the router.
pub struct RuntimeBackend {
    runtime: Arc<dyn Runtime>,
}

impl RuntimeBackend {
    pub fn new(runtime: Arc<dyn Runtime>) -> RuntimeBackend {
        RuntimeBackend { runtime }
    }
}

impl Backend for RuntimeBackend {
    fn id(&self) -> &BackendId {
        self.runtime.backend_id()
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        let vendors = self.runtime.vendors();
        inventory
            .devices()
            .iter()
            .filter(|d| self.runtime.device_kinds().contains(&d.kind))
            .filter(|d| d.kind == DeviceKind::Cpu || vendors.is_empty() || vendors.contains(&d.vendor))
            .collect()
    }

    fn accepts(&self, task: &Task, device: &Device) -> Result<(), String> {
        self.runtime.accepts(task, device)
    }
}

/// One route tried by [`run_routed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub backend: BackendId,
    pub device: String,
    /// `None`: this route did the work.
    pub error: Option<AiError>,
}

/// The answer of [`run_routed`]: the result and every route tried, in order.
#[derive(Debug)]
pub struct Routed<T> {
    pub result: Result<T, AiError>,
    pub attempts: Vec<Attempt>,
}

/// The route the router chooses on this machine for `task` when `runtime` is the accelerator
/// offered (the shipped table, the devices of `/sys`, the user's route preferences), and only when
/// that route is `runtime`'s (the decision and the device it names): `None` means "stay on the CPU path", whether the router chose
/// another backend, declined every device, or could not be set up. Loading the model and falling
/// back on errors is the caller's job ([`run_routed`] for restartable work).
pub fn gpu_route(task: &Task, runtime: Arc<dyn Runtime>) -> Option<(Decision, Device)> {
    let table = cfa4_route::Table::builtin().ok()?;
    let prefs = cfa4_route::Preferences::user_file_path().map(|p| cfa4_route::Preferences::load_user_file(&p).0).unwrap_or_default();
    let mut router = Router::new(table, cfa4_route::probe::probe(std::path::Path::new("/")), prefs);
    let id = runtime.backend_id().clone();
    router.register(Arc::new(RuntimeBackend::new(runtime)));
    // the route view (perf.stats `route`, the Qt Accelerators page) shows this chain, whoever wins
    cfa4_route::report::publish(router.chain(task));
    let decision = router.choose(task).ok().filter(|d| d.backend == id)?;
    let device = router.inventory().devices().iter().find(|d| d.id == decision.device)?.clone();
    Some((decision, device))
}

/// Runs `work` on the route the router chooses for `task`, and on the next route while it fails
/// with an error that [`AiError::falls_back`]. `work` gets the [`Decision`] (backend and device)
/// and must start from scratch each time (restartable work only).
pub fn run_routed<T>(router: &Router, task: &Task, mut work: impl FnMut(&Decision) -> Result<T, AiError>) -> Routed<T> {
    let mut attempts = Vec::new();
    let mut decision = match router.choose(task) {
        Ok(d) => d,
        Err(e) => return Routed { result: Err(AiError::NoRoute(e.to_string())), attempts },
    };
    loop {
        match work(&decision) {
            Ok(v) => {
                attempts.push(Attempt { backend: decision.backend.clone(), device: decision.device.to_string(), error: None });
                return Routed { result: Ok(v), attempts };
            }
            Err(e) => {
                attempts.push(Attempt { backend: decision.backend.clone(), device: decision.device.to_string(), error: Some(e.clone()) });
                if !e.falls_back() || attempts.len() >= MAX_ATTEMPTS {
                    return Routed { result: Err(e), attempts };
                }
                if matches!(e, AiError::DeviceLost(_)) {
                    router.exclude_failed(&decision, &e.to_string());
                }
                decision = match router.next_after(task, &decision) {
                    Ok(d) => d,
                    Err(_) => return Routed { result: Err(e), attempts },
                };
            }
        }
    }
}

#[cfg(feature = "vulkan")]
pub mod vulkan;

#[cfg(test)]
mod tests;
