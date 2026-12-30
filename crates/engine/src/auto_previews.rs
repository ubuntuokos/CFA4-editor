//! Automatic background preview rendering (CFA4-CINELERRA-GG-ADAPTATION-001 CG4): when the setting
//! is on and nothing has happened for a while, the red segments of the active sequence's render bar
//! are rendered in short parts, nearest to the playhead first. Any activity (an edit, playback, a
//! shown frame, another job) cancels the running part at once; a cancelled part leaves no file.
//!
//! The files made this way are listed in `auto-previews.txt` in the preview folder; their total
//! size is held under Settings ▸ Timeline's limit. Previews the user rendered are never touched.
use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::Duration;

use cfa4_render::preview::Segment;
use cfa4_time::{TICKS_PER_SECOND, Tick};
use web_time::Instant;

use crate::previews::{BarState, Todo, gaps, launch};
use crate::{Event, Session};

const MANIFEST: &str = "auto-previews.txt";
const MAX_MANIFEST_BYTES: u64 = 4 << 20;
/// One background part: short, so that an interruption loses little.
const PART_SECONDS: i64 = 4;
const LABEL: &str = "Rendering automatic previews";

/// The state of the automatic renderer in one session.
pub struct AutoPreviews {
    /// Set by a host that reports playback and shown frames with [`Session::note_activity`];
    /// without it nothing is ever rendered on its own.
    pub host: bool,
    last_activity: Instant,
    /// The running job and the segment it renders.
    job: Option<(u64, String)>,
    cancelled_by_us: bool,
    /// The user cancelled a background job: wait for the next activity before starting again.
    held: bool,
    /// Segments whose render failed: not tried again in this session.
    failed: HashSet<String>,
    capped: bool,
}

impl Default for AutoPreviews {
    fn default() -> Self {
        Self { host: false, last_activity: Instant::now(), job: None, cancelled_by_us: false, held: false, failed: HashSet::new(), capped: false }
    }
}

impl AutoPreviews {
    /// The running automatic job, if any.
    pub fn job(&self) -> Option<u64> {
        self.job.as_ref().map(|j| j.0)
    }
}

/// Something is going on: stop rendering and start the idle time again.
pub(crate) fn note_activity(s: &mut Session) {
    s.auto_previews.last_activity = Instant::now();
    s.auto_previews.held = false;
    cancel(s);
}

fn cancel(s: &mut Session) {
    let Some(id) = s.auto_previews.job() else { return };
    if let Some(j) = s.jobs.iter().find(|j| j.id == id) {
        s.auto_previews.cancelled_by_us = true;
        j.progress.cancel.store(true, Ordering::Relaxed);
    }
}

/// Settle a finished part. `true` while one is still running or waiting.
fn settle(s: &mut Session) -> bool {
    let Some((id, hash)) = s.auto_previews.job.clone() else { return false };
    let result = s.jobs.iter().find(|j| j.id == id).map(|j| j.result.lock().unwrap_or_else(|e| e.into_inner()).clone());
    match result {
        Some(None) => return true,
        Some(Some(Err(e))) if e == "cancelled" => {
            if !s.auto_previews.cancelled_by_us {
                s.auto_previews.held = true;
            }
        }
        Some(Some(Err(_))) => {
            s.auto_previews.failed.insert(hash);
        }
        Some(Some(Ok(_))) | None => {}
    }
    s.auto_previews.job = None;
    s.auto_previews.cancelled_by_us = false;
    false
}

/// Anything else that uses the machine.
fn busy(s: &Session) -> bool {
    s.export_queue.is_active() || s.trim_play.active() || s.background.waiting() > 0 || s.jobs.iter().any(|j| !j.progress.finished.load(Ordering::Relaxed))
}

/// Called with the other per-frame work ([`Session::poll_persistence`]).
pub(crate) fn poll(s: &mut Session) {
    let running = settle(s);
    if !s.auto_previews.host || !s.prefs.timeline.auto_render_previews {
        cancel(s);
        return;
    }
    if running {
        // another job came along: give way to it
        let own = s.auto_previews.job();
        if s.export_queue.is_active() || s.jobs.iter().any(|j| Some(j.id) != own && !j.progress.finished.load(Ordering::Relaxed)) {
            note_activity(s);
        }
        return;
    }
    if busy(s) {
        s.auto_previews.last_activity = Instant::now();
        return;
    }
    let idle = Duration::from_secs(u64::from(s.prefs.timeline.auto_render_idle_seconds.max(1)));
    if s.auto_previews.held || s.auto_previews.last_activity.elapsed() < idle {
        return;
    }
    start(s);
}

/// The distance in ticks from the playhead to a segment.
fn distance(g: &Segment, at: Tick) -> i64 {
    if at < g.start {
        g.start.0.saturating_sub(at.0)
    } else if at >= g.end {
        at.0.saturating_sub(g.end.0).saturating_add(1)
    } else {
        0
    }
}

fn start(s: &mut Session) {
    let Some(seq) = s.state.active_sequence else { return };
    let Some(rate) = s.project.sequence(seq).map(|q| q.settings.frame_rate) else { return };
    let Some(dir) = s.previews.dir() else { return };
    let store = s.previews.clone();
    let at = s.playhead();
    let segs = store.segments(&s.project, seq);
    let next = segs
        .iter()
        .filter(|g| store.state_of(g) == BarState::Red && !s.auto_previews.failed.contains(&g.hash))
        .filter_map(|g| gaps(&store.coverage(g), 0, g.frames.max(0)).first().map(|&gap| (g, gap)))
        .min_by_key(|(g, _)| distance(g, at));
    let Some((seg, (off, end))) = next else { return };
    let cap = u64::from(s.prefs.timeline.auto_render_cap_gb.max(1)).saturating_mul(1_000_000_000);
    if used_bytes(&dir) >= cap {
        if !s.auto_previews.capped {
            s.auto_previews.capped = true;
            let message = "Automatic preview rendering stopped: its disk limit is reached (Settings ▸ Timeline)".to_string();
            s.log.push(crate::panels::Level::Warning, "sequence.autoRender", message.clone());
            s.events.push(Event::Toast { message, error: false });
        }
        return;
    }
    s.auto_previews.capped = false;
    let part = rate.frame_at(Tick(PART_SECONDS.saturating_mul(TICKS_PER_SECOND))).max(1);
    let hash = seg.hash.clone();
    let todo = Todo { seg: seg.clone(), off, len: end.saturating_sub(off).min(part) };
    // listed before it exists, so that the size limit counts it whatever happens next
    if record(&dir, &todo.file_name()).is_err() {
        s.auto_previews.failed.insert(hash);
        return;
    }
    match launch(s, seq, rate, dir, vec![todo], LABEL.into(), false, true) {
        Ok((id, _)) => s.auto_previews.job = Some((id, hash)),
        Err(e) => {
            s.log.push(crate::panels::Level::Warning, "sequence.autoRender", e.to_string());
            s.auto_previews.failed.insert(hash);
        }
    }
}

/// The names listed in the folder's manifest. Read as hostile input: bounded, and only plain
/// preview file names count.
fn listed(dir: &Path) -> HashSet<String> {
    let mut text = String::new();
    if let Ok(file) = std::fs::File::open(dir.join(MANIFEST)) {
        let _ = file.take(MAX_MANIFEST_BYTES).read_to_string(&mut text);
    }
    text.lines().filter(|n| n.ends_with(".mov") && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')).map(str::to_string).collect()
}

/// Size of the listed files that are there.
fn used_bytes(dir: &Path) -> u64 {
    listed(dir).iter().filter_map(|n| std::fs::metadata(dir.join(n)).ok()).map(|m| m.len()).fold(0, u64::saturating_add)
}

fn record(dir: &Path, name: &str) -> std::io::Result<()> {
    if listed(dir).contains(name) {
        return Ok(());
    }
    std::fs::create_dir_all(dir)?;
    let mut file = std::fs::File::options().create(true).append(true).open(dir.join(MANIFEST))?;
    writeln!(file, "{name}")
}

/// The preview files moved from `from` to `to` (first save of a project): so does the list.
pub(crate) fn move_manifest(from: &Path, to: &Path) {
    for name in listed(from) {
        let _ = record(to, &name);
    }
    let _ = std::fs::remove_file(from.join(MANIFEST));
}
