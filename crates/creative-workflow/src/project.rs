//! Creative project (§3.1) and its state machine (§7.1).

use serde::{Deserialize, Serialize};

use crate::error::{CreativeError, Result};
use crate::ids::{check_id, check_text};

/// Project lifecycle (§7.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum ProjectState {
    Draft,
    Planning,
    Review,
    Approved,
    InProgress,
    Validation,
    Completed,
    Paused,
    Failed,
    Cancelled,
    Archived,
}

impl ProjectState {
    pub fn name(self) -> &'static str {
        match self {
            ProjectState::Draft => "DRAFT",
            ProjectState::Planning => "PLANNING",
            ProjectState::Review => "REVIEW",
            ProjectState::Approved => "APPROVED",
            ProjectState::InProgress => "IN_PROGRESS",
            ProjectState::Validation => "VALIDATION",
            ProjectState::Completed => "COMPLETED",
            ProjectState::Paused => "PAUSED",
            ProjectState::Failed => "FAILED",
            ProjectState::Cancelled => "CANCELLED",
            ProjectState::Archived => "ARCHIVED",
        }
    }

    /// Allowed transitions. `Paused` resumes only through [`CreativeProject::resume`].
    pub fn can_become(self, to: ProjectState) -> bool {
        use ProjectState::*;
        match (self, to) {
            (Draft, Planning | Cancelled) => true,
            (Planning, Review | Paused | Failed | Cancelled) => true,
            (Review, Approved | Planning | Paused | Failed | Cancelled) => true,
            (Approved, InProgress | Paused | Cancelled) => true,
            (InProgress, Validation | Paused | Failed | Cancelled) => true,
            (Validation, Completed | InProgress | Paused | Failed | Cancelled) => true,
            (Completed, Archived) => true,
            (Paused, Failed | Cancelled) => true,
            (Failed, Planning | Cancelled | Archived) => true,
            (Cancelled, Archived) => true,
            (Archived, _) => false,
            _ => false,
        }
    }
}

/// Root creative project (AC-01). Persistence to the story schema is a later P0 step.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreativeProject {
    pub id: String,
    pub title: String,
    pub goal: String,
    pub state: ProjectState,
    /// State to restore when leaving `PAUSED`.
    pub paused_from: Option<ProjectState>,
    pub revision: u32,
}

impl CreativeProject {
    /// Creates a project in `DRAFT` (AC-01).
    pub fn create(id: &str, title: &str, goal: &str) -> Result<Self> {
        check_id(id)?;
        check_text("title", title)?;
        check_text("goal", goal)?;
        if title.is_empty() {
            return Err(CreativeError::new("CREATIVE_TITLE", "the title must not be empty"));
        }
        Ok(Self { id: id.to_string(), title: title.to_string(), goal: goal.to_string(), state: ProjectState::Draft, paused_from: None, revision: 1 })
    }

    /// Moves to `to` if the transition is allowed. `APPROVED` is applied only by the engine after the ledger.
    pub fn transition(&mut self, to: ProjectState) -> Result<()> {
        if to == ProjectState::Paused {
            return self.pause();
        }
        if self.state == ProjectState::Paused && to != ProjectState::Failed && to != ProjectState::Cancelled {
            return Err(CreativeError::new("CREATIVE_PROJECT_TRANSITION", "a paused project resumes with resume(), it does not jump"));
        }
        if !self.state.can_become(to) {
            return Err(CreativeError::new("CREATIVE_PROJECT_TRANSITION", format!("{} cannot become {}", self.state.name(), to.name())));
        }
        self.state = to;
        self.paused_from = None;
        self.bump()?;
        Ok(())
    }

    pub fn pause(&mut self) -> Result<()> {
        if !self.state.can_become(ProjectState::Paused) {
            return Err(CreativeError::new("CREATIVE_PROJECT_TRANSITION", format!("{} cannot become PAUSED", self.state.name())));
        }
        self.paused_from = Some(self.state);
        self.state = ProjectState::Paused;
        self.bump()
    }

    pub fn resume(&mut self) -> Result<()> {
        if self.state != ProjectState::Paused {
            return Err(CreativeError::new("CREATIVE_PROJECT_TRANSITION", "only a paused project can resume"));
        }
        let Some(prev) = self.paused_from else {
            return Err(CreativeError::new("CREATIVE_PROJECT_TRANSITION", "paused project has no stored state"));
        };
        self.state = prev;
        self.paused_from = None;
        self.bump()
    }

    fn bump(&mut self) -> Result<()> {
        self.revision = self.revision.checked_add(1).ok_or_else(|| CreativeError::new("CREATIVE_REVISION", "project revision overflow"))?;
        Ok(())
    }
}
