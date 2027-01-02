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
    // the fade is mapped (SC-5.3); the unknown filter is named and nothing similar stands in for it
    assert!(!rep.mentions("fadeInBrightness"), "{rep}");
    assert!(rep.mentions("unsupportedTest"), "{rep}");
    // the disabled volume filter never reaches the report
    assert!(!rep.mentions("volume"), "{rep}");
    // the clip with the unknown filter carries a marker that names it (D3)
    let (imp, _) = load("timeline-shotcut-style.mlt");
    let marked: Vec<&str> = seq(&imp).video_tracks.iter().flat_map(|t| t.items.iter()).flat_map(|i| i.markers.iter()).map(|m| m.name.as_str()).collect();
    assert_eq!(marked, vec!["Shotcut filter not imported: unsupportedTest"]);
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

fn filtered(chain_filters: &str, entry: &str) -> (Imported, Report) {
    // a clip on V1 with the filters inside its chain, as Shotcut writes them
    let extra = format!(
        r#"<chain id="f0" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">a.mp4</property>{chain_filters}</chain>"#
    );
    let pl = format!(r#"<playlist id="playlist0"><property name="shotcut:video">1</property><property name="shotcut:name">V1</property>{entry}</playlist>"#);
    open(doc(&pl, r#"<track producer="playlist0"/>"#, &extra).as_bytes())
}

fn param_keys(t: &Track, effect: &str, param: &str, fps: i64) -> Vec<(i64, f64)> {
    let p = t.items[0].effect(effect).and_then(|e| e.params.get(param)).expect("param");
    let r = FrameRate::new(fps, 1);
    p.keyframes
        .iter()
        .map(|k| {
            (
                r.frame_at(k.time),
                match k.value {
                    cfa4_project::ParamValue::Float(v) => v,
                    _ => f64::NAN,
                },
            )
        })
        .collect()
}

#[test]
fn fade_in_and_out_become_opacity_keys_counted_from_the_clip_start() {
    // the clip plays source frames 20..59; the fade filters start at the clip's first frame (`in` 20)
    let fi = r#"<filter in="20" out="59"><property name="mlt_service">brightness</property><property name="shotcut:filter">fadeInBrightness</property><property name="alpha">1</property><property name="level">0=0;11=1</property></filter>"#;
    let fo = r#"<filter in="20" out="59"><property name="mlt_service">movit.opacity</property><property name="shotcut:filter">fadeOutMovit</property><property name="opacity">28=1;39=0</property></filter>"#;
    let (imp, rep) = filtered(&format!("{fi}{fo}"), r#"<entry producer="f0" in="20" out="59"/>"#);
    let t = &seq(&imp).video_tracks[0];
    // a fade in and a fade out on one clip join into one curve
    assert_eq!(param_keys(t, "opacity", "opacity", 25), vec![(0, 0.0), (11, 100.0), (28, 100.0), (39, 0.0)], "{rep}");
    assert!(!rep.mentions("overlapping"), "{rep}");
    let (imp, rep) = filtered(fi, r#"<entry producer="f0" in="20" out="59"/>"#);
    let t = &seq(&imp).video_tracks[0];
    assert_eq!(param_keys(t, "opacity", "opacity", 25), vec![(0, 0.0), (11, 100.0)], "{rep}");
    assert!(rep.mentions("fades to black"), "{rep}");
}

#[test]
fn filter_keys_follow_the_filter_in_not_the_producer() {
    // the filter starts 5 frames after the clip's first frame
    let f = r#"<filter in="25" out="59"><property name="mlt_service">brightness</property><property name="shotcut:filter">fadeInBrightness</property><property name="level">0=0;9=1</property></filter>"#;
    let (imp, rep) = filtered(f, r#"<entry producer="f0" in="20" out="59"/>"#);
    let t = &seq(&imp).video_tracks[0];
    assert_eq!(param_keys(t, "opacity", "opacity", 25), vec![(5, 0.0), (14, 100.0)], "{rep}");
}

#[test]
fn brightness_crop_invert_and_saturation_are_mapped_and_unknown_filters_named() {
    let fs = r#"<filter><property name="mlt_service">brightness</property><property name="shotcut:filter">brightnessOpacity</property><property name="level">1.5</property></filter>
<filter><property name="mlt_service">crop</property><property name="left">32</property><property name="right">0</property><property name="top">0</property><property name="bottom">18</property></filter>
<filter><property name="mlt_service">invert</property><property name="shotcut:filter">invert</property></filter>
<filter><property name="mlt_service">avfilter.hue</property><property name="shotcut:filter">hue_lightness_saturation</property><property name="av.h">0</property><property name="av.b">0</property><property name="av.s">0.5</property></filter>
<filter><property name="mlt_service">avfilter.hue</property><property name="shotcut:filter">hue_lightness_saturation</property><property name="av.h">30</property><property name="av.s">1</property></filter>
<filter><property name="mlt_service">lift_gamma_gain</property><property name="shotcut:filter">contrast</property></filter>"#;
    let (imp, rep) = filtered(fs, r#"<entry producer="f0" in="0" out="39"/>"#);
    let item = &seq(&imp).video_tracks[0].items[0];
    for id in ["brightness_contrast", "crop", "invert", "proc_amp"] {
        assert!(item.effect(id).is_some(), "{id}: {rep}");
    }
    // 320x180 frame: 32 px = 10 %, 18 px = 10 %
    let crop = item.effect("crop").expect("crop");
    assert_eq!(crop.params.get("left").map(|p| p.value.clone()), Some(cfa4_project::ParamValue::Float(10.0)));
    assert!(rep.mentions("\"contrast\""), "{rep}");
    assert!(rep.mentions("hue_lightness_saturation"), "{rep}");
}

#[test]
fn disabled_filters_come_in_disabled_or_are_reported() {
    let fs = r#"<filter disable="1"><property name="mlt_service">invert</property></filter>
<filter disable="1"><property name="mlt_service">brightness</property><property name="shotcut:filter">fadeInBrightness</property><property name="level">0=0;9=1</property></filter>"#;
    let (imp, rep) = filtered(fs, r#"<entry producer="f0" in="0" out="39"/>"#);
    let item = &seq(&imp).video_tracks[0].items[0];
    assert!(item.effect("invert").is_some_and(|e| !e.enabled), "{rep}");
    // Opacity is a built-in property: the disabled fade must not change the picture
    assert!(item.effect("opacity").is_none_or(|e| e.params.get("opacity").is_none_or(|p| p.keyframes.is_empty())), "{rep}");
    assert!(rep.mentions("disabled filter"), "{rep}");
}

#[test]
fn volume_filters_become_volume_level_keys_on_audio_tracks() {
    let pl = r#"<playlist id="playlist0"><property name="shotcut:audio">1</property><property name="shotcut:name">A1</property><entry producer="f0" in="0" out="39"/></playlist>"#;
    let f = r#"<filter><property name="mlt_service">volume</property><property name="shotcut:filter">fadeInVolume</property><property name="level">0=-60;9=0</property></filter>"#;
    let extra =
        format!(r#"<chain id="f0" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">a.mp4</property>{f}</chain>"#);
    let (imp, rep) = open(doc(pl, r#"<track producer="playlist0" hide="video"/>"#, &extra).as_bytes());
    let t = &seq(&imp).audio_tracks[0];
    assert_eq!(param_keys(t, "volume", "level", 25), vec![(0, -60.0), (9, 0.0)], "{rep}");
    // with a fade out as well, both fades stay
    let fo = r#"<filter><property name="mlt_service">volume</property><property name="shotcut:filter">fadeOutVolume</property><property name="level">30=0;39=-60</property></filter>"#;
    let extra = format!(
        r#"<chain id="f0" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">a.mp4</property>{f}{fo}</chain>"#
    );
    let (imp, rep) = open(doc(pl, r#"<track producer="playlist0" hide="video"/>"#, &extra).as_bytes());
    let t = &seq(&imp).audio_tracks[0];
    assert_eq!(param_keys(t, "volume", "level", 25), vec![(0, -60.0), (9, 0.0), (30, 0.0), (39, -60.0)], "{rep}");
}

fn media_of<'a>(imp: &'a Imported, name: &str) -> &'a cfa4_project::MediaClip {
    imp.project
        .items
        .values()
        .find_map(|i| match &i.kind {
            cfa4_project::ItemKind::Media(m) if i.name == name => Some(m),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no media {name}"))
}

#[test]
fn clip_markers_become_media_markers_with_their_times_and_text() {
    let m = r#"<properties name="shotcut:markers">
<properties name="0"><property name="text">Intro</property><property name="start">00:00:00.400</property><property name="end">00:00:00.400</property><property name="color">#ff0000</property></properties>
<properties name="1"><property name="text">Span</property><property name="start">00:00:01.000</property><property name="end">00:00:02.000</property><property name="color">#00ff00</property></properties></properties>"#;
    let (imp, rep) = filtered(m, r#"<entry producer="f0" in="0" out="39"/>"#);
    let marks = &media_of(&imp, "a.mp4").markers;
    let r = FrameRate::new(25, 1);
    assert_eq!(marks.len(), 2, "{rep}");
    assert_eq!((marks[0].name.as_str(), r.frame_at(marks[0].start), r.frame_at(marks[0].duration)), ("Intro", 10, 0));
    assert_eq!((marks[1].name.as_str(), r.frame_at(marks[1].start), r.frame_at(marks[1].duration)), ("Span", 25, 25));
}

#[test]
fn a_nested_timeline_is_a_nested_sequence_and_a_cycle_is_reported() {
    let nested = r#"<playlist id="inner_pl"><property name="shotcut:video">1</property><property name="shotcut:name">V1</property><entry producer="c0" in="0" out="19"/></playlist>
<tractor id="inner" in="0" out="19"><property name="shotcut">1</property><property name="shotcut:caption">Inner</property><track producer="background"/><track producer="inner_pl"/>
<transition><property name="mlt_service">mix</property><property name="a_track">0</property><property name="b_track">1</property><property name="always_active">1</property></transition></tractor>"#;
    let (imp, rep) = one_mix(nested, r#"<entry producer="c1" in="0" out="9"/><entry producer="inner" in="0" out="19"/>"#);
    let s = seq(&imp);
    assert_eq!(s.video_tracks[0].items.len(), 2, "{rep}");
    assert!(s.video_tracks[0].transitions.is_empty(), "{rep}");
    let nest = imp.project.item(s.video_tracks[0].items[1].item).expect("item");
    match &nest.kind {
        cfa4_project::ItemKind::Sequence(inner) => assert_eq!(inner.video_tracks[0].items.len(), 1),
        other => panic!("not a sequence: {other:?}"),
    }
    // a timeline that contains itself
    let cyc = r#"<playlist id="loop_pl"><property name="shotcut:video">1</property><entry producer="loop" in="0" out="9"/></playlist>
<tractor id="loop"><property name="shotcut">1</property><track producer="background"/><track producer="loop_pl"/></tractor>"#;
    let (_, rep) = one_mix(cyc, r#"<entry producer="loop" in="0" out="9"/>"#);
    assert!(rep.mentions("contains itself"), "{rep}");
}

#[test]
fn image_sequences_and_proxy_clips() {
    let extra = r#"<chain id="seq" out="29"><property name="mlt_service">qimage</property><property name="resource">/imgs/shot%04d.png</property><property name="begin">5</property></chain>
<chain id="px" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">/proxy/a.mp4</property><property name="shotcut:proxy">/proxy/a.mp4</property><property name="shotcut:resource">/orig/a.mp4</property></chain>"#;
    let extra = format!("{extra}{}", r#"<producer id="cnt" out="49"><property name="mlt_service">count</property></producer>"#);
    let (imp, rep) = one_mix(&extra, r#"<entry producer="seq" in="0" out="29"/><entry producer="px" in="0" out="9"/><entry producer="cnt" in="0" out="9"/>"#);
    assert!(media_of(&imp, "Universal Counting Leader").info.duration > cfa4_time::Tick::ZERO, "{rep}");
    let m = media_of(&imp, "shot0005.png");
    assert_eq!(m.info.kind, cfa4_media::MediaKind::ImageSequence, "{rep}");
    assert_eq!(m.info.duration, FrameRate::new(25, 1).tick_of(30));
    let o = media_of(&imp, "a.mp4");
    assert_eq!(o.media, cfa4_project::MediaRef::File { path: "/orig/a.mp4".into() }, "{rep}");
    assert_eq!(o.proxy, Some(cfa4_project::MediaRef::File { path: "/proxy/a.mp4".into() }));
}

// ---- SC-5.7: Shotcut Adjustment Clip (`meta.fx_cut`) -> Adjustment Layer ----------------------

/// V1 holds a clip, V2 an Adjustment Clip over it. `fx_cut` is written on the producer and the entry
/// as Shotcut 26.9 does; `filters` sit on the color producer.
fn adjustment_doc(fx_cut: &str, filters: &str, entry_extra: &str) -> String {
    let extra = format!(
        r#"<producer id="adj" in="0" out="49"><property name="mlt_service">color</property><property name="resource">0</property><property name="meta.fx_cut">{fx_cut}</property>{filters}</producer>"#
    );
    let pl = format!(
        r#"<playlist id="playlist0"><property name="shotcut:video">1</property><property name="shotcut:name">V1</property><entry producer="c0" in="0" out="49"/></playlist>
<playlist id="playlist1"><property name="shotcut:video">1</property><property name="shotcut:name">V2</property><blank length="10"/><entry producer="adj" in="0" out="29">{entry_extra}</entry></playlist>"#
    );
    doc(&pl, r#"<track producer="playlist0"/><track producer="playlist1"/>"#, &extra)
}

fn is_adjustment(imp: &Imported, t: &Track, i: usize) -> bool {
    imp.project.item(t.items[i].item).is_some_and(|p| matches!(p.kind, cfa4_project::ItemKind::AdjustmentLayer { .. }))
}

const HUE: &str = r#"<filter><property name="mlt_service">brightness</property><property name="shotcut:filter">brightnessOpacity</property><property name="level">1.5</property></filter>"#;

#[test]
fn an_adjustment_clip_becomes_an_adjustment_layer_with_its_filter() {
    let (imp, rep) = open(adjustment_doc("1", HUE, r#"<property name="meta.fx_cut">1</property>"#).as_bytes());
    let s = seq(&imp);
    assert_eq!(s.video_tracks.len(), 2, "{rep}");
    let (lower, upper) = (&s.video_tracks[0], &s.video_tracks[1]);
    // the lower clip is a normal clip with no filter; the layer sits where the entry is, as long as the entry
    assert!(!is_adjustment(&imp, lower, 0), "{rep}");
    assert!(lower.items[0].effect("brightness_contrast").is_none(), "{rep}");
    assert!(is_adjustment(&imp, upper, 0), "{rep}");
    assert_eq!(spans(upper, 25), vec![(10, 30)], "{rep}");
    assert!(upper.items[0].effect("brightness_contrast").is_some(), "{rep}");
    assert!(rep.mentions("Adjustment Layer"), "{rep}");
    assert!(!rep.mentions("changes nothing"), "{rep}");
}

#[test]
fn a_fx_cut_on_the_entry_alone_is_enough() {
    let doc = adjustment_doc("0", HUE, r#"<property name="meta.fx_cut">1</property>"#);
    let (imp, rep) = open(doc.as_bytes());
    assert!(is_adjustment(&imp, &seq(&imp).video_tracks[1], 0), "{rep}");
}

#[test]
fn an_unknown_filter_on_the_adjustment_clip_is_named_and_the_empty_layer_reported() {
    let f = r#"<filter><property name="mlt_service">rnnoise</property><property name="shotcut:filter">rnnoise</property></filter>"#;
    let (imp, rep) = open(adjustment_doc("1", f, "").as_bytes());
    let upper = &seq(&imp).video_tracks[1];
    assert!(is_adjustment(&imp, upper, 0), "{rep}");
    assert!(rep.mentions("rnnoise"), "{rep}");
    assert!(rep.mentions("changes nothing"), "{rep}");
}

#[test]
fn an_adjustment_clip_on_the_lowest_track_is_reported() {
    let extra = r#"<producer id="adj" in="0" out="49"><property name="mlt_service">color</property><property name="resource">0</property><property name="meta.fx_cut">1</property></producer>"#;
    let pl = r#"<playlist id="playlist0"><property name="shotcut:video">1</property><entry producer="adj" in="0" out="9"/></playlist>"#;
    let (imp, rep) = open(doc(pl, r#"<track producer="playlist0"/>"#, extra).as_bytes());
    assert!(is_adjustment(&imp, &seq(&imp).video_tracks[0], 0), "{rep}");
    assert!(rep.mentions("nothing below"), "{rep}");
}

#[test]
fn a_broken_or_zero_fx_cut_is_an_ordinary_clip_and_never_a_crash() {
    for v in ["0", "", "abc", "1e9999", "-", " "] {
        let (imp, rep) = open(adjustment_doc(v, HUE, "").as_bytes());
        let upper = &seq(&imp).video_tracks[1];
        assert!(!is_adjustment(&imp, upper, 0), "fx_cut {v:?}: {rep}");
    }
}

#[test]
fn an_adjustment_clip_on_an_audio_track_is_not_made_a_layer() {
    let extra = r#"<producer id="adj" in="0" out="49"><property name="mlt_service">color</property><property name="resource">0</property><property name="meta.fx_cut">1</property></producer>"#;
    let pl = r#"<playlist id="playlist0"><property name="shotcut:audio">1</property><entry producer="adj" in="0" out="9"/></playlist>"#;
    let (imp, rep) = open(doc(pl, r#"<track producer="playlist0"/>"#, extra).as_bytes());
    assert!(seq(&imp).video_tracks.is_empty(), "{rep}");
}


// ---- SC-5.8: automatic ducking and `;loop` are reported exactly -------------------------------

#[test]
fn a_loop_animation_keeps_its_keys_and_reports_the_missing_repeat() {
    let f = r#"<filter><property name="mlt_service">brightness</property><property name="shotcut:filter">fadeInBrightness</property><property name="level">0=0;9=1;loop</property></filter>"#;
    let (imp, rep) = filtered(f, r#"<entry producer="f0" in="0" out="39"/>"#);
    let t = &seq(&imp).video_tracks[0];
    assert_eq!(param_keys(t, "opacity", "opacity", 25), vec![(0, 0.0), (9, 100.0)], "{rep}");
    assert!(rep.mentions("does not repeat keys"), "{rep}");
    assert!(!rep.mentions("no CFA4 equivalent"), "{rep}");
}

#[test]
fn a_loop_in_a_property_no_mapping_reads_is_not_reported() {
    let fs = r#"<filter><property name="mlt_service">rnnoise</property><property name="shotcut:filter">rnnoise</property><property name="x">0=1;loop</property></filter>
<filter><property name="mlt_service">invert</property><property name="shotcut:filter">invert</property></filter>"#;
    let (imp, rep) = filtered(fs, r#"<entry producer="f0" in="0" out="39"/>"#);
    assert!(seq(&imp).video_tracks[0].items[0].effect("invert").is_some(), "{rep}");
    assert!(!rep.mentions("does not repeat keys"), "{rep}");
}

#[test]
fn a_hostile_loop_never_panics() {
    for v in ["loop", ";loop", "loop;loop", "0=;loop", "=loop", "0=1;loop;", "0=1;LOOP", "0=1;loop=2"] {
        let f = format!(
            r#"<filter><property name="mlt_service">brightness</property><property name="shotcut:filter">fadeInBrightness</property><property name="level">{v}</property></filter>"#
        );
        let (imp, rep) = filtered(&f, r#"<entry producer="f0" in="0" out="39"/>"#);
        assert_eq!(seq(&imp).video_tracks.len(), 1, "{v:?}: {rep}");
    }
}

#[test]
fn automatic_ducking_settings_are_reported_and_a_document_without_them_is_not() {
    let mix = |props: &str| {
        let extra = format!(
            r#"<tractor id="t2" in="0" out="9"><track producer="c0"/><track producer="c1"/><transition><property name="mlt_service">mix</property>{props}</transition></tractor>"#
        );
        let pl = r#"<playlist id="playlist0"><property name="shotcut:video">1</property><entry producer="c0" in="0" out="9"/></playlist>"#;
        open(doc(pl, r#"<track producer="playlist0"/>"#, &extra).as_bytes())
    };
    let (_, rep) = mix(r#"<property name="duck_threshold">-30</property><property name="duck_level">-12</property>"#);
    assert!(rep.mentions("ducking"), "{rep}");
    let (_, rep) = mix("");
    assert!(!rep.mentions("ducking"), "{rep}");
}
