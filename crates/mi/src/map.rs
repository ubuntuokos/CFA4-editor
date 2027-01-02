//! What the index knows about the media files of a project, as the map command `mi.map` reads it
//! (CFA4-KATOPSIS-ADAPTATION-001, KA-F1). The map is computed on demand from the project and these
//! rows; nothing here is stored.

use serde::{Deserialize, Serialize};

use crate::{IndexState, Provenance, TimeAnchor};

/// At most this many paths are asked for in one call.
pub const MAX_MAP_PATHS: usize = 5_000;
/// At most this many segments come back from one call, over all assets.
pub const MAX_MAP_SEGMENTS: usize = 20_000;
/// A transcript text in a map answer is cut after this many characters.
pub const MAX_MAP_TEXT: usize = 200;

/// The kind of a segment (`mi.segment.kind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SegmentKind {
    Shot,
    Scene,
    Speech,
    Silence,
    Music,
}

impl SegmentKind {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "shot" => Some(Self::Shot),
            "scene" => Some(Self::Scene),
            "speech" => Some(Self::Speech),
            "silence" => Some(Self::Silence),
            "music" => Some(Self::Music),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Shot => "shot",
            Self::Scene => "scene",
            Self::Speech => "speech",
            Self::Silence => "silence",
            Self::Music => "music",
        }
    }
}

/// The evidence behind a machine finding (`mi.evidence`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapEvidence {
    pub kind: String,
    pub model_id: Option<String>,
    pub confidence: Option<f32>,
    pub provenance: Provenance,
    pub review_state: String,
}

/// One segment of the active generation of an asset.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapSegment {
    pub id: String,
    pub kind: SegmentKind,
    pub anchor: TimeAnchor,
    pub provenance: Provenance,
    /// The transcript text, cut at [`MAX_MAP_TEXT`] characters.
    pub text: Option<String>,
    pub lang: Option<String>,
    pub speaker_name: Option<String>,
    pub evidence: Vec<MapEvidence>,
}

/// What the index knows about one path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapAsset {
    pub asset_id: String,
    pub path: String,
    pub state: IndexState,
    /// The last re-scan did not find the file.
    pub missing: bool,
    /// Ordered by start, end, id.
    pub segments: Vec<MapSegment>,
}

/// The answer for a set of paths.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MapAssets {
    /// Ordered by path; a path the index never saw is not listed.
    pub assets: Vec<MapAsset>,
    /// Segments were left out ([`MAX_MAP_SEGMENTS`]).
    pub truncated: bool,
}

/// Cut a transcript text for a map answer, on a character boundary.
pub fn cut_text(text: &str) -> String {
    text.chars().take(MAX_MAP_TEXT).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_kinds_round_trip_and_unknown_is_refused() {
        for k in [SegmentKind::Shot, SegmentKind::Scene, SegmentKind::Speech, SegmentKind::Silence, SegmentKind::Music] {
            assert_eq!(SegmentKind::parse(k.as_str()), Some(k));
        }
        assert_eq!(SegmentKind::parse("object"), None);
    }

    #[test]
    fn a_long_text_is_cut_on_a_character_boundary() {
        let text = "ő".repeat(MAX_MAP_TEXT + 5);
        assert_eq!(cut_text(&text).chars().count(), MAX_MAP_TEXT);
        assert_eq!(cut_text("rövid"), "rövid");
    }
}
