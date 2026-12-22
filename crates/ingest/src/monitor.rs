//! Recording monitor (plan IN-3): counts what goes wrong while a recording runs and turns it into
//! ingest events and `lost` notes. Nothing is corrected silently: a timecode discontinuity is an
//! event, never a rewritten timestamp.

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::contract::RecordReport;
use crate::events::Event;

/// One thing the monitor noticed, with the event it maps to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Incident {
    pub event: Event,
    /// Presentation time of the frame that exposed it, if known.
    pub at: Option<Tick>,
    pub detail: String,
}

/// Counters for a running recording.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Monitor {
    frames: u64,
    dropped: u64,
    errors: u64,
    source_up: bool,
    started: bool,
    expected_next: Option<Tick>,
    /// Half a frame, in ticks: the tolerance before a gap counts as a discontinuity.
    tolerance: i64,
    discontinuities: u64,
    overrun: bool,
    incidents: Vec<Incident>,
}

impl Monitor {
    /// `frame_duration` is one frame in ticks; a gap larger than half a frame beyond the expected
    /// next timestamp is a discontinuity.
    pub fn new(frame_duration: Tick) -> Self {
        Self { source_up: true, tolerance: (frame_duration.0 / 2).max(0), ..Self::default() }
    }

    pub fn frames(&self) -> u64 {
        self.frames
    }
    pub fn dropped(&self) -> u64 {
        self.dropped
    }
    pub fn errors(&self) -> u64 {
        self.errors
    }
    pub fn discontinuities(&self) -> u64 {
        self.discontinuities
    }
    pub fn incidents(&self) -> &[Incident] {
        &self.incidents
    }

    fn push(&mut self, event: Event, at: Option<Tick>, detail: impl Into<String>) {
        self.incidents.push(Incident { event, at, detail: detail.into() });
    }

    /// A frame reached the writer. `pts` is its timestamp, `duration` its length.
    pub fn frame(&mut self, pts: Tick, duration: Tick) {
        self.started = true;
        self.frames = self.frames.saturating_add(1);
        if let Some(exp) = self.expected_next {
            let gap = pts.0.saturating_sub(exp.0);
            if gap.abs() > self.tolerance {
                self.discontinuities = self.discontinuities.saturating_add(1);
                self.push(Event::RecordingInterrupted, Some(pts), format!("timestamp discontinuity: expected {} got {} (ticks)", exp.0, pts.0));
            }
        }
        self.expected_next = Some(Tick(pts.0.saturating_add(duration.0)));
    }

    /// The source produced nothing for a frame slot.
    pub fn dropped_frame(&mut self, count: u64) {
        self.dropped = self.dropped.saturating_add(count);
    }

    /// A write or decode error that did not stop the recording.
    pub fn error(&mut self, detail: impl Into<String>) {
        self.errors = self.errors.saturating_add(1);
        self.push(Event::RecordingInterrupted, None, detail);
    }

    /// The source went away (cable pulled, device lost). Reported once until it returns.
    pub fn source_lost(&mut self, at: Option<Tick>) {
        if self.source_up {
            self.source_up = false;
            self.push(Event::SourceLost, at, "source lost");
        }
    }

    pub fn source_recovered(&mut self, at: Option<Tick>) {
        if !self.source_up {
            self.source_up = true;
            // The next frame will not follow the previous one: do not count that as a discontinuity.
            self.expected_next = None;
            self.push(Event::SourceRecovered, at, "source recovered");
        }
    }

    /// The target ran out of space. After this the recording is interrupted; reported once.
    pub fn storage_overrun(&mut self, free_bytes: u64) {
        if !self.overrun {
            self.overrun = true;
            self.push(Event::RecordingInterrupted, None, format!("storage overrun ({free_bytes} bytes free)"));
        }
    }

    /// Fold the counters into the recording's report: counts, and a `lost` note for every kind of
    /// problem seen (never silent).
    pub fn into_report(self, mut base: RecordReport) -> RecordReport {
        base.frames = self.frames;
        base.dropped = base.dropped.saturating_add(self.dropped);
        if self.dropped > 0 {
            base.lost.push(("frames".into(), format!("{} dropped frame(s)", self.dropped)));
        }
        if self.discontinuities > 0 {
            base.lost.push(("timecode".into(), format!("{} timestamp discontinuity(ies)", self.discontinuities)));
        }
        if self.errors > 0 {
            base.lost.push(("errors".into(), format!("{} recording error(s)", self.errors)));
        }
        let losses = self.incidents.iter().filter(|i| i.event == Event::SourceLost).count();
        if losses > 0 {
            base.lost.push(("source".into(), format!("source lost {losses} time(s)")));
        }
        if self.overrun {
            base.lost.push(("storage".into(), "storage overrun".into()));
        }
        base
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: Tick = Tick(1000);

    #[test]
    fn steady_stream_is_clean() {
        let mut m = Monitor::new(F);
        for i in 0..10 {
            m.frame(Tick(i * 1000), F);
        }
        assert_eq!(m.frames(), 10);
        assert!(m.incidents().is_empty());
        let r = m.into_report(RecordReport::default());
        assert!(r.lost.is_empty());
    }

    #[test]
    fn timestamp_jump_is_an_event_not_a_fix() {
        let mut m = Monitor::new(F);
        m.frame(Tick(0), F);
        m.frame(Tick(1000), F);
        m.frame(Tick(5000), F); // jump
        assert_eq!(m.discontinuities(), 1);
        assert_eq!(m.incidents().len(), 1);
        let r = m.into_report(RecordReport::default());
        assert!(r.lost.iter().any(|(k, _)| k == "timecode"));
    }

    #[test]
    fn source_loss_is_reported_once_and_resets_expectation() {
        let mut m = Monitor::new(F);
        m.frame(Tick(0), F);
        m.source_lost(Some(Tick(1000)));
        m.source_lost(Some(Tick(1500)));
        m.source_recovered(Some(Tick(9000)));
        m.frame(Tick(9000), F);
        assert_eq!(m.discontinuities(), 0);
        let events: Vec<Event> = m.incidents().iter().map(|i| i.event).collect();
        assert_eq!(events, vec![Event::SourceLost, Event::SourceRecovered]);
    }

    #[test]
    fn counters_saturate() {
        let mut m = Monitor::new(F);
        m.dropped_frame(u64::MAX);
        m.dropped_frame(5);
        assert_eq!(m.dropped(), u64::MAX);
        m.frame(Tick(i64::MAX), Tick(i64::MAX));
    }
}
