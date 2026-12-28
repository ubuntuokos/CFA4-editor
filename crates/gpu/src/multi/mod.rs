//! Running one computation on one or two GPUs (CFA4-VRAMSHARE-001 WP-04). The job is a chain of
//! matrix products `Y = X · W1 · … · Wk`, split between two devices by rows ([`Strategy::Split`])
//! or by layers ([`Strategy::Pipeline`]); data crosses between them through
//! [`crate::transfer::HostStaging`] and the result is compared with a single GPU's. The layer
//! chooses no device and no inference mode: the caller names both GPUs.

mod run;
#[cfg(test)]
mod tests;

use std::time::Duration;

use crate::transfer::TransferError;

pub use run::{run, single};

/// The largest matrix side and chain length accepted: free VRAM is not known on every driver.
pub const MAX_N: u32 = 2048;
pub const MAX_LAYERS: u32 = 16;
/// The agreement asked of a split result (decision D15).
pub const TOLERANCE: f64 = 1e-5;

fn invalid(why: &str) -> TransferError {
    TransferError::InvalidRequest(why.into())
}

/// The inputs: `n × n` matrices, row major.
#[derive(Clone, Debug)]
pub struct Job {
    n: u32,
    x: Vec<f32>,
    weights: Vec<Vec<f32>>,
}

impl Job {
    /// `x` and every matrix of `weights` hold `n * n` values.
    pub fn new(n: u32, x: Vec<f32>, weights: Vec<Vec<f32>>) -> Result<Self, TransferError> {
        Self::check_size(n, weights.len())?;
        let cells = n as usize * n as usize;
        if x.len() != cells || weights.iter().any(|w| w.len() != cells) {
            return Err(invalid("a matrix does not have n * n values"));
        }
        Ok(Self { n, x, weights })
    }

    /// The same job for the same arguments on every machine. `X` is in `[0, 1)` and the weights
    /// in `[0, 2/n)`, so the values stay near one through the chain.
    pub fn generate(n: u32, layers: u32, seed: u32) -> Result<Self, TransferError> {
        Self::check_size(n, layers as usize)?;
        let cells = n as usize * n as usize;
        let mut state = seed.wrapping_mul(0x9E37_79B9) | 1;
        let mut next = move || {
            // xorshift32; 24 bits fit an f32 exactly
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state >> 8) as f32 / 16_777_216.0
        };
        let x = (0..cells).map(|_| next()).collect();
        let scale = 2.0 / n as f32;
        let weights = (0..layers).map(|_| (0..cells).map(|_| next() * scale).collect()).collect();
        Ok(Self { n, x, weights })
    }

    fn check_size(n: u32, layers: usize) -> Result<(), TransferError> {
        if !(1..=MAX_N).contains(&n) {
            return Err(invalid("the matrix side is out of range"));
        }
        if !(1..=MAX_LAYERS as usize).contains(&layers) {
            return Err(invalid("the number of layers is out of range"));
        }
        Ok(())
    }

    pub fn n(&self) -> u32 {
        self.n
    }

    pub fn layers(&self) -> u32 {
        // at most MAX_LAYERS
        self.weights.len() as u32
    }
}

/// How the work is shared between the two devices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    /// The primary computes this percentage (1 to 99) of the rows of `X`, the secondary the rest,
    /// each through the whole chain.
    Split { primary_percent: u32 },
    /// The primary computes the first `first_layers` products, the secondary the others.
    Pipeline { first_layers: u32 },
}

impl Strategy {
    pub fn name(self) -> &'static str {
        match self {
            Self::Split { .. } => "split",
            Self::Pipeline { .. } => "pipeline",
        }
    }
}

/// A finished run.
#[derive(Clone, Debug)]
pub struct Outcome {
    /// `Y`, on the host.
    pub result: Vec<f32>,
    /// How many GPUs computed it.
    pub devices: u32,
    /// Why only one of the two asked for did the work.
    pub fallback: Option<String>,
    /// Time spent moving data from one GPU to the other.
    pub transfer: Duration,
    /// The whole run, uploads and the read-back included.
    pub elapsed: Duration,
}

/// The largest `|a − b| / max(|a|, |b|, 1)` over all values; infinite when the lengths differ or a
/// value is not finite.
pub fn deviation(reference: &[f32], result: &[f32]) -> f64 {
    if reference.len() != result.len() {
        return f64::INFINITY;
    }
    reference.iter().zip(result).fold(0.0, |worst: f64, (&a, &b)| {
        let (a, b) = (f64::from(a), f64::from(b));
        if !a.is_finite() || !b.is_finite() {
            return f64::INFINITY;
        }
        worst.max((a - b).abs() / a.abs().max(b.abs()).max(1.0))
    })
}
