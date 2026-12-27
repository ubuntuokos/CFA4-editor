//! Automatic previews end to end: off does nothing, idle time renders the red segments, activity
//! cancels, the disk limit stops, and a cancelled or capped run leaves no partial file.

use std::sync::Arc;
use std::time::{Duration, Instant};

use cfa4_media::Generator;
use cfa4_media::generators::GeneratorSource;
use cfa4_project::{Label, SequenceSettings, TrackKind, find_effect};
use cfa4_time::{FrameRate, TICKS_PER_SECOND, Tick, TimeRange};
use serde_json::json;

use crate::Session;

/// Two 6-frame 1080p clips with a blur each (red on the render bar), the preview folder, a host
/// that reports activity, and a 1 s idle time.
fn session(name: &str, enabled: bool) -> Session {
    let dir = std::env::temp_dir().join(format!("cfa4-auto-previews-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut s = Session::default();
    s.previews.set_dir(Some(dir));
    let r = FrameRate::FPS_24;
    let mut p = (*s.project).clone();
    let video = GeneratorSource::new(Generator::ColorMatte { color: [0.2, 0.5, 0.8, 1.0] }, 1920, 1080, r, Tick(10 * TICKS_PER_SECOND));
    let matte = crate::demo::add_generator(&mut p, &s.media, video, "Matte", Label::Iris, None);
    let seq = p.new_sequence("Seq", SequenceSettings { width: 1920, height: 1080, frame_rate: r, ..Default::default() }, 1, 1, None);
    let mut items = Vec::new();
    for (at, effects) in [(0, ["gaussian_blur", "tint"]), (6, ["gaussian_blur", "invert"])] {
        let mut it = p.make_track_item(matte, TrackKind::Video, r.tick_of(at), TimeRange::new(Tick::ZERO, r.tick_of(6)), r).unwrap();
        for e in it.effects.iter_mut() {
            cfa4_project::resolve_auto_points(e, (1920, 1080), (1920, 1080));
        }
        it.effects.extend(effects.iter().map(|id| find_effect(id).unwrap().instance()));
        items.push(it.into());
    }
    p.sequence_mut(seq).unwrap().video_tracks[0].items = items;
    s.project = Arc::new(p);
    s.state.active_sequence = Some(seq);
    s.state.open_sequences = vec![seq];
    s.auto_previews.host = true;
    s.prefs.timeline.auto_render_previews = enabled;
    s.prefs.timeline.auto_render_idle_seconds = 1;
    s
}

fn states(s: &Session) -> Vec<String> {
    let v = crate::previews::bar_json(s).unwrap();
    v["segments"].as_array().unwrap().iter().map(|g| g["state"].as_str().unwrap().to_string()).collect()
}

fn pump_for(s: &mut Session, time: Duration) {
    let t0 = Instant::now();
    while t0.elapsed() < time {
        s.poll_persistence();
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn pump_until(s: &mut Session, what: impl Fn(&Session) -> bool) {
    let t0 = Instant::now();
    while !what(s) {
        assert!(t0.elapsed() < Duration::from_secs(120), "{:?} {:?}", states(s), s.jobs.iter().map(|j| j.to_json()).collect::<Vec<_>>());
        s.poll_persistence();
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn files(s: &Session) -> Vec<String> {
    let Some(dir) = s.previews.dir() else { return Vec::new() };
    let mut names: Vec<String> =
        std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    names.sort();
    names
}

#[test]
fn switched_off_renders_nothing() {
    let mut s = session("off", false);
    assert_eq!(states(&s), ["red", "red"]);
    pump_for(&mut s, Duration::from_millis(1500));
    assert!(s.jobs.is_empty() && files(&s).is_empty());
    // on, but no host that reports playback: nothing either
    s.prefs.timeline.auto_render_previews = true;
    s.auto_previews.host = false;
    pump_for(&mut s, Duration::from_millis(1500));
    assert!(s.jobs.is_empty() && files(&s).is_empty());
}

#[test]
fn idle_time_turns_red_green_nearest_the_playhead_first() {
    let mut s = session("idle", true);
    s.note_activity();
    s.poll_persistence();
    assert!(s.jobs.is_empty(), "not before the idle time");
    s.execute("playhead.set", json!({"time": FrameRate::FPS_24.tick_of(8).0})).unwrap();
    pump_until(&mut s, |s| states(s).iter().any(|x| x == "green"));
    assert_eq!(states(&s), ["red", "green"], "the segment under the playhead first");
    pump_until(&mut s, |s| states(s) == ["green", "green"]);
    pump_for(&mut s, Duration::from_millis(1500));
    assert_eq!(s.jobs.len(), 2);
    assert!(!files(&s).iter().any(|n| n.ends_with(".part")));
}

#[test]
fn activity_cancels_at_once_and_leaves_no_partial_file() {
    let mut s = session("cancel", true);
    pump_until(&mut s, |s| s.auto_previews.job().is_some());
    s.note_activity();
    pump_until(&mut s, |s| s.auto_previews.job().is_none());
    assert!(!files(&s).iter().any(|n| n.ends_with(".part")), "{:?}", files(&s));
    // cancelled, not failed: it is rendered after the next quiet time
    pump_until(&mut s, |s| states(s) == ["green", "green"]);
}

#[test]
fn a_job_the_user_cancels_stays_cancelled_until_something_happens() {
    let mut s = session("held", true);
    pump_until(&mut s, |s| s.auto_previews.job().is_some());
    let id = s.auto_previews.job().unwrap();
    s.execute("jobs.cancel", json!({"job": id})).unwrap();
    pump_until(&mut s, |s| s.auto_previews.job().is_none());
    let jobs = s.jobs.len();
    let done = states(&s).iter().filter(|x| *x == "green").count();
    if done < 2 && s.jobs[0].to_json()["result"].get("error").is_some() {
        pump_for(&mut s, Duration::from_millis(1500));
        assert_eq!(s.jobs.len(), jobs, "held after the user's cancel");
    }
}

#[test]
fn the_disk_limit_stops_it_and_user_previews_stay() {
    let mut s = session("cap", true);
    // a file the manifest lists, as large as the limit (sparse: no disk is used)
    let dir = s.previews.dir().unwrap();
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::File::create(dir.join("old.mov")).unwrap().set_len(1_000_000_000).unwrap();
    std::fs::File::create(dir.join("mine.mov")).unwrap().set_len(10).unwrap();
    std::fs::write(dir.join("auto-previews.txt"), "old.mov\n../outside.mov\n").unwrap();
    s.prefs.timeline.auto_render_cap_gb = 1;
    pump_for(&mut s, Duration::from_millis(2000));
    assert!(s.jobs.is_empty());
    assert_eq!(s.log.entries.iter().filter(|e| e.message.contains("disk limit")).count(), 1, "said once");
    assert!(dir.join("mine.mov").exists() && dir.join("old.mov").exists());
}
