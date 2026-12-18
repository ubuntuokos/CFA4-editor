use serde::{Deserialize, Serialize};

/// The seven stages, in order. The vocabulary is closed: nothing else is a stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Stage {
    Ref,
    Story,
    Character,
    Keyframes,
    Clips,
    Audio,
    Final,
}

impl Stage {
    pub const ALL: [Stage; 7] = [Stage::Ref, Stage::Story, Stage::Character, Stage::Keyframes, Stage::Clips, Stage::Audio, Stage::Final];

    pub fn name(self) -> &'static str {
        match self {
            Stage::Ref => "REF",
            Stage::Story => "STORY",
            Stage::Character => "CHARACTER",
            Stage::Keyframes => "KEYFRAMES",
            Stage::Clips => "CLIPS",
            Stage::Audio => "AUDIO",
            Stage::Final => "FINAL",
        }
    }

    pub fn from_name(name: &str) -> Option<Stage> {
        Stage::ALL.iter().copied().find(|s| s.name().eq_ignore_ascii_case(name))
    }

    /// The signals a stage may observe (W-1: a closed vocabulary; a rule outside it has no stage to live in).
    pub fn signals(self) -> &'static [&'static str] {
        match self {
            Stage::Ref => &["reference_present", "reference_licence"],
            Stage::Story => &["beat_count", "scene_count"],
            Stage::Character => &["character_sheet_present"],
            Stage::Keyframes => &["contact_sheet", "repeated_variant"],
            Stage::Clips => &["tempo_distribution", "slideshow_risk", "source_media"],
            Stage::Audio => &["beat_alignment", "loudness"],
            Stage::Final => &["delivery_check", "human_review"],
        }
    }
}

/// Where a stage stands. `WaitingForMedia` is what a run without a provider reports: never a false pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StageState {
    NotStarted,
    Ready,
    Running,
    WaitingForMedia,
    Pass,
    PassWithWarnings,
    Blocked,
    ReviewPending,
    ReviewPass,
    ReviewFail,
    NotApplicable,
}

impl StageState {
    /// Does the next stage have the right to start?
    pub fn lets_next_start(self) -> bool {
        matches!(self, StageState::Pass | StageState::PassWithWarnings | StageState::ReviewPass | StageState::NotApplicable)
    }

    pub fn name(self) -> &'static str {
        match self {
            StageState::NotStarted => "NOT_STARTED",
            StageState::Ready => "READY",
            StageState::Running => "RUNNING",
            StageState::WaitingForMedia => "WAITING_FOR_MEDIA",
            StageState::Pass => "PASS",
            StageState::PassWithWarnings => "PASS_WITH_WARNINGS",
            StageState::Blocked => "BLOCKED",
            StageState::ReviewPending => "REVIEW_PENDING",
            StageState::ReviewPass => "REVIEW_PASS",
            StageState::ReviewFail => "REVIEW_FAIL",
            StageState::NotApplicable => "NOT_APPLICABLE",
        }
    }
}
