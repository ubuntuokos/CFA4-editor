//! Ten isolated creative agent roles (§3.2). Agents emit [`MutationProposal`] only (AC-03).

use serde::{Deserialize, Serialize};

use crate::canvas::CanvasObjectKind;
use crate::error::{CreativeError, Result};
use crate::ids::{check_id, check_text};

/// The ten creative roles. Each role may propose only its own object kinds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AgentRole {
    CreativeDirector,
    Screenwriter,
    CharacterDesigner,
    SceneDesigner,
    StoryboardArtist,
    Cinematographer,
    SoundDirector,
    ContinuitySupervisor,
    MediaAnalyst,
    ProductionCoordinator,
}

impl AgentRole {
    pub const ALL: [AgentRole; 10] = [
        AgentRole::CreativeDirector,
        AgentRole::Screenwriter,
        AgentRole::CharacterDesigner,
        AgentRole::SceneDesigner,
        AgentRole::StoryboardArtist,
        AgentRole::Cinematographer,
        AgentRole::SoundDirector,
        AgentRole::ContinuitySupervisor,
        AgentRole::MediaAnalyst,
        AgentRole::ProductionCoordinator,
    ];

    pub fn name(self) -> &'static str {
        match self {
            AgentRole::CreativeDirector => "CREATIVE_DIRECTOR",
            AgentRole::Screenwriter => "SCREENWRITER",
            AgentRole::CharacterDesigner => "CHARACTER_DESIGNER",
            AgentRole::SceneDesigner => "SCENE_DESIGNER",
            AgentRole::StoryboardArtist => "STORYBOARD_ARTIST",
            AgentRole::Cinematographer => "CINEMATOGRAPHER",
            AgentRole::SoundDirector => "SOUND_DIRECTOR",
            AgentRole::ContinuitySupervisor => "CONTINUITY_SUPERVISOR",
            AgentRole::MediaAnalyst => "MEDIA_ANALYST",
            AgentRole::ProductionCoordinator => "PRODUCTION_COORDINATOR",
        }
    }

    /// Object kinds this role may mention in a proposal.
    pub fn allowed_kinds(self) -> &'static [CanvasObjectKind] {
        match self {
            AgentRole::CreativeDirector => &[CanvasObjectKind::Project],
            AgentRole::Screenwriter => &[CanvasObjectKind::Script, CanvasObjectKind::Scene],
            AgentRole::CharacterDesigner => &[CanvasObjectKind::Character, CanvasObjectKind::VisualReference],
            AgentRole::SceneDesigner => &[CanvasObjectKind::Location, CanvasObjectKind::VisualReference],
            AgentRole::StoryboardArtist => &[CanvasObjectKind::StoryboardFrame, CanvasObjectKind::Shot],
            AgentRole::Cinematographer => &[CanvasObjectKind::Shot],
            AgentRole::SoundDirector => &[CanvasObjectKind::AudioAsset],
            AgentRole::ContinuitySupervisor => &[CanvasObjectKind::Character, CanvasObjectKind::Location, CanvasObjectKind::Scene],
            AgentRole::MediaAnalyst => {
                &[CanvasObjectKind::GeneratedImage, CanvasObjectKind::GeneratedVideo, CanvasObjectKind::VisualReference, CanvasObjectKind::AudioAsset]
            }
            AgentRole::ProductionCoordinator => &[CanvasObjectKind::GenerationJob, CanvasObjectKind::Skill, CanvasObjectKind::Project],
        }
    }
}

/// Structured change an agent may emit. The workflow engine validates and applies it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MutationProposal {
    pub id: String,
    pub role: AgentRole,
    pub target_id: String,
    pub target_kind: CanvasObjectKind,
    pub summary: String,
    pub patch: String,
    pub critical: bool,
}

impl MutationProposal {
    pub fn new(id: &str, role: AgentRole, target_id: &str, target_kind: CanvasObjectKind, summary: &str, patch: &str, critical: bool) -> Result<Self> {
        check_id(id)?;
        check_id(target_id)?;
        check_text("summary", summary)?;
        check_text("patch", patch)?;
        if !role.allowed_kinds().contains(&target_kind) {
            return Err(CreativeError::new("CREATIVE_AGENT_ROLE", format!("{} cannot propose a change to {}", role.name(), target_kind.name())));
        }
        Ok(Self { id: id.to_string(), role, target_id: target_id.to_string(), target_kind, summary: summary.to_string(), patch: patch.to_string(), critical })
    }
}

/// An agent session has no write handle to the project. It can only return proposals.
#[derive(Clone, Debug)]
pub struct CreativeAgent {
    pub role: AgentRole,
}

impl CreativeAgent {
    pub fn new(role: AgentRole) -> Self {
        Self { role }
    }

    pub fn propose(&self, proposal: MutationProposal) -> Result<MutationProposal> {
        if proposal.role != self.role {
            return Err(CreativeError::new("CREATIVE_AGENT_ROLE", "the proposal role does not match this agent"));
        }
        if !self.role.allowed_kinds().contains(&proposal.target_kind) {
            return Err(CreativeError::new("CREATIVE_AGENT_ROLE", "this role cannot touch that object kind"));
        }
        Ok(proposal)
    }
}
