//! Recording session state machine:
//! `Idle → Starting → Recording → Stopping → Finalized`, and the failure branch
//! `Recording → Interrupted → Recoverable → (Recovered | Quarantined)`.

use crate::contract::{ExtentView, RecordError, RecordHandle, RecordJob, RecordReport, Recorder, SharedExtent};
use crate::events::Event;
use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum State {
    Idle,
    Starting,
    Recording,
    Stopping,
    Finalized,
    Interrupted,
    Recoverable,
    Recovered,
    Quarantined,
}

impl State {
    /// The only legal transitions; everything else is refused.
    pub fn can_go(self, to: State) -> bool {
        use State::*;
        matches!(
            (self, to),
            (Idle, Starting)
                | (Starting, Recording)
                | (Starting, Interrupted)
                | (Recording, Stopping)
                | (Recording, Interrupted)
                | (Stopping, Finalized)
                | (Stopping, Interrupted)
                | (Interrupted, Recoverable)
                | (Recoverable, Recovered)
                | (Recoverable, Quarantined)
                | (Quarantined, Recoverable)
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum SessionError {
    #[error("illegal transition {0:?} -> {1:?}")]
    IllegalTransition(State, State),
    #[error(transparent)]
    Record(#[from] RecordError),
}

pub struct Session<R: Recorder> {
    recorder: R,
    state: State,
    handle: Option<RecordHandle>,
    extent: SharedExtent,
    log: Vec<(State, Event)>,
    report: Option<RecordReport>,
}

impl<R: Recorder> Session<R> {
    pub fn new(recorder: R) -> Self {
        Session { recorder, state: State::Idle, handle: None, extent: SharedExtent::new(), log: Vec::new(), report: None }
    }
    pub fn state(&self) -> State {
        self.state
    }
    pub fn extent(&self) -> ExtentView {
        self.extent.view()
    }
    /// The shared boundary the editor's reader holds ([`crate::GrowingSource`]).
    pub fn extent_handle(&self) -> SharedExtent {
        self.extent.clone()
    }
    /// Every state entered, with the event it emitted, in order.
    pub fn log(&self) -> &[(State, Event)] {
        &self.log
    }
    pub fn report(&self) -> Option<&RecordReport> {
        self.report.as_ref()
    }
    pub fn recorder_mut(&mut self) -> &mut R {
        &mut self.recorder
    }

    fn go(&mut self, to: State, ev: Event) -> Result<(), SessionError> {
        if !self.state.can_go(to) {
            return Err(SessionError::IllegalTransition(self.state, to));
        }
        self.state = to;
        self.log.push((to, ev));
        Ok(())
    }

    pub fn start(&mut self, job: &RecordJob) -> Result<(), SessionError> {
        self.go(State::Starting, Event::RecordingStarted)?;
        match self.recorder.start(job) {
            Ok(h) => {
                self.handle = Some(h);
                self.go(State::Recording, Event::RecordingStarted)
            }
            Err(e) => {
                self.go(State::Interrupted, Event::RecordingInterrupted)?;
                Err(e.into())
            }
        }
    }

    /// The recorder reports that data up to `available` is durably on disk.
    pub fn durable(&mut self, available: Tick, frames: u64) -> Result<(), SessionError> {
        if self.state != State::Recording {
            return Err(SessionError::IllegalTransition(self.state, State::Recording));
        }
        self.extent.publish(available, frames);
        self.log.push((State::Recording, Event::GrowingMediaUpdated));
        Ok(())
    }

    pub fn source_lost(&mut self) -> Result<(), SessionError> {
        self.log.push((self.state, Event::SourceLost));
        self.go(State::Interrupted, Event::RecordingInterrupted)?;
        self.go(State::Recoverable, Event::RecordingInterrupted)
    }

    pub fn stop(&mut self) -> Result<(), SessionError> {
        self.go(State::Stopping, Event::RecordingStopped)?;
        let h = self.handle.ok_or(RecordError::UnknownHandle);
        let res = h.and_then(|h| self.recorder.stop(h));
        match res {
            Ok(rep) => {
                self.report = Some(rep);
                self.go(State::Finalized, Event::MediaFinalized)
            }
            Err(e) => {
                self.go(State::Interrupted, Event::RecordingInterrupted)?;
                self.go(State::Recoverable, Event::RecordingInterrupted)?;
                Err(e.into())
            }
        }
    }

    pub fn recovered(&mut self) -> Result<(), SessionError> {
        self.go(State::Recovered, Event::MediaIntegrityChecked)
    }

    pub fn quarantine(&mut self) -> Result<(), SessionError> {
        self.go(State::Quarantined, Event::MediaQuarantined)
    }

    /// Take the media out of quarantine. It becomes [`State::Recoverable`] again (not usable yet):
    /// the caller decides what to do next. The command that calls this requires a reason.
    pub fn release(&mut self) -> Result<(), SessionError> {
        self.go(State::Recoverable, Event::MediaReleased)
    }
}
