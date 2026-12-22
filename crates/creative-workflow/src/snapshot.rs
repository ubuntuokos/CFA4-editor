//! Durable P0 snapshot of one creative project (engine, canvas, skills, proposals, audit hashes).
//!
//! Persistence lives in `cfa4-store` (`story` schema). This type is the in-process contract only.

use serde::{Deserialize, Serialize};

use crate::agents::MutationProposal;
use crate::audit_chain::AuditEvent;
use crate::canvas::CanvasSnapshot;
use crate::project::CreativeProject;
use crate::runtime::AiRuntimeState;
use crate::skills::CreativeSkill;
use crate::workflow::{CreativeWorkflow, WorkflowExecution};

/// One creative project as stored and reloaded (AC-01).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreativeSnapshot {
    pub project: CreativeProject,
    pub workflow: CreativeWorkflow,
    pub execution: Option<WorkflowExecution>,
    pub canvas: CanvasSnapshot,
    pub skills: Vec<CreativeSkill>,
    pub proposals: Vec<MutationProposal>,
    pub audit: Vec<AuditEvent>,
    pub runtime: AiRuntimeState,
    pub next_proposal: u32,
}
