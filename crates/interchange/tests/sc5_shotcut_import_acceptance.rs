//! SC-5.6: acceptance of the Shotcut `.mlt` import (plan CFA4-SHOTCUT-CAPABILITY-ADAPTATION-001-SC5,
//! §6.1). (a) cut points frame-exact against a list read off the document, and against `melt`
//! (when `melt` and `ffmpeg` are installed: each timeline frame must show the source frame the
//! imported sequence says), (b) every element of a fixture is imported or reported, (c) lives in
//! the engine (`crates/engine/src/sc5_shotcut_tests.rs`: undo and persistence), (e) damaged and
//! hostile documents never panic.

mod support;

use std::path::{Path, PathBuf};
use std::process::Command;

use cfa4_interchange::{Format, Imported, Report, import};
use cfa4_project::{Sequence, Track};
use cfa4_time::FrameRate;
use support::*;

fn open(bytes: &[u8]) -> (Imported, Report) {
    import(bytes, Format::Mlt, Some("/proj")).unwrap_or_else(|e| panic!("{e}"))
}

fn seq(imp: &Imported) -> &Sequence {
    imp.project.sequence(only_seq(imp)).expect("sequence")
}

/// `(start, duration, source in)` of each clip in frames.
fn cuts(t: &Track, fps: i64) -> Vec<(i64, i64, i64)> {
    let r = FrameRate::new(fps, 1);
    t.items.iter().map(|i| (r.frame_at(i.start), r.frame_at(i.duration), r.frame_at(i.source_in))).collect()
}

/// A Shotcut-shaped 25 fps document with one video track of `a.mp4` (path `media`), 50 source frames.
fn doc(media: &str, playlist_body: &str) -> String {
    doc_with(media, "", playlist_body)
}

fn doc_with(media: &str, extra: &str, playlist_body: &str) -> String {
    format!(
        r#"<?xml version="1.0"?><mlt version="7.22.0" title="Shotcut version 26.2.16" producer="main_bin">
<profile width="64" height="64" progressive="1" sample_aspect_num="1" sample_aspect_den="1" display_aspect_num="1" display_aspect_den="1" frame_rate_num="25" frame_rate_den="1"/>
<playlist id="main_bin"><property name="xml_retain">1</property></playlist>
<producer id="black" in="0" out="54"><property name="mlt_service">color</property><property name="resource">0</property></producer>
<playlist id="background"><entry producer="black" in="0" out="54"/></playlist>
<chain id="c0" out="49"><property name="mlt_service">avformat-novalidate</property><property name="resource">{media}</property><property name="length">50</property></chain>
{extra}<playlist id="playlist0"><property name="shotcut:video">1</property><property name="shotcut:name">V1</property>{playlist_body}</playlist>
<tractor id="tractor0" in="0" out="54"><property name="shotcut">1</property><track producer="background"/><track producer="playlist0"/></tractor></mlt>"#
    )
}

/// The cut list the document spells out: trims, a blank and a second trim of one clip.
const TRIMS: &str = r#"<entry producer="c0" in="10" out="29"/><blank length="5"/><entry producer="c0" in="30" out="49"/><entry producer="c0" in="0" out="9"/>"#;

#[test]
fn cut_points_are_frame_exact_against_the_document() {
    let (imp, rep) = open(doc("/m/a.mp4", TRIMS).as_bytes());
    let t = &seq(&imp).video_tracks[0];
    // out is inclusive (20 frames: 10..=29), blank length is a count, the next clip follows at once
    assert_eq!(cuts(t, 25), vec![(0, 20, 10), (25, 20, 30), (45, 10, 0)], "{rep}");
    assert_eq!(FrameRate::new(25, 1).frame_at(t.end()), 55);
}

/// `melt` and `ffmpeg` when both are installed.
fn tools() -> bool {
    ["melt", "ffmpeg"].iter().all(|t| Command::new(t).arg("-version").output().is_ok() || Command::new(t).arg("-h").output().is_ok())
}

fn run(cmd: &mut Command) -> Vec<u8> {
    let out = cmd.output().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    assert!(out.status.success(), "{cmd:?}: {}", String::from_utf8_lossy(&out.stderr));
    out.stdout
}

/// The mean luma of every frame of `melt`'s render of `mlt`.
fn melt_luma(dir: &Path, mlt: &Path) -> Vec<u8> {
    let y4m = dir.join("out.y4m");
    run(Command::new("melt").arg(mlt).arg("-consumer").arg(format!("avformat:{}", y4m.display())));
    run(Command::new("ffmpeg").args(["-v", "error", "-y", "-i"]).arg(&y4m).args(["-vf", "scale=1:1:flags=area,format=gray", "-f", "rawvideo", "-"]))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-sc5-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("scratch dir");
    d
}

/// Every timeline frame outside the gaps and the transition shows the source frame the imported
/// sequence says: the clip has luma `24 + 4 * frame`, so one frame off is 4 levels off (`melt` is
/// the oracle for the trims, the blank and the clip order).
#[test]
fn melt_shows_the_source_frames_the_import_says() {
    if !tools() {
        eprintln!("melt or ffmpeg is not installed: the melt comparison is skipped");
        return;
    }
    let d = scratch("melt");
    let media = d.join("a.mp4");
    run(Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=black:s=64x64:r=25,format=gray,geq=lum='24+4*N'", "-frames:v", "50"])
        .args(["-c:v", "libx264", "-qp", "0", "-pix_fmt", "yuv420p"])
        .arg(&media));
    let mlt = d.join("trims.mlt");
    std::fs::write(&mlt, doc(&media.to_string_lossy(), TRIMS)).expect("write");
    let (imp, rep) = open(&std::fs::read(&mlt).expect("read"));
    let t = &seq(&imp).video_tracks[0];
    let frames = melt_luma(&d, &mlt);
    assert_eq!(frames.len(), 55, "melt renders the length of the sequence");
    let r = FrameRate::new(25, 1);
    for (n, luma) in frames.iter().enumerate() {
        let n = n as i64;
        let on = t.items.iter().find(|i| (r.frame_at(i.start)..r.frame_at(i.end())).contains(&n));
        match on {
            // a gap shows the black background (0 or 16, depending on the range)
            None => assert!(*luma <= 16, "frame {n}: melt shows luma {luma} in a gap\n{rep}"),
            Some(i) => {
                let expected = 24 + 4 * (r.frame_at(i.source_in) + n - r.frame_at(i.start));
                assert!((i64::from(*luma) - expected).abs() <= 2, "frame {n}: melt shows luma {luma}, the import says {expected}\n{rep}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The mix of two clips: outside it every frame is the model's, inside it `melt` shows a blend of the
/// frames after the first clip and the frames before the second clip's `in` (the B side settled in
/// SC-5.2), and the sequence is as long as the document's.
#[test]
fn melt_agrees_on_the_frames_around_a_clip_transition() {
    if !tools() {
        eprintln!("melt or ffmpeg is not installed: the melt comparison is skipped");
        return;
    }
    let d = scratch("mix");
    let media = d.join("a.mp4");
    run(Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "lavfi", "-i", "color=black:s=64x64:r=25,format=gray,geq=lum='24+4*N'", "-frames:v", "50"])
        .args(["-c:v", "libx264", "-qp", "0", "-pix_fmt", "yuv420p"])
        .arg(&media));
    let extra = r#"<tractor id="mix0" in="0" out="9"><property name="shotcut:transition">lumaMix</property>
<track producer="c0" in="20" out="29"/><track producer="c0" in="30" out="39"/>
<transition><property name="mlt_service">luma</property><property name="a_track">0</property><property name="b_track">1</property></transition></tractor>"#;
    let body = r#"<entry producer="c0" in="0" out="19"/><entry producer="mix0" in="0" out="9"/><entry producer="c0" in="40" out="49"/>"#;
    let mlt = d.join("mix.mlt");
    let text = doc_with(&media.to_string_lossy(), extra, body).replace("out=\"54\"", "out=\"39\"");
    std::fs::write(&mlt, text).expect("write");
    let (imp, rep) = open(&std::fs::read(&mlt).expect("read"));
    let t = &seq(&imp).video_tracks[0];
    let r = FrameRate::new(25, 1);
    let model = |n: i64| {
        t.items.iter().find(|i| (r.frame_at(i.start)..r.frame_at(i.end())).contains(&n)).map(|i| 24 + 4 * (r.frame_at(i.source_in) + n - r.frame_at(i.start)))
    };
    let frames = melt_luma(&d, &mlt);
    assert_eq!(frames.len(), 40, "melt renders 20 + 10 + 10 frames\n{rep}");
    for (n, luma) in frames.iter().enumerate() {
        let n = n as i64;
        let luma = i64::from(*luma);
        if (20..30).contains(&n) {
            // the first clip goes on at source frame 20 + k, the second clip comes in from frame 30 + k
            let k = n - 20;
            let (a, b) = (24 + 4 * (20 + k), 24 + 4 * (30 + k));
            assert!(luma >= a - 2 && luma <= b + 2, "frame {n}: melt shows {luma}, a blend of {a} and {b}\n{rep}");
            // the import's two halves show the same source frames at the mix's ends
            let m = model(n).expect("clip under the mix");
            assert!(m == a || m == b, "frame {n}: the import shows {m}, not {a} or {b}");
        } else {
            let m = model(n).expect("clip");
            assert!((luma - m).abs() <= 2, "frame {n}: melt shows {luma}, the import says {m}\n{rep}");
        }
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn every_fixture_element_is_imported_or_reported() {
    let path = format!("{}/tests/data/shotcut/timeline-shotcut-style.mlt", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(&path).expect("fixture");
    let (imp, rep) = open(text.as_bytes());
    let s = seq(&imp);
    // the playlists of the document place three clips (two on V1, one on A1)
    let timeline = text.split("<playlist id=\"playlist0\"").nth(1).expect("timeline playlists");
    let placed = timeline.matches("<entry producer=").count();
    let clips: usize = s.video_tracks.iter().chain(&s.audio_tracks).map(|t| t.items.len()).sum();
    assert_eq!(clips, placed, "{rep}");
    // each filter of the fixture is on its clip or named in the report; the disabled one is not reported
    assert!(rep.mentions("unsupportedTest"), "{rep}");
    let all: Vec<&str> = s.video_tracks.iter().flat_map(|t| &t.items).flat_map(|i| i.effects.iter().map(|e| e.effect.as_str())).collect();
    assert!(all.contains(&"opacity") && all.contains(&"crop"), "{all:?}\n{rep}");
    // the always-on track mixes and the disabled blend are not clip transitions and say nothing
    assert!(!rep.mentions("transition"), "{rep}");
}

#[test]
fn damaged_and_hostile_documents_never_panic() {
    let path = format!("{}/tests/data/shotcut/timeline-shotcut-style.mlt", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read(&path).expect("fixture");
    // truncated at every 61st byte, and a byte flipped at every 97th place
    for cut in (0..text.len()).step_by(61) {
        let _ = import(&text[..cut], Format::Mlt, Some("/proj"));
    }
    for at in (0..text.len()).step_by(97) {
        let mut m = text.clone();
        m[at] = m[at].wrapping_add(1);
        let _ = import(&m, Format::Mlt, Some("/proj"));
    }
    // hostile shapes: a timeline that contains itself, a mix that refers to itself, huge counts
    let loops = doc("a.mp4", r#"<entry producer="tractor0" in="0" out="9"/>"#);
    let _ = import(loops.as_bytes(), Format::Mlt, Some("/proj"));
    let huge = doc("a.mp4", r#"<blank length="9223372036854775807"/><entry producer="c0" in="0" out="49"/><blank length="9223372036854775807"/>"#);
    let _ = import(huge.as_bytes(), Format::Mlt, Some("/proj"));
    let negative = doc("a.mp4", r#"<entry producer="c0" in="-5" out="-1"/><entry producer="c0" in="49" out="0"/>"#);
    let (_, rep) = open(negative.as_bytes());
    assert!(rep.mentions("no usable in/out range"), "{rep}");
}
