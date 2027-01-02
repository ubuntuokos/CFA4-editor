//! Automatic multi-camera switching (`multicam.autoSwitch`): the camera follows whoever speaks.
//!
//! Who speaks is read either from separate microphones (each audio track of the multi-camera
//! source sequence that has a microphone, judged against its own noise floor in 100 ms steps) or
//! from the speaker labels of the transcript. [`plan`] turns that into a cut list, and the command
//! razors the multi-camera video clip there and sets the camera angles. Audio is left alone.
//! Listening to the microphones of a long clip can run as a cancellable job (`background: true`);
//! `{job}` then previews or applies what it heard.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

use cfa4_audio_dsp::sync::mixdown;
use cfa4_edit as edit;
use cfa4_project::{ClipId, Sequence, TrackItem};
use cfa4_render::SourceProvider;
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, bool_p, clips_p, f64_p, str_p, u64_p, with_links};
use crate::multicam::{angle_p, has_multicam_selection};
use crate::{EngineError, Result, Session};

const CMD: &str = "multicam.autoSwitch";
/// Length of one judgement.
const STEP: Tick = Tick(TICKS_PER_SECOND / 10);
/// Longest clip analysed (bounds the memory of the judgements).
const MAX_STEPS: i64 = 6 * 3600 * 10;
const RATE: u32 = 16_000;
/// Seconds of microphone audio decoded per read.
const CHUNK_SECONDS: i64 = 10;
/// A microphone is in use this far above its noise floor …
const ABOVE_FLOOR_DB: f32 = 12.0;
/// … and never below this level.
const GATE_DB: f32 = -55.0;
/// Highest level taken as a noise floor (a microphone speaking nearly all the time).
const MAX_FLOOR_DB: f32 = -35.0;
/// Two microphones this close above their floors are two people speaking at once.
const OVERLAP_DB: f32 = 6.0;
/// A shorter utterance (or overlap) does not move the camera.
const INTERJECTION_STEPS: usize = 10;
/// A silence at least this long goes to the wide camera.
const LONG_SILENCE_STEPS: usize = 20;
/// Most microphones or speakers.
const MAX_VOICES: usize = 16;

/// Who is heard during one step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    Silence,
    /// The camera of the one who speaks.
    One(u32),
    Several,
}

/// Cut rules, in steps.
#[derive(Clone, Copy, Debug)]
pub struct Rules {
    pub min_shot: usize,
    pub pre_roll: usize,
    pub wide: Option<u32>,
}

/// The camera at the start and the cuts `(step, camera)` for what was heard. `None` when nobody
/// speaks long enough to decide anything.
pub fn plan(heard: &[Heard], rules: Rules) -> Option<(u32, Vec<(usize, u32)>)> {
    // wanted changes: (first step of the run, step after it, camera)
    let mut wanted: Vec<(usize, usize, u32)> = Vec::new();
    let mut start = 0;
    let mut spoken = false;
    for i in 1..=heard.len() {
        if i < heard.len() && heard.get(i) == heard.get(start) {
            continue;
        }
        let len = i - start;
        let camera = match heard.get(start) {
            Some(Heard::One(c)) if len >= INTERJECTION_STEPS => {
                spoken = true;
                Some(*c)
            }
            Some(Heard::Several) if len >= INTERJECTION_STEPS => rules.wide,
            Some(Heard::Silence) if len >= LONG_SILENCE_STEPS => rules.wide,
            _ => None,
        };
        if let Some(c) = camera {
            wanted.push((start, i, c));
        }
        start = i;
    }
    if !spoken {
        return None;
    }
    let first = wanted.first()?.2;
    let (mut current, mut cuts) = (first, Vec::<(usize, u32)>::new());
    for (from, to, camera) in wanted {
        if camera == current {
            continue;
        }
        let at = from.saturating_sub(rules.pre_roll);
        let earliest = cuts.last().map_or(rules.min_shot, |c| c.0.saturating_add(rules.min_shot));
        let at = at.max(earliest);
        // postponed past the point where it would still be worth showing, or a last shot too short
        if at.saturating_add(INTERJECTION_STEPS) > to || heard.len().saturating_sub(at) < rules.min_shot {
            continue;
        }
        cuts.push((at, camera));
        current = camera;
    }
    Some((first, cuts))
}

/// What listening to one microphone needs, so it can run on a thread that has no session.
struct Mic {
    track: usize,
    camera: u32,
    /// The playable audio clips of its track in the source sequence.
    items: Vec<TrackItem>,
}

fn mic(source: &Sequence, track: usize, camera: u32, clip: &TrackItem) -> Result<Mic> {
    let t = source.audio_tracks.get(track).ok_or_else(|| bad(CMD, format!("the source sequence has no audio track {}", track.saturating_add(1))))?;
    let (lo, hi) = (clip.source_in, clip.source_out());
    let items =
        t.items.iter().filter(|i| i.enabled && !i.reverse && i.frame_hold.is_none() && i.end() > lo && i.start < hi).map(|i| TrackItem::clone(i)).collect();
    Ok(Mic { track, camera, items })
}

/// Levels (dB) of one microphone, one per step of `clip`. Read in pieces; `cancel` is looked at
/// between them and `done` counts the steps read.
fn levels(provider: &dyn SourceProvider, mic: &Mic, clip: &TrackItem, steps: usize, cancel: &AtomicBool, done: &AtomicU64) -> Result<Vec<f32>> {
    let mut energy = vec![0.0f64; steps];
    let mut count = vec![0u32; steps];
    let rate = i64::from(RATE);
    // a sample at media second m of a source item sits at source time start + (m − source_in) / speed,
    // and at timeline step ((source time − clip.source_in) / clip.speed) / STEP
    let clip_speed = clip.speed.abs().max(1e-9);
    let (lo, hi) = (clip.source_in, clip.source_out());
    for item in &mic.items {
        let speed = item.speed.abs().max(1e-9);
        let from = item.start.max(lo);
        let to = item.end().min(hi);
        let first = (item.source_in + Tick(((from - item.start).0 as f64 * speed) as i64)).to_units_floor(rate);
        let last = (item.source_in + Tick(((to - item.start).0 as f64 * speed) as i64)).to_units_floor(rate);
        let media = provider.source(item.item).ok_or_else(|| EngineError::Other(format!("the media of audio track {} is offline", mic.track + 1)))?;
        if !media.info().has_audio() {
            continue;
        }
        let base = (from - lo).0 as f64 / TICKS_PER_SECOND as f64;
        let mut pos = first;
        while pos < last {
            if cancel.load(Ordering::Relaxed) {
                return Err(EngineError::Other("cancelled".into()));
            }
            let n = (last - pos).min(CHUNK_SECONDS * rate);
            let buf = media
                .audio(pos, usize::try_from(n).unwrap_or(0), RATE)
                .map_err(|e| EngineError::Other(format!("cannot read the audio of track {}: {e}", mic.track + 1)))?;
            let chans: Vec<&[f32]> = buf.channels.iter().map(|c| c.as_slice()).collect();
            let mono = mixdown(&chans);
            if mono.is_empty() {
                break;
            }
            for (i, v) in mono.iter().enumerate() {
                let seconds = base + (pos - first + i as i64) as f64 / rate as f64 / speed;
                let step = (seconds / clip_speed * 10.0) as usize;
                if let (Some(e), Some(c)) = (energy.get_mut(step), count.get_mut(step)) {
                    *e += f64::from(*v) * f64::from(*v);
                    *c = c.saturating_add(1);
                }
            }
            pos += mono.len() as i64;
            done.fetch_add((mono.len() as u64 * 10) / u64::from(RATE), Ordering::Relaxed);
        }
    }
    Ok(energy.iter().zip(&count).map(|(e, c)| if *c == 0 { -120.0 } else { (10.0 * (e / f64::from(*c)).max(1e-12).log10()) as f32 }).collect())
}

fn listen(provider: &dyn SourceProvider, mics: &[Mic], clip: &TrackItem, steps: usize, cancel: &AtomicBool, done: &AtomicU64) -> Result<Vec<Heard>> {
    let read = mics.iter().map(|m| Ok((levels(provider, m, clip, steps, cancel, done)?, m.camera))).collect::<Result<Vec<_>>>()?;
    Ok(heard_by_microphones(&read, steps))
}

/// Finished background analyses, by job id, until they are applied (only the latest few are kept).
fn mailbox() -> &'static Mutex<BTreeMap<u64, (TrackItem, Vec<Heard>)>> {
    static M: OnceLock<Mutex<BTreeMap<u64, (TrackItem, Vec<Heard>)>>> = OnceLock::new();
    M.get_or_init(Default::default)
}

/// Listen to the microphones as a job (`jobs.list` shows it, `jobs.cancel` stops it).
fn start_job(s: &mut Session, mics: Vec<Mic>, clip: TrackItem, steps: usize) -> Result<Value> {
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0).saturating_add(1);
    let job = crate::Job { id, label: "Automatic Multi-Camera Switching".into(), progress: Default::default(), result: Default::default() };
    job.progress.total.store((steps.saturating_mul(mics.len()) as u64).max(1), Ordering::Relaxed);
    let (prog, res) = (job.progress.clone(), job.result.clone());
    let provider = s.media.full_res_provider(s.project.clone(), s.services.clone());
    let work = move || {
        let t0 = web_time::Instant::now();
        let outcome = listen(&provider, &mics, &clip, steps, &prog.cancel, &prog.done).map_err(|e| e.to_string()).map(|heard| {
            let mut m = mailbox().lock().unwrap_or_else(PoisonError::into_inner);
            m.insert(id, (clip, heard));
            while m.len() > 4 {
                m.pop_first();
            }
            cfa4_export::Report {
                path: format!("multicam-analysis:{id}"),
                frames: steps as u64,
                seconds: t0.elapsed().as_secs_f64(),
                bytes: 0,
                render_fps: 0.0,
                extra_files: Vec::new(),
            }
        });
        if let Err(e) = &outcome {
            *prog.status.lock().unwrap_or_else(PoisonError::into_inner) = e.clone();
            *prog.error.lock().unwrap_or_else(PoisonError::into_inner) = Some(e.clone());
        }
        prog.finished.store(true, Ordering::Relaxed);
        *res.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
    };
    let work = crate::export_tools::guard_job(job.progress.clone(), job.result.clone(), work);
    s.jobs.push(job);
    crate::background::start(s, id, crate::background::Need::background(512, 1), "cfa4-autoswitch", work)?;
    Ok(json!({"job": id}))
}

/// What a finished job heard, for the same clip.
fn job_result(s: &Session, id: u64, clip: &TrackItem) -> Result<Vec<Heard>> {
    let state = s.jobs.iter().find(|j| j.id == id).map(|j| j.result.lock().unwrap_or_else(PoisonError::into_inner).clone());
    match state {
        None => return Err(bad(CMD, "no such job")),
        Some(None) => return Err(bad(CMD, "the analysis is still running")),
        Some(Some(Err(e))) => return Err(bad(CMD, e)),
        Some(Some(Ok(_))) => {}
    }
    let m = mailbox().lock().unwrap_or_else(PoisonError::into_inner);
    let (of, heard) = m.get(&id).ok_or_else(|| bad(CMD, "the result is no longer available; analyse again"))?;
    let same = of.id == clip.id && of.item == clip.item && of.source_in == clip.source_in && of.duration == clip.duration && of.speed == clip.speed;
    if !same {
        return Err(bad(CMD, "the clip has changed since the analysis; analyse again"));
    }
    Ok(heard.clone())
}

/// What the microphones `(levels, camera)` hear.
pub fn heard_by_microphones(mics: &[(Vec<f32>, u32)], steps: usize) -> Vec<Heard> {
    let floors: Vec<f32> = mics
        .iter()
        .map(|(l, _)| {
            let mut sorted = l.clone();
            sorted.sort_by(f32::total_cmp);
            sorted.get(sorted.len() / 10).copied().unwrap_or(-120.0).min(MAX_FLOOR_DB)
        })
        .collect();
    (0..steps)
        .map(|i| {
            let mut active: Vec<(f32, u32)> = mics
                .iter()
                .zip(&floors)
                .filter_map(|((l, camera), floor)| {
                    let v = l.get(i).copied().unwrap_or(-120.0);
                    (v > (floor + ABOVE_FLOOR_DB).max(GATE_DB)).then_some((v - floor, *camera))
                })
                .collect();
            active.sort_by(|a, b| b.0.total_cmp(&a.0));
            match active.first() {
                None => Heard::Silence,
                Some(best) if active.iter().skip(1).any(|o| o.1 != best.1 && best.0 - o.0 < OVERLAP_DB) => Heard::Several,
                Some(best) => Heard::One(best.1),
            }
        })
        .collect()
}

/// What the transcript of the source sequence says, speaker → camera.
fn heard_by_transcript(s: &Session, source: &Sequence, voices: &[(String, u32)], clip: &TrackItem, steps: usize) -> Vec<Heard> {
    let words = edit::transcript::sequence_words(source, &s.project.transcripts);
    let mut heard = vec![Heard::Silence; steps];
    let speed = clip.speed.abs().max(1e-9);
    let step_of = |t: Tick| (((t - clip.source_in).0 as f64 / speed) / STEP.0 as f64).max(0.0) as usize;
    let mut last: Option<(usize, u32)> = None;
    for w in &words {
        let Some(camera) = w.speaker.as_deref().and_then(|n| voices.iter().find(|v| v.0 == n)).map(|v| v.1) else { continue };
        if w.end <= clip.source_in || w.start >= clip.source_out() {
            continue;
        }
        let (mut a, b) = (step_of(w.start), step_of(w.end - Tick(1)).saturating_add(1).min(steps));
        // the pauses between one speaker's words belong to the utterance
        if let Some((end, c)) = last
            && c == camera
            && a.saturating_sub(end) <= 5
        {
            a = a.min(end);
        }
        for h in heard.iter_mut().take(b).skip(a) {
            *h = match *h {
                Heard::One(c) if c != camera => Heard::Several,
                Heard::Several => Heard::Several,
                _ => Heard::One(camera),
            };
        }
        last = Some((b, camera));
    }
    heard
}

/// The selected (or given) multi-camera video clip.
fn target(s: &Session, p: &Value) -> Result<TrackItem> {
    let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let ids: Vec<ClipId> = if p.get("clips").is_some() || p.get("clip").is_some() { clips_p(s, p) } else { with_links(s, &s.state.selection) };
    let mut found: Vec<&TrackItem> =
        ids.iter().filter_map(|c| q.video_tracks.iter().find_map(|t| t.item(*c))).filter(|i| i.multicam.is_some_and(|m| m.enabled)).collect();
    found.sort_by_key(|i| i.start);
    match found.as_slice() {
        [one] if !one.reverse && one.frame_hold.is_none() => Ok((*one).clone()),
        [_] => Err(bad(CMD, "a reversed or held clip cannot be switched automatically")),
        [] => Err(bad(CMD, "select a multi-camera video clip")),
        _ => Err(bad(CMD, "select one multi-camera video clip at a time")),
    }
}

/// `[{"track"|"speaker": …, "camera"|"angle": …}]` of parameter `key`.
fn voices<'a>(p: &'a Value, key: &str) -> Result<Option<&'a Vec<Value>>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) if !a.is_empty() && a.len() <= MAX_VOICES => Ok(Some(a)),
        _ => Err(bad(CMD, format!("`{key}` must list 1 to {MAX_VOICES} entries"))),
    }
}

fn auto_switch(s: &mut Session, p: &Value) -> Result<Value> {
    let clip = target(s, p)?;
    let source = s.project.sequence(clip.item).cloned().ok_or_else(|| bad(CMD, "not a multi-camera clip"))?;
    let preview = bool_p(p, "preview").unwrap_or(false);
    let cams = source.cameras();
    let mics = voices(p, "microphones")?;
    let speakers = voices(p, "speakers")?;
    let job = u64_p(p, "job");
    if job.is_some() && (mics.is_some() || speakers.is_some()) {
        return Err(bad(CMD, "a `job` already knows its microphones"));
    }
    if mics.is_some() && speakers.is_some() {
        return Err(bad(CMD, "give `microphones` or `speakers`, not both"));
    }
    if job.is_none() && mics.is_none() && speakers.is_none() {
        if !preview {
            return Err(bad(CMD, "say which camera each microphone or speaker belongs to"));
        }
        // what there is to assign
        let words = edit::transcript::sequence_words(&source, &s.project.transcripts);
        let mut names: Vec<&str> = words.iter().filter_map(|w| w.speaker.as_deref()).collect();
        names.sort_unstable();
        names.dedup();
        let shown = cams.shown_angles();
        return Ok(json!({
            "clip": clip.id.0,
            "tracks": source.audio_tracks.iter().enumerate().map(|(i, t)| json!({"track": i, "name": t.name})).collect::<Vec<_>>(),
            "cameras": shown.iter().enumerate().map(|(n, a)| json!({"camera": n + 1, "angle": a, "name": cams.cameras.get(*a).map(|c| c.name.as_str())})).collect::<Vec<_>>(),
            "speakers": names,
        }));
    }

    let rate = s.sequence_rate();
    let steps = clip.duration.0.saturating_add(STEP.0 - 1) / STEP.0;
    if steps > MAX_STEPS {
        return Err(bad(CMD, "the clip is longer than 6 hours"));
    }
    let steps = usize::try_from(steps).unwrap_or(0);
    let min_shot = f64_p(p, "minShotSeconds").unwrap_or(2.0);
    let pre_roll = f64_p(p, "preRollSeconds").unwrap_or(0.25);
    if !(0.0..=600.0).contains(&min_shot) || !(0.0..=10.0).contains(&pre_roll) {
        return Err(bad(CMD, "`minShotSeconds` must be 0 to 600 and `preRollSeconds` 0 to 10"));
    }
    let wide = match p.get("wide") {
        None | Some(Value::Null) => None,
        Some(w) => Some(angle_p(s, w, clip.item, CMD)?),
    };
    let rules = Rules { min_shot: (min_shot * 10.0).round() as usize, pre_roll: (pre_roll * 10.0).round() as usize, wide };
    let background = bool_p(p, "background").unwrap_or(false);
    if background && mics.is_none() {
        return Err(bad(CMD, "`background` is for `microphones`"));
    }
    let heard = if let Some(id) = job {
        job_result(s, id, &clip)?
    } else if let Some(list) = mics {
        let mut read = Vec::with_capacity(list.len());
        for m in list {
            let track = u64_p(m, "track").and_then(|t| usize::try_from(t).ok()).ok_or_else(|| bad(CMD, "each microphone needs a `track`"))?;
            let camera = angle_p(s, m, clip.item, CMD)?;
            read.push(mic(&source, track, camera, &clip)?);
        }
        if background {
            return start_job(s, read, clip, steps);
        }
        let provider = s.media.full_res_provider(s.project.clone(), s.services.clone());
        listen(&provider, &read, &clip, steps, &AtomicBool::new(false), &AtomicU64::new(0))?
    } else {
        let mut map = Vec::new();
        for v in speakers.into_iter().flatten() {
            let name = str_p(v, "speaker").ok_or_else(|| bad(CMD, "each entry needs a `speaker`"))?;
            map.push((name.to_string(), angle_p(s, v, clip.item, CMD)?));
        }
        heard_by_transcript(s, &source, &map, &clip, steps)
    };

    let current = clip.multicam.map_or(0, |m| m.angle);
    let (initial, cuts) = plan(&heard, rules).unwrap_or((current, Vec::new()));
    // cut times on the sequence's frames, inside the clip
    let cuts: Vec<(Tick, u32)> = cuts
        .iter()
        .map(|(step, angle)| (rate.snap_nearest(clip.start + Tick(STEP.0.saturating_mul(*step as i64))), *angle))
        .filter(|(t, _)| *t > clip.start && *t < clip.end())
        .collect();
    let report: Vec<Value> = cuts
        .iter()
        .map(|(t, a)| json!({"time": t.0, "frame": rate.frame_at(*t), "angle": a, "name": cams.cameras.get(*a as usize).map(|c| c.name.as_str())}))
        .collect();
    let first = json!({"angle": initial, "name": cams.cameras.get(initial as usize).map(|c| c.name.as_str())});
    if !preview && (!cuts.is_empty() || initial != current) {
        let id = clip.id;
        s.edit_sequence("Automatic Multi-Camera Switching", |seq, ctx, _| {
            let mut piece = id;
            edit::multicam::set_angle(seq, &[piece], initial);
            for (t, angle) in &cuts {
                let new = edit::razor_items(seq, &[piece], *t, ctx);
                let Some(right) = new.first() else { return Err(EngineError::Other("the clip could not be cut (is its track locked?)".into())) };
                piece = *right;
                edit::multicam::set_angle(seq, &[piece], *angle);
            }
            Ok(())
        })?;
        if let Some(id) = job {
            mailbox().lock().unwrap_or_else(PoisonError::into_inner).remove(&id);
        }
    }
    Ok(json!({"preview": preview, "clip": clip.id.0, "start": first, "cuts": report}))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Automatic Switching…",
        menu: &["Clip", "Multi-Camera"],
        shortcut: None,
        params: r#"{"clips":[id]?,"preview":bool?,"microphones":[{"track":0-based,"camera":1..|"angle":0-based}]?,"speakers":[{"speaker":str,"camera":1..|"angle":0-based}]?,"wide":{"camera":1..}?,"minShotSeconds":f=2,"preRollSeconds":f=0.25,"background":bool?,"job":id?}"#,
        enabled: has_multicam_selection,
        run: auto_switch,
        journal: true,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(parts: &[(Heard, usize)]) -> Vec<Heard> {
        parts.iter().flat_map(|(h, n)| std::iter::repeat_n(*h, *n)).collect()
    }

    const RULES: Rules = Rules { min_shot: 20, pre_roll: 2, wide: Some(9) };

    #[test]
    fn the_camera_follows_the_speaker_with_the_rules() {
        use Heard::{One, Several, Silence};
        let h = run(&[(One(0), 50), (One(1), 50), (One(0), 5), (One(1), 45), (Several, 30), (One(0), 40), (Silence, 40), (One(1), 40)]);
        let (start, cuts) = plan(&h, RULES).unwrap();
        assert_eq!(start, 0);
        // the half-second interjection at step 100 makes no cut
        assert_eq!(cuts, [(48, 1), (148, 9), (178, 0), (218, 9), (258, 1)]);
        assert!(cuts.windows(2).all(|w| w[1].0 - w[0].0 >= RULES.min_shot));
        // without a wide camera overlaps and silence keep the shot
        let (_, cuts) = plan(&h, Rules { wide: None, ..RULES }).unwrap();
        assert_eq!(cuts, [(48, 1), (178, 0), (258, 1)]);
        assert_eq!(plan(&run(&[(Silence, 500)]), RULES), None);
    }

    #[test]
    fn a_short_shot_is_postponed_and_the_first_speaker_starts() {
        use Heard::One;
        let (start, cuts) = plan(&run(&[(One(0), 12), (One(1), 60), (One(0), 15)]), RULES).unwrap();
        assert_eq!((start, cuts), (0, vec![(20, 1)]));
        let (start, _) = plan(&run(&[(Heard::Silence, 5), (One(1), 60)]), Rules { wide: None, ..RULES }).unwrap();
        assert_eq!(start, 1);
    }

    #[test]
    fn a_microphone_is_judged_against_its_own_floor() {
        // mic A is loud, mic B quiet and noisy; bleed of A into B stays well below
        let a: Vec<f32> = (0..100).map(|i| if i < 50 { -12.0 } else { -60.0 }).collect();
        let b: Vec<f32> = (0..100).map(|i| if i < 50 { -38.0 } else { -20.0 }).collect();
        let heard = heard_by_microphones(&[(a, 0), (b, 1)], 100);
        assert_eq!(heard[10], Heard::One(0));
        assert_eq!(heard[70], Heard::One(1));
        let quiet = vec![-90.0; 100];
        assert!(heard_by_microphones(&[(quiet, 0)], 100).iter().all(|h| *h == Heard::Silence));
    }

    /// Speech-like noise bursts at `loud` seconds, faint bleed elsewhere.
    fn mic(path: &std::path::Path, loud: &[(f64, f64)], mut seed: u64) {
        let samples: Vec<f32> = (0..480_000)
            .map(|i| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                let t = f64::from(i) / 48_000.0;
                let gain = if loud.iter().any(|(a, b)| t >= *a && t < *b) { 0.5 } else { 0.001 };
                ((seed >> 40) as f32 / (1u64 << 24) as f32 - 0.5) * gain
            })
            .collect();
        std::fs::write(path, crate::voiceover::write_wav_f32(&samples, 48_000)).unwrap();
    }

    #[test]
    fn switches_a_multicam_clip_by_microphone_and_by_speaker_label() {
        use crate::media_test_util::{make_movie, tmp_dir};
        use cfa4_media::DemoScene;
        use cfa4_project::ItemId;

        let dir = tmp_dir("mc-auto");
        let paths: Vec<_> = ["a.mov", "b.mov", "one.wav", "two.wav"].iter().map(|f| dir.join(f)).collect();
        make_movie(&paths[0], DemoScene::OceanSunset, 160, 90, 240);
        make_movie(&paths[1], DemoScene::CityNight, 160, 90, 240);
        mic(&paths[2], &[(0.0, 4.0), (7.0, 10.0)], 1);
        mic(&paths[3], &[(4.0, 7.0)], 2);
        let mut s = Session::default();
        let names: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let r = s.execute("file.import", json!({"paths": names})).unwrap();
        let items: Vec<u64> = r["items"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
        s.execute("project.select", json!({"items": items})).unwrap();
        let r = s.execute("clip.createMulticam", json!({"items": items, "method": "in"})).unwrap();
        let src = ItemId(r["sequence"].as_u64().unwrap());
        let mut project = (*s.project).clone();
        let settings = cfa4_project::SequenceSettings { width: 160, height: 90, frame_rate: cfa4_time::FrameRate::FPS_24, ..Default::default() };
        let edit_seq = project.new_sequence("Cut", settings, 2, 2, None);
        s.project = std::sync::Arc::new(project);
        s.state.active_sequence = Some(edit_seq);
        s.execute("source.open", json!({"item": src.0})).unwrap();
        s.execute("source.overwrite", json!({})).unwrap();
        let clip = s.active_sequence().unwrap().video_tracks[0].items[0].id.0;
        let source = s.project.sequence(src).unwrap();
        let track_of = |item: u64| source.audio_tracks.iter().position(|t| t.items.iter().any(|i| i.item.0 == item)).unwrap();
        let (one, two) = (track_of(items[2]), track_of(items[3]));

        let cuts = |s: &Session| -> Vec<(i64, u32)> {
            let q = s.active_sequence().unwrap();
            let rate = q.settings.frame_rate;
            q.video_tracks[0].items.iter().map(|i| (rate.frame_at(i.start), i.multicam.unwrap().angle)).collect()
        };
        let near = |got: &[(i64, u32)]| {
            assert_eq!(got.iter().map(|c| c.1).collect::<Vec<_>>(), [0, 1, 0], "{got:?}");
            // speech starts at 4 s and 7 s, pre-roll 0.25 s, ±0.3 s
            assert!((got[1].0 - 90).abs() <= 7 && (got[2].0 - 162).abs() <= 7, "{got:?}");
        };
        let mics = json!([{"track": one, "camera": 1}, {"track": two, "camera": 2}]);
        let audio_before = s.active_sequence().unwrap().audio_tracks.clone();

        let r = s.execute(CMD, json!({"clips": [clip], "preview": true})).unwrap();
        assert_eq!(r["cameras"].as_array().unwrap().len(), 2, "{r}");
        let r = s.execute(CMD, json!({"clips": [clip], "microphones": mics, "preview": true})).unwrap();
        assert_eq!(r["cuts"].as_array().unwrap().len(), 2, "{r}");
        assert_eq!(cuts(&s), [(0, 0)], "preview changes nothing");
        s.execute(CMD, json!({"clips": [clip], "microphones": mics})).unwrap();
        near(&cuts(&s));
        assert_eq!(s.active_sequence().unwrap().audio_tracks, audio_before, "audio is left alone");
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(cuts(&s), [(0, 0)], "one undo step");

        // TASK-CONTROL-CENTER T1: the background analysis waits for its turn
        let starved = json!({"clips": [clip], "microphones": mics, "background": true});
        crate::background::starved::waits_cancels_and_runs(&mut s, CMD, starved);

        // the same as a background job: preview, then apply what it heard
        let job = s.execute(CMD, json!({"clips": [clip], "microphones": mics, "background": true})).unwrap()["job"].as_u64().unwrap();
        let t0 = web_time::Instant::now();
        while !s.jobs.iter().any(|j| j.id == job && j.result.lock().unwrap().is_some()) {
            assert!(t0.elapsed().as_secs() < 60, "the job does not finish");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let r = s.execute(CMD, json!({"clips": [clip], "job": job, "preview": true})).unwrap();
        assert_eq!(r["cuts"].as_array().unwrap().len(), 2, "{r}");
        s.execute(CMD, json!({"clips": [clip], "job": job})).unwrap();
        near(&cuts(&s));
        assert!(s.execute(CMD, json!({"clips": [clip], "job": job})).is_err(), "applied once");
        s.execute("edit.undo", json!({})).unwrap();

        // speaker labels of the transcript on a source audio item
        let word =
            |speaker: u32, a: i64, b: i64| json!({"text": "word", "start": Tick::from_units(a, 1).0, "end": Tick::from_units(b, 1).0, "speaker": speaker});
        let words: Vec<Value> = (0..10).map(|t| word(u32::from((4..7).contains(&t)), t, t + 1)).collect();
        let transcript =
            serde_json::from_value(json!({"language": "en", "source": "manual", "speakers": [{"name": "A"}, {"name": "B"}], "words": words})).unwrap();
        let mut project = (*s.project).clone();
        project.transcripts.insert(ItemId(items[2]), transcript);
        s.project = std::sync::Arc::new(project);
        let r = s.execute(CMD, json!({"clips": [clip], "preview": true})).unwrap();
        assert_eq!(r["speakers"], json!(["A", "B"]), "{r}");
        s.execute(CMD, json!({"clips": [clip], "speakers": [{"speaker": "A", "camera": 1}, {"speaker": "B", "camera": 2}]})).unwrap();
        near(&cuts(&s));

        // bad input is an error, not a change
        for bad in [json!({"microphones": []}), json!({"microphones": [{"track": 99, "camera": 1}]}), json!({"microphones": mics, "minShotSeconds": -1.0})] {
            let mut p = bad;
            p["clips"] = json!([s.active_sequence().unwrap().video_tracks[0].items[0].id.0]);
            assert!(s.execute(CMD, p).is_err());
        }
    }

    #[test]
    fn three_speakers_get_their_own_cameras() {
        use crate::media_test_util::{make_movie, tmp_dir};
        use cfa4_media::DemoScene;

        let dir = tmp_dir("mc-auto-three");
        let paths: Vec<_> = ["a.mov", "b.mov", "c.mov", "one.wav", "two.wav", "three.wav"].iter().map(|f| dir.join(f)).collect();
        for (p, scene) in paths.iter().zip([DemoScene::OceanSunset, DemoScene::CityNight, DemoScene::Aurora]) {
            make_movie(p, scene, 160, 90, 240);
        }
        mic(&paths[3], &[(0.0, 3.0)], 1);
        mic(&paths[4], &[(3.0, 6.0)], 2);
        mic(&paths[5], &[(6.0, 10.0)], 3);
        let mut s = Session::default();
        let names: Vec<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        let r = s.execute("file.import", json!({"paths": names})).unwrap();
        let items: Vec<u64> = r["items"].as_array().unwrap().iter().map(|v| v.as_u64().unwrap()).collect();
        s.execute("project.select", json!({"items": items})).unwrap();
        let r = s.execute("clip.createMulticam", json!({"items": items, "method": "in"})).unwrap();
        let src = cfa4_project::ItemId(r["sequence"].as_u64().unwrap());
        let mut project = (*s.project).clone();
        let settings = cfa4_project::SequenceSettings { width: 160, height: 90, frame_rate: cfa4_time::FrameRate::FPS_24, ..Default::default() };
        let edit_seq = project.new_sequence("Cut", settings, 2, 2, None);
        s.project = std::sync::Arc::new(project);
        s.state.active_sequence = Some(edit_seq);
        s.execute("source.open", json!({"item": src.0})).unwrap();
        s.execute("source.overwrite", json!({})).unwrap();
        let clip = s.active_sequence().unwrap().video_tracks[0].items[0].id.0;
        let source = s.project.sequence(src).unwrap();
        let mics: Vec<Value> = items[3..]
            .iter()
            .enumerate()
            .map(|(n, item)| {
                let track = source.audio_tracks.iter().position(|t| t.items.iter().any(|i| i.item.0 == *item)).unwrap();
                json!({"track": track, "camera": n + 1})
            })
            .collect();
        s.execute(CMD, json!({"clips": [clip], "microphones": mics})).unwrap();
        let q = s.active_sequence().unwrap();
        let cuts: Vec<(i64, u32)> = q.video_tracks[0].items.iter().map(|i| (q.settings.frame_rate.frame_at(i.start), i.multicam.unwrap().angle)).collect();
        assert_eq!(cuts.iter().map(|c| c.1).collect::<Vec<_>>(), [0, 1, 2], "{cuts:?}");
        // speech starts at 3 s and 6 s, pre-roll 0.25 s, ±0.3 s
        assert!((cuts[1].0 - 66).abs() <= 7 && (cuts[2].0 - 138).abs() <= 7, "{cuts:?}");
    }
}
