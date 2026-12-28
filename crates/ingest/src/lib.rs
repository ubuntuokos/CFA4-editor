//! `cfa4-ingest`: the backend-independent recording core (plan CFA4-TV-INGEST-RUNDOWN-001, IN-1).
//!
//! - [`contract`]: `RecordJob`, `Recorder`, `RecordReport` (CFA4-LIVE-STUDIO-001 annex X) plus the
//!   read-only [`ExtentView`].
//! - [`session`]: the recording state machine; every transition is checked and emits an [`Event`].
//! - [`events`]: ingest event names (Event Fabric proposal, plan 4.2).
//! - [`testsrc`]: a synthetic backend with fault injection, so the core runs without hardware.
//!
//! No backend code lives here (libobs, DeckLink attach through the [`Recorder`] trait). Time is
//! [`cfa4_time::Tick`]. Nothing here panics: every failure is an `Err`.

pub mod contract;
pub mod events;
pub mod growing;
pub mod integrity;
pub mod monitor;
pub mod recover;
pub mod session;
pub mod testsrc;

pub use contract::{ExtentView, RecordError, RecordHandle, RecordJob, RecordReport, Recorder, SharedExtent};
pub use events::Event;
pub use growing::{GrowingSource, guard};
pub use integrity::{Digest, DigestSource, HashingWriter, Verdict, verify_ranges};
pub use monitor::{Incident, Monitor};
pub use recover::{RecoverError, RecoveryReport, recover, recover_file};
pub use session::{Session, SessionError, State};
