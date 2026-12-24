use cfa4_ingest::contract::Container;
use cfa4_ingest::testsrc::TestSource;
use cfa4_ingest::*;
use cfa4_time::Tick;

fn job() -> RecordJob {
    RecordJob { target: "a.mkv".into(), container: Container::Mkv, video_tracks: 1, audio_tracks: 2, start_timecode: None }
}

#[test]
fn happy_path_finalizes() {
    let mut s = Session::new(TestSource { frames: 50, ..Default::default() });
    s.start(&job()).unwrap();
    s.durable(Tick(100), 10).unwrap();
    s.stop().unwrap();
    assert_eq!(s.state(), State::Finalized);
    assert_eq!(s.report().unwrap().frames, 50);
    assert_eq!(s.log().last().unwrap().1, Event::MediaFinalized);
}

#[test]
fn extent_is_monotonic_and_guards_reads() {
    let mut s = Session::new(TestSource::default());
    s.start(&job()).unwrap();
    s.durable(Tick(100), 10).unwrap();
    s.durable(Tick(40), 4).unwrap();
    let e = s.extent();
    assert_eq!(e.available(), Tick(100));
    assert!(e.covers(Tick(99)));
    assert!(!e.covers(Tick(100)));
    assert!(!e.covers(Tick(-1)));
}

#[test]
fn illegal_transitions_refused() {
    let mut s = Session::new(TestSource::default());
    assert!(matches!(s.stop(), Err(SessionError::IllegalTransition(State::Idle, State::Stopping))));
    assert!(s.recovered().is_err());
    assert!(s.durable(Tick(1), 1).is_err());
    s.start(&job()).unwrap();
    assert!(s.start(&job()).is_err());
}

#[test]
fn start_failure_interrupts_and_invalid_job_is_error() {
    let mut s = Session::new(TestSource { fail_start: true, ..Default::default() });
    assert!(s.start(&job()).is_err());
    assert_eq!(s.state(), State::Interrupted);
    let mut bad = job();
    bad.video_tracks = 0;
    let mut s2 = Session::new(TestSource::default());
    assert!(s2.start(&bad).is_err());
}

#[test]
fn source_loss_then_recover_or_quarantine() {
    let mut s = Session::new(TestSource::default());
    s.start(&job()).unwrap();
    s.source_lost().unwrap();
    assert_eq!(s.state(), State::Recoverable);
    s.quarantine().unwrap();
    assert_eq!(s.state(), State::Quarantined);
    assert!(s.recovered().is_err());
    s.release().unwrap();
    assert_eq!(s.state(), State::Recoverable);
    assert_eq!(s.log().last().unwrap().1, Event::MediaReleased);
    assert!(s.release().is_err(), "only a quarantined recording can be released");
    s.quarantine().unwrap();

    let mut s = Session::new(TestSource::default());
    s.start(&job()).unwrap();
    s.source_lost().unwrap();
    s.recovered().unwrap();
    assert_eq!(s.state(), State::Recovered);
}

#[test]
fn stop_failure_goes_recoverable() {
    let mut s = Session::new(TestSource { fail_stop: true, ..Default::default() });
    s.start(&job()).unwrap();
    assert!(s.stop().is_err());
    assert_eq!(s.state(), State::Recoverable);
}
