//! Host side of the CFA4 AI worker protocol (v5) for speech (AI-MOVE phase 3,
//! `docs/plans/CFA4-AI-MODULES-ATHELYEZES-001.md`).
//!
//! [`WorkerTranscriber`] starts the speech worker (built from the CFA4-AI_modules repository) as a
//! separate process, talks to it over a Unix socket in a private directory and hands the audio over
//! through shared memory (`/dev/shm/cfa4-ai-<token>`, plain files: no `unsafe`). The editor has no
//! dependency on the AI repository, only on this protocol. A missing worker, a missing model or a
//! worker that dies is an error, never a silent fallback.
//!
//! [`LlmSession`] does the same for text generation with the language-model worker.

mod client;
mod llm;
mod process;

pub use client::{JobError, Segments, run_job};
pub use llm::{ChatMessage, GenerateOptions, LLM_IMPL, LlmAnswer, LlmConfig, LlmError, LlmEvent, LlmSession, Role};
pub use process::WorkerTranscriber;
