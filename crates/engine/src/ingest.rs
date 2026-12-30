//! Ingest commands (`ingest.*`, plan CFA4-TV-INGEST-RUNDOWN-001, IN-1 and IN-3).
//!
//! - `ingest.start`, `ingest.stop`, `ingest.status`: run a recording session of the ingest core.
//! - `ingest.recover`, `ingest.quarantine`, `ingest.release`: what happens to an interrupted recording
//!   (`Recoverable`). Quarantine and release need a stated reason, which is kept with the recording.
//! - `ingest.verify` (IN-3) recomputes the BLAKE3 digest of a recorded file and compares it with the
//!   one the recorder computed while writing (`digestSource: "writer"`). Read-only: the file is never
//!   touched. It runs in the calling thread and reads the file in 1 MiB chunks through
//!   [`crate::Services::read_range`]; a GUI that verifies large files runs it in a background job.
//!
//! The only backend here is the synthetic one (`backend: "synthetic"`, with fault injection): the
//! libobs and DeckLink backends attach through the `Recorder` trait in IN-5 (other threads). The File
//! Services states (`recoverable`, `quarantined` in the catalogue) are IN-4 and wait for the File
//! Services owner; until then the state lives in the session only.

use serde_json::{Value, json};

use std::collections::BTreeMap;
use std::path::Path;

use cfa4_ingest::contract::Container;
use cfa4_ingest::testsrc::TestSource;
use cfa4_ingest::{Digest, DigestSource, RecordError, RecordJob, RecoverError, SessionError, State, Verdict, verify_ranges};
use cfa4_time::Tick;

use crate::commands::{CommandSpec, always, bad, bool_p, str_p, u64_p};
use crate::{EngineError, Result, Session};

/// Most recordings the session keeps (running and finished): the table stays bounded.
const MAX_RECORDINGS: usize = 64;
/// Most tracks a job may ask for.
const MAX_TRACKS: u64 = 256;

/// One recording of the session.
pub struct Recording {
    target: String,
    container: Container,
    inner: cfa4_ingest::Session<TestSource>,
    /// Reasons given for quarantine and release, in order: (event name, reason).
    notes: Vec<(&'static str, String)>,
}

/// The recordings of a session (memory only, never saved with the project).
#[derive(Default)]
pub struct IngestHub {
    next: u64,
    recordings: BTreeMap<u64, Recording>,
}

impl IngestHub {
    /// The extent of a recording, shared with the editor's reader (IN-2).
    pub fn extent(&self, id: u64) -> Option<cfa4_ingest::SharedExtent> {
        self.recordings.get(&id).map(|r| r.inner.extent_handle())
    }
    /// The recording id and the shared extent of the recording that writes `target`, if any.
    pub fn extent_of_target(&self, target: &str) -> Option<(u64, cfa4_ingest::SharedExtent)> {
        self.recordings.iter().rev().find(|(_, r)| r.target == target && r.inner.state() == State::Recording).map(|(id, r)| (*id, r.inner.extent_handle()))
    }
    /// The recorder reports that data up to `available` is durably on disk (the backend calls this).
    pub fn durable(&mut self, id: u64, available: Tick, frames: u64) -> std::result::Result<(), SessionError> {
        match self.recordings.get_mut(&id) {
            Some(r) => r.inner.durable(available, frames),
            None => Err(SessionError::Record(RecordError::UnknownHandle)),
        }
    }
    /// The source of a recording went away.
    pub fn source_lost(&mut self, id: u64) -> std::result::Result<(), SessionError> {
        match self.recordings.get_mut(&id) {
            Some(r) => r.inner.source_lost(),
            None => Err(SessionError::Record(RecordError::UnknownHandle)),
        }
    }
    /// The state of a recording.
    pub fn state(&self, id: u64) -> Option<State> {
        self.recordings.get(&id).map(|r| r.inner.state())
    }
}

fn id_p(cmd: &str, p: &Value) -> Result<u64> {
    u64_p(p, "id").ok_or_else(|| bad(cmd, "need `id` (from ingest.start)"))
}

fn reason_p<'a>(cmd: &str, p: &'a Value) -> Result<&'a str> {
    match str_p(p, "reason").map(str::trim) {
        Some(r) if !r.is_empty() => Ok(r),
        _ => Err(bad(cmd, "need `reason` (why; it is kept with the recording)")),
    }
}

fn rec<'a>(s: &'a mut Session, cmd: &str, id: u64) -> Result<&'a mut Recording> {
    s.ingest.recordings.get_mut(&id).ok_or_else(|| bad(cmd, format!("no recording with id {id}")))
}

fn refused(cmd: &str, e: SessionError) -> EngineError {
    match e {
        SessionError::IllegalTransition(from, to) => bad(cmd, format!("not possible in state {from:?} (would go to {to:?})")),
        SessionError::Record(e) => EngineError::Other(format!("{cmd}: {e}")),
    }
}

fn describe(id: u64, r: &Recording) -> Value {
    let e = r.inner.extent();
    let events: Vec<&str> = r.inner.log().iter().map(|(_, ev)| ev.name()).collect();
    let notes: Vec<Value> = r.notes.iter().map(|(ev, why)| json!({"event": ev, "reason": why})).collect();
    json!({
        "id": id,
        "target": r.target,
        "container": r.container,
        "backend": "synthetic",
        "state": r.inner.state(),
        "extent": {"availableTicks": e.available().0, "frames": e.frames()},
        "events": events,
        "notes": notes,
        "report": r.inner.report(),
    })
}

fn container_p(cmd: &str, p: &Value) -> Result<Container> {
    match str_p(p, "container") {
        None => Ok(Container::Mkv),
        Some(c) => match c.to_ascii_lowercase().as_str() {
            "mkv" => Ok(Container::Mkv),
            "mp4" => Ok(Container::Mp4),
            "fmp4" | "fragmentedmp4" => Ok(Container::FragmentedMp4),
            "mov" => Ok(Container::Mov),
            "mxf" => Ok(Container::Mxf),
            other => Err(bad(cmd, format!("unknown container {other:?} (mkv, mp4, fmp4, mov, mxf)"))),
        },
    }
}

fn start(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ingest.start";
    let target = str_p(p, "target").ok_or_else(|| bad(cmd, "need `target` (the staged file name to record to)"))?;
    let backend = str_p(p, "backend").unwrap_or("synthetic");
    if backend != "synthetic" {
        return Err(bad(cmd, format!("backend {backend:?} is not available: only `synthetic` (libobs and DeckLink attach in IN-5)")));
    }
    let container = container_p(cmd, p)?;
    let tracks = |key: &str, default: u64| -> Result<u32> {
        let n = u64_p(p, key).unwrap_or(default);
        if n > MAX_TRACKS { Err(bad(cmd, format!("`{key}` is at most {MAX_TRACKS}"))) } else { Ok(n as u32) }
    };
    let video_tracks = tracks("videoTracks", 1)?;
    let audio_tracks = tracks("audioTracks", 0)?;
    let start_timecode = p.get("startTimecodeTicks").and_then(Value::as_i64).map(Tick);
    if s.ingest.recordings.len() >= MAX_RECORDINGS {
        return Err(bad(cmd, format!("{MAX_RECORDINGS} recordings are kept in this session; finish or discard some first")));
    }
    let inject = p.get("inject").cloned().unwrap_or(Value::Null);
    let source = TestSource {
        frames: inject.get("frames").and_then(Value::as_u64).unwrap_or(0),
        dropped: inject.get("dropped").and_then(Value::as_u64).unwrap_or(0),
        fail_start: bool_p(&inject, "failStart").unwrap_or(false),
        fail_stop: bool_p(&inject, "failStop").unwrap_or(false),
        ..TestSource::default()
    };
    let job = RecordJob { target: target.to_owned(), container, video_tracks, audio_tracks, start_timecode };
    let mut inner = cfa4_ingest::Session::new(source);
    let result = inner.start(&job);
    if let Err(SessionError::Record(RecordError::InvalidJob(m))) = &result {
        return Err(bad(cmd, m.clone()));
    }
    s.ingest.next += 1;
    let id = s.ingest.next;
    let r = Recording { target: target.to_owned(), container, inner, notes: Vec::new() };
    let mut out = describe(id, &r);
    s.ingest.recordings.insert(id, r);
    if let Err(e) = result {
        out["ok"] = json!(false);
        out["error"] = json!(e.to_string());
    } else {
        out["ok"] = json!(true);
        // IN-2b: the file the recorder writes is read through its durable extent from now on, so a clip
        // that imports it sees the growing file and never the unfinished tail.
        if let Some(extent) = s.ingest.extent(id) {
            out["growing"] = growing_note(s.follow_growing(target, extent));
        }
    }
    Ok(out)
}

/// The outcome of (un)registering a growing file, for the command's reply: a look that fails never fails
/// the recording command.
fn growing_note(look: Result<Value>) -> Value {
    match look {
        Ok(v) => v,
        Err(e) => json!({"error": e.to_string()}),
    }
}

fn stop(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ingest.stop";
    let id = id_p(cmd, p)?;
    let r = rec(s, cmd, id)?;
    let target = r.target.clone();
    let failed = match r.inner.stop() {
        Ok(()) => None,
        Err(SessionError::IllegalTransition(from, to)) => return Err(refused(cmd, SessionError::IllegalTransition(from, to))),
        // The backend failed while closing: the recording is kept as `Recoverable`.
        Err(e) => Some(e.to_string()),
    };
    let mut out = describe(id, r);
    match failed {
        None => out["ok"] = json!(true),
        Some(e) => {
            out["ok"] = json!(false);
            out["error"] = json!(e);
        }
    }
    // IN-2b: nothing writes the file any more, so it is read again as the plain, final file.
    out["growing"] = growing_note(s.finish_growing(&target));
    Ok(out)
}

fn status(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ingest.status";
    if p.get("id").is_some() {
        let id = id_p(cmd, p)?;
        let r = rec(s, cmd, id)?;
        return Ok(describe(id, r));
    }
    let all: Vec<Value> = s.ingest.recordings.iter().map(|(id, r)| describe(*id, r)).collect();
    Ok(json!({"recordings": all}))
}

fn recover(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ingest.recover";
    let id = id_p(cmd, p)?;
    let r = rec(s, cmd, id)?;
    if r.inner.state() != State::Recoverable {
        return Err(bad(cmd, format!("only a recoverable recording can be recovered (this one is {:?})", r.inner.state())));
    }
    // With `input` and `output` the file is really repaired into a NEW file (the input is only read).
    // Without them nothing is on disk: only allowed for the synthetic backend, which writes no file.
    let report = match (str_p(p, "input"), str_p(p, "output")) {
        (Some(input), Some(output)) => match cfa4_ingest::recover_file(Path::new(input), Path::new(output)) {
            Ok(rep) => Some(rep),
            Err(e @ (RecoverError::Unrecoverable(_) | RecoverError::Io(_))) => {
                let mut out = describe(id, r);
                out["ok"] = json!(false);
                out["error"] = json!(e.to_string());
                return Ok(out);
            }
            Err(e) => return Err(bad(cmd, e.to_string())),
        },
        (None, None) => None,
        _ => return Err(bad(cmd, "give both `input` and `output`, or neither (synthetic backend)")),
    };
    r.inner.recovered().map_err(|e| refused(cmd, e))?;
    let mut out = describe(id, r);
    out["ok"] = json!(true);
    out["recovery"] = json!(report);
    Ok(out)
}

fn quarantine(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ingest.quarantine";
    let id = id_p(cmd, p)?;
    let reason = reason_p(cmd, p)?.to_owned();
    let r = rec(s, cmd, id)?;
    r.inner.quarantine().map_err(|e| refused(cmd, e))?;
    r.notes.push(("ingest.media.quarantined", reason));
    let mut out = describe(id, r);
    out["ok"] = json!(true);
    Ok(out)
}

fn release(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ingest.release";
    let id = id_p(cmd, p)?;
    let reason = reason_p(cmd, p)?.to_owned();
    let r = rec(s, cmd, id)?;
    r.inner.release().map_err(|e| refused(cmd, e))?;
    r.notes.push(("ingest.media.released", reason));
    let mut out = describe(id, r);
    out["ok"] = json!(true);
    Ok(out)
}

fn verify(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ingest.verify";
    let path = str_p(p, "path").ok_or_else(|| bad(cmd, "need `path` (the recorded file)"))?;
    let d = p.get("digest").ok_or_else(|| bad(cmd, "need `digest` ({\"hex\":..., \"bytes\":...})"))?;
    let hex = str_p(d, "hex").ok_or_else(|| bad(cmd, "`digest.hex` is required"))?;
    let bytes = u64_p(d, "bytes").ok_or_else(|| bad(cmd, "`digest.bytes` is required"))?;
    if let Some(a) = str_p(d, "algorithm")
        && !a.eq_ignore_ascii_case("blake3")
    {
        return Err(bad(cmd, format!("digest algorithm {a:?} is not supported (blake3 only)")));
    }
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad(cmd, "`digest.hex` must be 64 hex digits"));
    }
    let expected = Digest { algorithm: "blake3".into(), hex: hex.to_ascii_lowercase(), bytes, source: DigestSource::Writer };
    let size = s.services.file_size(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    let services = s.services.clone();
    let (verdict, actual) =
        verify_ranges(size, |off, len| services.read_range(path, off, len), &expected).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    let (name, ok) = match &verdict {
        Verdict::Match => ("match", true),
        Verdict::Mismatch => ("mismatch", false),
        Verdict::LengthDiffers { .. } => ("lengthDiffers", false),
    };
    Ok(json!({"path": path, "ok": ok, "verdict": name, "verdictDetail": verdict, "expected": expected, "actual": actual}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        spec(
            "ingest.start",
            "Start Recording",
            r#"{"target":str,"container":("mkv"|"mp4"|"fmp4"|"mov"|"mxf")?,"videoTracks":u32?,"audioTracks":u32?,"startTimecodeTicks":i64?,"backend":"synthetic"?,"inject":{"frames":u64?,"dropped":u64?,"failStart":bool?,"failStop":bool?}?}"#,
            start,
            true,
        ),
        spec("ingest.stop", "Stop Recording", r#"{"id":u64}"#, stop, true),
        spec("ingest.status", "Recording Status", r#"{"id":u64?}"#, status, false),
        spec("ingest.recover", "Recover Recording", r#"{"id":u64,"input":str?,"output":str?}"#, recover, true),
        spec("ingest.quarantine", "Quarantine Recording", r#"{"id":u64,"reason":str}"#, quarantine, true),
        spec("ingest.release", "Release Recording From Quarantine", r#"{"id":u64,"reason":str}"#, release, true),
        spec("ingest.verify", "Verify Recording Integrity", r#"{"path":str,"digest":{"hex":str,"bytes":u64,"algorithm":"blake3"?}}"#, verify, false),
    ]
}
