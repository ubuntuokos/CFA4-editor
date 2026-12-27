//! Ingest events (names proposed to the Event Fabric catalogue owner, plan 4.2).

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Event {
    RecordingStarted,
    RecordingStopped,
    RecordingInterrupted,
    SourceLost,
    SourceRecovered,
    GrowingMediaUpdated,
    MediaFinalized,
    MediaIntegrityChecked,
    MediaQuarantined,
    MediaReleased,
}

impl Event {
    pub fn name(self) -> &'static str {
        match self {
            Event::RecordingStarted => "ingest.recording.started",
            Event::RecordingStopped => "ingest.recording.stopped",
            Event::RecordingInterrupted => "ingest.recording.interrupted",
            Event::SourceLost => "ingest.source.lost",
            Event::SourceRecovered => "ingest.source.recovered",
            Event::GrowingMediaUpdated => "ingest.media.growing_updated",
            Event::MediaFinalized => "ingest.media.finalized",
            Event::MediaIntegrityChecked => "ingest.media.integrity_checked",
            Event::MediaQuarantined => "ingest.media.quarantined",
            Event::MediaReleased => "ingest.media.released",
        }
    }
}
