//! Host side of the CFA4 AI worker protocol v3 for speech (AI-MOVE phase 3,
//! `docs/plans/CFA4-AI-MODULES-ATHELYEZES-001.md`).
//!
//! [`WorkerTranscriber`] starts the speech worker (built from the CFA4-AI_modules repository) as a
//! separate process, talks to it over a Unix socket in a private directory and hands the audio over
//! through shared memory (`/dev/shm/cfa4-ai-<token>`, plain files: no `unsafe`). The editor has no
//! dependency on the AI repository, only on this protocol. A missing worker, a missing model or a
//! worker that dies is an error, never a silent fallback. [`WorkerVad`] is the same for the Silero
//! voice-activity job (`silence.*`, AI-MOVE 3b).

mod client;
mod process;

pub use client::{JobError, Segments, VAD_IMPL, VadResult, run_job, run_vad_job};
pub use process::{WorkerTranscriber, WorkerVad};
