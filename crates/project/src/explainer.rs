//! What `explainer.build` (CFA4-EXPLAINER-VIDEO-001 EX-3) remembers about a video it made. The
//! timeline clips are ordinary clips; this only says which of them belong to which scene.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::{ClipId, ItemId};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainerBuild {
    pub sequence: ItemId,
    /// The build list as last built (JSON).
    pub script: String,
    pub name: String,
    pub scenes: Vec<ExplainerScene>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExplainerScene {
    pub id: String,
    pub narration: ClipId,
    pub graphic: ClipId,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub captions: Vec<ClipId>,
    /// How long before the end of the graphic clip the next scene's transition starts.
    #[serde(default)]
    pub transition_lead: Tick,
}
