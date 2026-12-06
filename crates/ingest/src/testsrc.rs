//! Synthetic recorder with fault injection: runs the ingest core without hardware.

use crate::contract::{RecordError, RecordHandle, RecordJob, RecordReport, Recorder};
use cfa4_time::Tick;

#[derive(Clone, Debug, Default)]
pub struct TestSource {
    pub frames: u64,
    pub dropped: u64,
    pub fail_start: bool,
    pub fail_stop: bool,
    pub markers: Vec<(Tick, String)>,
    pub running: Option<RecordHandle>,
}

impl Recorder for TestSource {
    fn start(&mut self, job: &RecordJob) -> Result<RecordHandle, RecordError> {
        if job.target.is_empty() || job.video_tracks == 0 {
            return Err(RecordError::InvalidJob("empty target or no video track".into()));
        }
        if self.fail_start {
            return Err(RecordError::Backend("injected start failure".into()));
        }
        let h = RecordHandle(1);
        self.running = Some(h);
        Ok(h)
    }
    fn marker(&mut self, h: RecordHandle, at: Tick, label: &str) -> Result<(), RecordError> {
        if self.running != Some(h) {
            return Err(RecordError::UnknownHandle);
        }
        self.markers.push((at, label.to_string()));
        Ok(())
    }
    fn stop(&mut self, h: RecordHandle) -> Result<RecordReport, RecordError> {
        if self.running != Some(h) {
            return Err(RecordError::UnknownHandle);
        }
        if self.fail_stop {
            return Err(RecordError::SourceLost);
        }
        self.running = None;
        Ok(RecordReport { frames: self.frames, dropped: self.dropped, ..RecordReport::default() })
    }
}
