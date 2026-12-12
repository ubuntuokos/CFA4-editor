//! Shotcut `.mlt` projects (SC-5.1, shared MLT core with Kdenlive): the CC0 fixtures in
//! `tests/data/shotcut/` and small inline documents. Expected values are read off the documents
//! (frame counts of `in`/`out`/`blank`), not off our own output. Real Shotcut 26.2.16 files exist
//! for one clip only (SC-5.0 still lacks multi-track, transition and filter samples), so the
//! other cases follow the structure the SC-5.0 report confirmed.

mod support;

use cfa4_interchange::{Format, Imported, Report, detect, import};
use cfa4_project::{Sequence, Track};
use cfa4_time::FrameRate;
use support::*;

const BASE: &str = "/proj";

fn open(bytes: &[u8]) -> (Imported, Report) {
    assert_eq!(detect(bytes, Some("mlt")), Some(Format::Mlt));
    import(bytes, Format::Mlt, Some(BASE)).unwrap_or_else(|e| panic!("{e}"))
}

fn load(name: &str) -> (Imported, Report) {
    let path = format!("{}/tests/data/shotcut/{name}", env!("CARGO_MANIFEST_DIR"));
    open(&std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}")))
}

fn seq(imp: &Imported) -> &Sequence {
    imp.project.sequence(only_seq(imp)).expect("sequence")
}

fn spans(t: &Track, fps: i64) -> Vec<(i64, i64)> {
    let r = FrameRate::new(fps, 1);
    t.items.iter().map(|i| (r.frame_at(i.start), r.frame_at(i.duration))).collect()
}

/// A Shotcut-shaped document: 25 fps, a background, the given playlists as tracks, two clip chains.
fn doc(playlists: &str, tracks: &str, extra: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><mlt version="7.22.0" title="Shotcut version 26.2.16" producer="main_bin">
<profile width="320" height="180" progressive="1" frame_rate_num="25" frame_rate_den="1"/>
<playlist id="main_bin"><property name="xml_retain">1</property></playlist>
<producer id="black" in="0" out="99"><property name="mlt_service">color</property><property name="resource">0</property></producer>
<playlist id="background"><entry producer="black" in="0" out="99"/></playlist>
<chain id="c0" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">a.mp4</property></chain>
<chain id="c1" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">/abs/b.mp4</property></chain>
{extra}{playlists}
<tractor id="tractor0"><property name="shotcut">1</property><track producer="background"/>{tracks}</tractor></mlt>"#
    )
}

#[test]
fn real_shotcut_file_has_one_track_without_the_background() {
    let (imp, rep) = load("shotcut-26.2.16-single-clip.mlt");
    let s = seq(&imp);
    assert_eq!((s.settings.width, s.settings.height), (1280, 720));
    assert_eq!(s.settings.frame_rate, FrameRate::new(30, 1));
    // the black background is not a track; the clip is 00:00:03.967 inclusive = 120 frames at 30 fps
    assert_eq!(s.video_tracks.len(), 1, "{rep}");
    assert_eq!(s.video_tracks[0].name, "V1");
    assert_eq!(spans(&s.video_tracks[0], 30), vec![(0, 120)]);
    assert!(rep.mentions("Shotcut project"), "{rep}");
    // the always-on `mix` and the disabled `qtblend` of the tractor are not clip transitions
    assert!(!rep.has_warnings(), "{rep}");
}

#[test]
fn version_title_is_not_the_project_name() {
    let (imp, _) = load("shotcut-26.2.16-single-clip.mlt");
    let name = &imp.project.item(only_seq(&imp)).expect("item").name;
    assert!(!name.contains("Shotcut version"), "{name}");
}

#[test]
fn timeline_keeps_blanks_trims_and_speed_frame_exact() {
    let (imp, rep) = load("timeline-shotcut-style.mlt");
    let s = seq(&imp);
    // dialect comes from the tractor's `shotcut` property, not from a stray `kdenlive:` one
    assert!(rep.mentions("Shotcut project"), "{rep}");
    assert_eq!(s.video_tracks.len(), 1);
    assert_eq!(s.audio_tracks.len(), 1);
    // blank 10, entry 0.40…1.96 (40 frames), blank 5, entry 0…0.96 (25 frames)
    assert_eq!(spans(&s.video_tracks[0], 25), vec![(10, 40), (55, 25)]);
    assert_eq!(s.audio_tracks[0].name, "A1");
    // the 2x timewarp clip: 25 frames on the timeline, twice that read from the source
    assert_eq!(spans(&s.audio_tracks[0], 25), vec![(10, 25)]);
    assert_eq!(s.audio_tracks[0].items[0].speed, 2.0);
    // the first clip starts 0.40 s = 10 frames into its source
    assert_eq!(FrameRate::new(25, 1).frame_at(s.video_tracks[0].items[0].source_in), 10);
}

#[test]
fn unmapped_filters_are_named_with_their_place_and_the_disabled_one_is_skipped() {
    let (_, rep) = load("timeline-shotcut-style.mlt");
    assert!(rep.mentions("fadeInBrightness"), "{rep}");
    assert!(rep.mentions("unsupportedTest"), "{rep}");
    // the disabled volume filter never reaches the report
    assert!(!rep.mentions("volume"), "{rep}");
    let e = rep.entries.iter().find(|e| e.message.contains("unsupportedTest")).expect("entry");
    let at = e.location.as_deref().expect("a place");
    assert!(at.contains("video track 1") && at.contains("b.mp4") && at.contains("55"), "{at}");
}

const MIX: &str = r#"<tractor id="mix0" in="0" out="9"><property name="shotcut:transition">lumaMix</property>
<track producer="c0" in="40" out="49"/><track producer="c1" in="0" out="9"/>
<transition><property name="mlt_service">luma</property><property name="a_track">0</property><property name="b_track">1</property></transition>
<transition><property name="mlt_service">mix</property><property name="a_track">0</property><property name="b_track">1</property></transition></tractor>"#;

fn one_mix(extra: &str, entries: &str) -> (Imported, Report) {
    let pl = format!(r#"<playlist id="playlist0"><property name="shotcut:video">1</property><property name="shotcut:name">V1</property>{entries}</playlist>"#);
    open(doc(&pl, r#"<track producer="playlist0"/>"#, extra).as_bytes())
}

#[test]
fn clip_transition_entry_becomes_one_transition_around_the_cut() {
    // Shotcut: a mix is its own playlist entry; the clips around it are already shortened by its length
    // (checked with melt 7.22: 40 + 10 + 40 frames, the mix shows A frames 40..49 and B frames 0..9)
    let (imp, rep) = one_mix(MIX, r#"<entry producer="c0" in="0" out="39"/><entry producer="mix0" in="0" out="9"/><entry producer="c1" in="10" out="49"/>"#);
    let s = seq(&imp);
    let t = &s.video_tracks[0];
    // the cut lies in the middle of the mix (frame 45); the total length is unchanged (90 frames)
    assert_eq!(spans(t, 25), vec![(0, 45), (45, 45)], "{rep}");
    let r = FrameRate::new(25, 1);
    // A keeps its source start; B starts 5 frames before its entry's `in` (10), so frames 40..49 of the
    // timeline show the same source frames as in Shotcut
    assert_eq!(r.frame_at(t.items[0].source_in), 0);
    assert_eq!(r.frame_at(t.items[1].source_in), 5);
    assert_eq!(t.transitions.len(), 1, "{rep}");
    let x = &t.transitions[0];
    assert_eq!((r.frame_at(x.start), r.frame_at(x.duration)), (40, 10));
    assert_eq!(x.from, Some(t.items[0].id));
    assert_eq!(x.to, Some(t.items[1].id));
    assert_eq!(x.effect.effect, "cross_dissolve");
    assert!(!rep.mentions("placeholder"), "{rep}");
    assert!(!rep.mentions("not imported yet"), "{rep}");
}

#[test]
fn clip_transition_without_source_before_the_second_clip_stays_a_reported_gap() {
    // the second clip starts at source frame 2: it cannot be extended 5 frames back
    let (imp, rep) = one_mix(MIX, r#"<entry producer="c0" in="0" out="39"/><entry producer="mix0" in="0" out="9"/><entry producer="c1" in="2" out="41"/>"#);
    let t = &seq(&imp).video_tracks[0];
    assert_eq!(spans(t, 25), vec![(0, 40), (50, 40)]);
    assert!(t.transitions.is_empty());
    let e = rep.entries.iter().find(|e| e.message.contains("10-frame transition")).expect("reported");
    assert!(e.location.as_deref().is_some_and(|l| l.contains("frame 40")), "{rep}");
}

#[test]
fn clip_transition_at_the_edge_of_a_track_is_reported() {
    let (imp, rep) = one_mix(MIX, r#"<entry producer="c0" in="0" out="39"/><entry producer="mix0" in="0" out="9"/>"#);
    let t = &seq(&imp).video_tracks[0];
    assert_eq!(spans(t, 25), vec![(0, 40)]);
    assert!(t.transitions.is_empty());
    assert!(rep.mentions("not between two clips"), "{rep}");
}

#[test]
fn consecutive_clip_transitions_and_a_wipe_shape() {
    let extra = r#"<tractor id="mix0"><property name="shotcut:transition">lumaMix</property>
<track producer="c0" in="30" out="39"/><track producer="c1" in="0" out="9"/>
<transition><property name="mlt_service">luma</property></transition></tractor>
<tractor id="mix1"><property name="shotcut:transition">bar</property>
<track producer="c1" in="40" out="49"/><track producer="c0" in="0" out="9"/>
<transition><property name="mlt_service">luma</property><property name="resource">%luma01.pgm</property></transition></tractor>"#;
    let (imp, rep) = one_mix(
        extra,
        r#"<entry producer="c0" in="0" out="29"/><entry producer="mix0" in="0" out="9"/><entry producer="c1" in="10" out="39"/><entry producer="mix1" in="0" out="9"/><entry producer="c0" in="10" out="29"/>"#,
    );
    let t = &seq(&imp).video_tracks[0];
    // cuts at 35 and 75; the 100 frames of the document stay 100
    assert_eq!(spans(t, 25), vec![(0, 35), (35, 40), (75, 25)], "{rep}");
    assert_eq!(t.transitions.len(), 2, "{rep}");
    assert_eq!(t.transitions[0].effect.effect, "cross_dissolve");
    assert_ne!(t.transitions[1].effect.effect, "cross_dissolve", "{rep}");
    assert!(rep.mentions("wipe shape"), "{rep}");
}

#[test]
fn hidden_locked_and_numeric_hide_tracks() {
    let pl = r#"<playlist id="p0"><property name="shotcut:video">1</property><property name="shotcut:lock">1</property><entry producer="c0" in="0" out="24"/></playlist>
<playlist id="p1"><property name="shotcut:audio">1</property><entry producer="c0" in="0" out="24"/></playlist>
<playlist id="p2"><property name="shotcut:video">1</property><entry producer="c1" in="0" out="24"/></playlist>"#;
    let tracks = r#"<track producer="p0" hide="video"/><track producer="p1" hide="2"/><track producer="p2"/>"#;
    let (imp, rep) = open(doc(pl, tracks, "").as_bytes());
    let s = seq(&imp);
    assert_eq!(s.video_tracks.len(), 2, "{rep}");
    assert!(s.video_tracks[0].locked && !s.video_tracks[0].enabled);
    assert!(!s.video_tracks[1].locked && s.video_tracks[1].enabled);
    assert_eq!(s.audio_tracks.len(), 1);
    assert!(s.audio_tracks[0].muted);
}

#[test]
fn audio_only_track_is_a_hidden_picture_track_without_a_type_mark() {
    // an older file: no shotcut:audio, the picture is simply hidden
    let pl = r#"<playlist id="p0"><entry producer="c0" in="0" out="24"/></playlist>"#;
    let (imp, _) = open(doc(pl, r#"<track producer="p0" hide="video"/>"#, "").as_bytes());
    let s = seq(&imp);
    assert_eq!((s.video_tracks.len(), s.audio_tracks.len()), (0, 1));
}

#[test]
fn missing_media_is_kept_as_a_path_and_relative_paths_follow_the_document() {
    let pl = r#"<playlist id="p0"><property name="shotcut:video">1</property><entry producer="c0" in="0" out="24"/><entry producer="c1" in="0" out="24"/></playlist>"#;
    let (imp, rep) = open(doc(pl, r#"<track producer="p0"/>"#, "").as_bytes());
    let s = seq(&imp);
    let keys = s.video_tracks[0].items.iter().map(|i| media_key(&imp.project, i.item)).collect::<Vec<_>>();
    assert_eq!(keys, vec!["/proj/a.mp4".to_string(), "/abs/b.mp4".to_string()], "{rep}");
}

#[test]
fn hostile_shotcut_documents_never_panic() {
    let cases: Vec<String> = vec![
        // a clip transition that refers to itself
        doc(
            r#"<playlist id="p0"><property name="shotcut:video">1</property><entry producer="m" in="0" out="9"/></playlist>"#,
            r#"<track producer="p0"/>"#,
            r#"<tractor id="m"><property name="shotcut:transition">lumaMix</property><track producer="m"/><track producer="m"/></tractor>"#,
        ),
        // negative, inverted and absurd ranges and blanks
        doc(
            r#"<playlist id="p0"><property name="shotcut:video">1</property><blank length="-5"/><entry producer="c0" in="30" out="2"/><entry producer="c0" in="0" out="99999999999999999999"/><blank length="99:99:99.999"/></playlist>"#,
            r#"<track producer="p0" hide="zzz"/>"#,
            "",
        ),
        // a background-only project and a project without playlists
        doc("", "", ""),
        "<mlt title=\"Shotcut version 1\"><profile frame_rate_num=\"30\" frame_rate_den=\"1\"/><tractor id=\"t\"><property name=\"shotcut\">1</property></tractor></mlt>".into(),
    ];
    for c in &cases {
        let _ = import(c.as_bytes(), Format::Mlt, Some(BASE));
    }
}

#[test]
fn report_entries_with_different_places_stay_apart_and_without_place_merge() {
    let mut r = Report::default();
    r.warn("a");
    r.warn("a");
    r.warn_at("track 1", "a");
    r.warn_at("track 2", "a");
    r.warn_at("track 2", "a");
    assert_eq!(r.entries.len(), 3);
    assert_eq!(r.entries.iter().map(|e| e.count).collect::<Vec<_>>(), vec![2, 1, 2]);
    assert!(r.to_string().contains("[track 1]"));
}
