//! AI runtime presence as seen by the creative core. Manual editing never consults this.

use serde::{Deserialize, Serialize};

/// Whether a local AI runtime is usable. The creative core never starts, downloads or licenses a model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiRuntimeState {
    /// Runtime process is up and a previously user-accepted model may be used.
    Available,
    /// Runtime is stopped (`aiRuntime.stop` or never started).
    #[default]
    Stopped,
    /// No runtime is installed or reachable.
    Missing,
    /// Offline: no network, and the local runtime is treated as unavailable for AI steps.
    Offline,
}

impl AiRuntimeState {
    /// AI-assisted and hybrid AI work may start only when the runtime is available.
    pub fn allows_ai(self) -> bool {
        matches!(self, AiRuntimeState::Available)
    }

    pub fn name(self) -> &'static str {
        match self {
            AiRuntimeState::Available => "AVAILABLE",
            AiRuntimeState::Stopped => "STOPPED",
            AiRuntimeState::Missing => "MISSING",
            AiRuntimeState::Offline => "OFFLINE",
        }
    }
}
