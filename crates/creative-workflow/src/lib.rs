//! CFA4 Creative Workflow Engine core (layer L2), P0 of `CFA4-CREATIVE-AI-WORKFLOW-001`.
//!
//! Pure logic: no UI, no database, no network, no AI runtime, no model files. Approval goes through
//! [`cfa4_approval::ApprovalLedger`], audit hashes through [`cfa4_audit`], production artefacts through
//! [`cfa4_gate::Production`], generation jobs through [`cfa4_tasks::Queue`]. Manual editing steps run
//! with the AI runtime stopped or missing.
//!
//! Errors are [`CreativeError`] values with stable `CREATIVE_*` codes. Nothing here panics on bad input.

#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::unimplemented, clippy::todo, clippy::unreachable))]

pub mod agents;
pub mod audit_chain;
pub mod canvas;
pub mod dag;
pub mod engine;
pub mod error;
pub mod hash;
pub mod ids;
pub mod project;
pub mod revision;
pub mod runtime;
pub mod skills;
pub mod snapshot;
pub mod step;
pub mod workflow;

pub use agents::{AgentRole, CreativeAgent, MutationProposal};
pub use audit_chain::{AuditChain, AuditEvent};
pub use canvas::{Canvas, CanvasObject, CanvasObjectKind, CanvasSnapshot, ImpactPreview, ObjectVersion};
pub use dag::topological_order;
pub use engine::{CreativeEngine, HumanGesture};
pub use error::CreativeError;
pub use project::{CreativeProject, ProjectState};
pub use runtime::AiRuntimeState;
pub use skills::{CreativeSkill, SkillEvaluator, SkillOrigin, SkillPermissions, SkillRegistry, SkillSpector, SkillState, SkillVersion};
pub use snapshot::CreativeSnapshot;
pub use step::{AiStepState, ExecutionMode, ManualStepState, StepState, WorkflowStep};
pub use workflow::{CreativeWorkflow, WorkflowExecution};
