//! OTIO-3.2 (H8): extreme values in an OpenTimelineIO document (zero, negative, huge, tiny and
//! non-finite `rate` / `value` / `time_scalar`, deep nesting) must give an error or a report entry,
//! never a panic. Every case that still imports is exported and imported again.
//!
//! The release profile has no overflow checks and the debug profile does, so run these in both:
//! `cargo test -p cfa4-interchange --test otio_edge` and the same with `--release`.

use std::fmt::Write as _;
use std::panic::{AssertUnwindSafe, catch_unwind};

use cfa4_interchange::{ExportOptions, Format, detect, export, import};
use cfa4_time::FrameRate;

/// Numbers as JSON text: finite extremes that JSON can carry.
const NUMBERS: &[&str] = &[
    "0",
    "-0.0",
    "1",
    "-1",
    "0.5",
    "24",
    "-24",
    "23.976",
    "29.97002997",
    "1e-300",
    "5e-324",
    "1e-9",
    "1e-6",
    "0.0000005",
    "0.0000015",
    "1e9",
    "1e12",
    "1e15",
    "9007199254740993",
    "9223372036854775807",
    "9223372036854775808",
    "-9223372036854775808",
    "1e18",
    "1e19",
    "1e100",
    "1.7976931348623157e308",
    "-1.7976931348623157e308",
    "1e999",
    "-1e999",
];

/// Values that are not numbers at all (or not JSON numbers).
const NON_NUMBERS: &[&str] = &["null", "true", r#""24""#, r#""NaN""#, "[]", "{}", "NaN", "Infinity", "-Infinity"];

fn rt(value: &str, rate: &str) -> String {
    format!(r#"{{"OTIO_SCHEMA": "RationalTime.1", "rate": {rate}, "value": {value}}}"#)
}

fn tr(start: &str, dur: &str, rate: &str) -> String {
    format!(r#"{{"OTIO_SCHEMA": "TimeRange.1", "start_time": {}, "duration": {}}}"#, rt(start, rate), rt(dur, rate))
}

/// A timeline with one video track: a gap, a clip with a time warp, a marker, a transition and an
/// image sequence, every time built from `start`, `dur` and `rate`.
fn doc(start: &str, dur: &str, rate: &str, scalar: &str) -> String {
    let range = tr(start, dur, rate);
    format!(
        r#"{{
  "OTIO_SCHEMA": "Timeline.1", "name": "edge", "global_start_time": {gst},
  "tracks": {{"OTIO_SCHEMA": "Stack.1", "name": "tracks", "children": [
    {{"OTIO_SCHEMA": "Track.1", "name": "V1", "kind": "Video", "children": [
      {{"OTIO_SCHEMA": "Gap.1", "source_range": {range}}},
      {{"OTIO_SCHEMA": "Transition.1", "transition_type": "SMPTE_Dissolve", "in_offset": {a}, "out_offset": {a}}},
      {{"OTIO_SCHEMA": "Clip.2", "name": "a", "source_range": {range},
        "media_references": {{"DEFAULT_MEDIA": {{"OTIO_SCHEMA": "ExternalReference.1", "target_url": "a.mov", "available_range": {range}}}}},
        "active_media_reference_key": "DEFAULT_MEDIA",
        "effects": [{{"OTIO_SCHEMA": "LinearTimeWarp.1", "effect_name": "LinearTimeWarp", "time_scalar": {scalar}}}],
        "markers": [{{"OTIO_SCHEMA": "Marker.2", "name": "m", "color": "RED", "marked_range": {range}}}]}},
      {{"OTIO_SCHEMA": "Clip.2", "name": "seq", "source_range": {range},
        "media_references": {{"DEFAULT_MEDIA": {{"OTIO_SCHEMA": "ImageSequenceReference.1", "target_url_base": "file:///s/",
          "name_prefix": "f.", "name_suffix": ".png", "start_frame": {scalar}, "frame_step": {scalar}, "rate": {rate},
          "frame_zero_padding": {scalar}, "available_range": {range}}}}},
        "active_media_reference_key": "DEFAULT_MEDIA"}},
      {{"OTIO_SCHEMA": "Clip.1", "name": "legacy", "source_range": {range},
        "media_reference": {{"OTIO_SCHEMA": "ExternalReference.1", "target_url": "b.mov", "available_range": {range}}}}}
    ]}}
  ]}}
}}"#,
        gst = rt(start, rate),
        a = rt(dur, rate),
    )
}

/// Imports `text`, then exports and imports what came out. An error is fine; a panic is not.
fn survives(text: &str, what: &str) {
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        let _ = detect(text.as_bytes(), Some("otio"));
        let Ok((imported, _report)) = import(text.as_bytes(), Format::Otio, None) else { return };
        for &id in &imported.sequences {
            let Ok((bytes, _)) = export(&imported.project, id, Format::Otio, &ExportOptions::default()) else { continue };
            let _ = import(&bytes, Format::Otio, None);
        }
    }));
    assert!(outcome.is_ok(), "panic on {what}: {}", text.chars().take(400).collect::<String>());
}

#[test]
fn extreme_rates_never_panic() {
    for rate in NUMBERS.iter().chain(NON_NUMBERS) {
        for value in ["0", "1", "-1", "48", "0.5", "1e18"] {
            survives(&doc(value, "24", rate, "1.0"), &format!("rate {rate}, value {value}"));
            survives(&doc("0", value, rate, "1.0"), &format!("rate {rate}, duration {value}"));
        }
    }
}

#[test]
fn extreme_values_never_panic() {
    for value in NUMBERS.iter().chain(NON_NUMBERS) {
        for rate in ["24", "23.976", "29.97", "48000", "0.001", "1e6"] {
            survives(&doc(value, "24", rate, "1.0"), &format!("start {value} at {rate}"));
            survives(&doc("0", value, rate, "1.0"), &format!("duration {value} at {rate}"));
            survives(&doc(value, value, rate, "1.0"), &format!("start and duration {value} at {rate}"));
        }
    }
}

#[test]
fn extreme_rate_and_value_together_never_panic() {
    for rate in NUMBERS {
        for value in NUMBERS {
            survives(&doc(value, value, rate, "1.0"), &format!("rate {rate}, value {value}"));
        }
    }
}

#[test]
fn extreme_time_scalars_and_frame_numbers_never_panic() {
    for scalar in NUMBERS.iter().chain(NON_NUMBERS) {
        survives(&doc("0", "24", "24", scalar), &format!("time_scalar / frame field {scalar}"));
        survives(&doc("10", "24", "23.976", scalar), &format!("time_scalar / frame field {scalar} at 23.976"));
    }
}

/// An empty or missing piece of the document is an error or an empty import.
#[test]
fn missing_pieces_never_panic() {
    let pieces = [
        "",
        "{}",
        "[]",
        "null",
        r#"{"OTIO_SCHEMA": "Timeline.1"}"#,
        r#"{"OTIO_SCHEMA": "Timeline.1", "tracks": null}"#,
        r#"{"OTIO_SCHEMA": "Timeline.1", "tracks": {"OTIO_SCHEMA": "Stack.1", "children": null}}"#,
        r#"{"OTIO_SCHEMA": "Timeline.1", "tracks": {"OTIO_SCHEMA": "Stack.1", "children": [{"OTIO_SCHEMA": "Track.1"}]}}"#,
        r#"{"OTIO_SCHEMA": "Timeline.1", "tracks": {"OTIO_SCHEMA": "Stack.1", "children": [{"OTIO_SCHEMA": "Track.1", "children": [{"OTIO_SCHEMA": "Clip.2"}]}]}}"#,
        r#"{"OTIO_SCHEMA": "Timeline.1", "tracks": {"OTIO_SCHEMA": "Stack.1", "children": [{"OTIO_SCHEMA": "Track.1", "children": [{"OTIO_SCHEMA": "Clip.2", "source_range": {}}]}]}}"#,
        r#"{"OTIO_SCHEMA": "Timeline.1", "tracks": {"OTIO_SCHEMA": "Stack.1", "children": [{"OTIO_SCHEMA": "Track.1", "children": [{"OTIO_SCHEMA": "Clip.2", "source_range": null, "media_references": {}}]}]}}"#,
        r#"{"OTIO_SCHEMA": "Timeline.1", "tracks": {"OTIO_SCHEMA": "Stack.1", "children": [{"OTIO_SCHEMA": "Track.1", "children": [{"OTIO_SCHEMA": "Transition.1"}, {"OTIO_SCHEMA": "Transition.1"}]}]}}"#,
    ];
    for p in pieces {
        survives(p, "missing pieces");
    }
}

/// `levels` stacks inside each other, a clip at the bottom, written as a nested OTIO `Stack`.
fn nested_stacks(levels: usize) -> String {
    let rate = "24";
    let clip = format!(
        r#"{{"OTIO_SCHEMA": "Clip.2", "name": "c", "source_range": {r}, "media_references": {{"DEFAULT_MEDIA": {{"OTIO_SCHEMA": "ExternalReference.1", "target_url": "c.mov", "available_range": {r}}}}}, "active_media_reference_key": "DEFAULT_MEDIA"}}"#,
        r = tr("0", "24", rate)
    );
    let mut inner = clip;
    for i in 0..levels {
        inner = format!(
            r#"{{"OTIO_SCHEMA": "Stack.1", "name": "s{i}", "source_range": {r}, "children": [{{"OTIO_SCHEMA": "Track.1", "kind": "Video", "children": [{inner}]}}]}}"#,
            r = tr("0", "24", rate)
        );
    }
    format!(
        r#"{{"OTIO_SCHEMA": "Timeline.1", "name": "deep", "tracks": {{"OTIO_SCHEMA": "Stack.1", "children": [{{"OTIO_SCHEMA": "Track.1", "kind": "Video", "children": [{inner}]}}]}}}}"#
    )
}

#[test]
fn deep_nesting_never_panics() {
    for levels in [1, 2, 8, 20, 40, 60, 100, 126, 127, 128, 129, 200, 1000, 10_000] {
        survives(&nested_stacks(levels), &format!("{levels} nested stacks"));
    }
}

/// Plain JSON nesting far past anything a timeline needs: an error, and no stack overflow.
#[test]
fn deep_json_never_overflows_the_stack() {
    for depth in [100, 1000, 100_000] {
        let arrays = format!("{}{}", "[".repeat(depth), "]".repeat(depth));
        survives(&arrays, "deep arrays");
        let mut metadata = String::new();
        for _ in 0..depth {
            metadata.push_str(r#"{"k":"#);
        }
        metadata.push('1');
        for _ in 0..depth {
            metadata.push('}');
        }
        let mut text = String::new();
        write!(text, r#"{{"OTIO_SCHEMA": "Timeline.1", "metadata": {metadata}, "tracks": {{"OTIO_SCHEMA": "Stack.1", "children": []}}}}"#).unwrap();
        survives(&text, "deep metadata");
    }
}

/// Every imported sequence has a usable frame rate, and a document rate that is not usable is reported.
#[test]
fn unusable_rates_become_24_fps_with_a_warning() {
    for rate in ["0", "-24", "1e-300", "5e-324", "1e-7", "1e8", "1e19", "1e100", "1.7976931348623157e308"] {
        let (imp, report) = import(doc("0", "24", rate, "1.0").as_bytes(), Format::Otio, None).unwrap();
        for &id in &imp.sequences {
            let fr = imp.project.sequence(id).unwrap().frame_rate();
            assert!(fr.num > 0 && fr.den > 0, "rate {rate}: {fr:?}");
            assert_eq!(fr, FrameRate::FPS_24, "rate {rate}");
        }
        assert!(report.warnings().any(|w| w.message.contains("is not usable")), "rate {rate}: no warning");
    }
}

#[test]
fn usable_rates_are_kept_without_a_warning() {
    for (rate, want) in
        [("24", FrameRate::FPS_24), ("23.976", FrameRate::FPS_23_976), ("48000", FrameRate::new(48000, 1)), ("1e6", FrameRate::new(1_000_000, 1))]
    {
        let (imp, report) = import(doc("0", "24", rate, "1.0").as_bytes(), Format::Otio, None).unwrap();
        assert_eq!(imp.project.sequence(imp.sequences[0]).unwrap().frame_rate(), want, "rate {rate}");
        assert!(!report.warnings().any(|w| w.message.contains("is not usable")), "rate {rate}");
    }
}

/// A time too large for ticks is limited and reported, not wrapped.
#[test]
fn times_beyond_ticks_are_reported() {
    for value in ["1e18", "1e100", "1.7976931348623157e308"] {
        let (_, report) = import(doc("0", value, "24", "1.0").as_bytes(), Format::Otio, None).unwrap();
        assert!(report.warnings().any(|w| w.message.contains("beyond what CFA4 can represent")), "value {value}");
    }
}

/// Settings stored by CFA4 itself but damaged (zero rate, zero size) are ignored with a warning.
#[test]
fn damaged_stored_settings_are_ignored() {
    let (imp, _) = import(doc("0", "24", "24", "1.0").as_bytes(), Format::Otio, None).unwrap();
    let (bytes, _) = export(&imp.project, imp.sequences[0], Format::Otio, &ExportOptions::default()).unwrap();
    let good: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    for (field, value) in [
        ("frame_rate", serde_json::json!({"num": 0, "den": 0})),
        ("frame_rate", serde_json::json!({"num": -1, "den": 1})),
        ("width", serde_json::json!(0)),
        ("height", serde_json::json!(0)),
        ("sample_rate", serde_json::json!(0)),
    ] {
        let mut v = good.clone();
        v["tracks"]["metadata"]["cfa4"]["settings"][field] = value.clone();
        v["metadata"]["cfa4"]["settings"][field] = value;
        let text = v.to_string();
        survives(&text, "damaged settings");
        let (imp, _) = import(text.as_bytes(), Format::Otio, None).unwrap();
        let s = imp.project.sequence(imp.sequences[0]).unwrap();
        assert!(s.frame_rate().num > 0 && s.frame_rate().den > 0, "{field}");
        assert!(s.settings.width > 0 && s.settings.height > 0 && s.settings.sample_rate > 0, "{field}");
    }
}
