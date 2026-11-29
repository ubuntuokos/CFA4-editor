//! OTIO-3.1: mutation fuzz test of the OpenTimelineIO import (plan `OTIO-INTEGRATION-2026-10-24`).
//!
//! Seed documents (one written by the exporter, hand-written foreign ones, and the oracle samples when
//! `CFA4_OTIO_SAMPLES_DIR` is set) are mutated 12 000 times in total with a fixed-seed generator, so a
//! failure reproduces from its printed index. Every mutant goes through `detect` and `import` under
//! `catch_unwind`; a document that still imports is exported and imported again. Neither may panic
//! (AGENTS.md §0, never crash); returning an error is fine. Byte-level mutations (bit flips, truncation,
//! cuts, repeats, number tokens such as `NaN` or `1e999`) hit the lexer; JSON-level ones (hostile
//! numbers, wrong types, removed keys, other or future schema names, deep nesting) hit the reader.
//!
//! A panic found here gets a regression test of its own (`regressions` below) that fails without the fix.

mod support;

use cfa4_interchange::{ExportOptions, Format, detect, export, import};
use cfa4_project::TrackKind;
use cfa4_time::FrameRate;
use serde_json::{Map, Value};
use std::panic::{AssertUnwindSafe, catch_unwind};
use support::*;

/// Mutants per seed document (three built-in seeds → 12 000 in total, more with oracle samples).
const PER_SEED: usize = 4000;

/// SplitMix64: tiny, deterministic, no dependency.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 { 0 } else { (self.next() % n as u64) as usize }
    }
    fn chance(&mut self, one_in: usize) -> bool {
        self.below(one_in) == 0
    }
}

fn rt(v: f64, rate: f64) -> String {
    format!(r#"{{"OTIO_SCHEMA":"RationalTime.1","rate":{rate},"value":{v}}}"#)
}
fn range(s: f64, d: f64, rate: f64) -> String {
    format!(r#"{{"OTIO_SCHEMA":"TimeRange.1","start_time":{},"duration":{}}}"#, rt(s, rate), rt(d, rate))
}

/// A document in the shape other editors write: nesting, every media reference kind, effects, markers,
/// transitions, foreign metadata and a legacy `Clip.1`.
fn foreign_seed() -> String {
    let r = 25.0;
    format!(
        r#"{{"OTIO_SCHEMA":"Timeline.1","name":"Foreign","global_start_time":{gst},"metadata":{{"resolve":{{"id":"x","n":[1,2.5,null]}}}},
"tracks":{{"OTIO_SCHEMA":"Stack.1","name":"tracks","children":[
 {{"OTIO_SCHEMA":"Track.1","name":"V1","kind":"Video","metadata":{{"kdenlive":{{"k":true}}}},"children":[
  {{"OTIO_SCHEMA":"Gap.1","source_range":{gap}}},
  {{"OTIO_SCHEMA":"Clip.2","name":"a","source_range":{src},"enabled":true,
    "media_references":{{"DEFAULT_MEDIA":{{"OTIO_SCHEMA":"ExternalReference.1","target_url":"file:///m/a.mov","available_range":{avail}}},
                        "proxy":{{"OTIO_SCHEMA":"ExternalReference.1","target_url":"file:///m/a_proxy.mov"}}}},
    "active_media_reference_key":"DEFAULT_MEDIA",
    "markers":[{{"OTIO_SCHEMA":"Marker.2","name":"m","color":"RED","marked_range":{mk}}}],
    "effects":[{{"OTIO_SCHEMA":"LinearTimeWarp.1","effect_name":"LinearTimeWarp","time_scalar":2.0}},
               {{"OTIO_SCHEMA":"FreezeFrame.1","effect_name":"FreezeFrame"}},
               {{"OTIO_SCHEMA":"Effect.1","effect_name":"Blur","metadata":{{"v":1}}}}]}},
  {{"OTIO_SCHEMA":"Transition.1","name":"x","transition_type":"SMPTE_Dissolve","in_offset":{six},"out_offset":{six}}},
  {{"OTIO_SCHEMA":"Clip.2","name":"seq","source_range":{src},
    "media_references":{{"DEFAULT_MEDIA":{{"OTIO_SCHEMA":"ImageSequenceReference.1","target_url_base":"file:///s/","name_prefix":"f.","name_suffix":".exr","start_frame":1001,"frame_step":1,"rate":{r},"frame_zero_padding":4,"missing_frame_policy":"error","available_range":{avail}}}}},
    "active_media_reference_key":"DEFAULT_MEDIA"}},
  {{"OTIO_SCHEMA":"Clip.1","name":"old","source_range":{src},"media_reference":{{"OTIO_SCHEMA":"MissingReference.1","name":"gone.mov"}}}},
  {{"OTIO_SCHEMA":"Clip.2","name":"gen","source_range":{src},
    "media_references":{{"DEFAULT_MEDIA":{{"OTIO_SCHEMA":"GeneratorReference.1","generator_kind":"SolidColor","parameters":{{"color":"red"}}}}}},
    "active_media_reference_key":"DEFAULT_MEDIA"}},
  {{"OTIO_SCHEMA":"Stack.1","name":"nested","source_range":{src},"children":[
    {{"OTIO_SCHEMA":"Track.1","kind":"Video","children":[{{"OTIO_SCHEMA":"Clip.2","name":"in","source_range":{src},
      "media_references":{{"DEFAULT_MEDIA":{{"OTIO_SCHEMA":"ExternalReference.1","target_url":"b.mov"}}}},"active_media_reference_key":"DEFAULT_MEDIA"}}]}}]}}
 ]}},
 {{"OTIO_SCHEMA":"Track.1","name":"A1","kind":"Audio","children":[
  {{"OTIO_SCHEMA":"Clip.2","name":"amb","source_range":{src},
    "media_references":{{"DEFAULT_MEDIA":{{"OTIO_SCHEMA":"ExternalReference.1","target_url":"file:///m/amb.wav"}}}},"active_media_reference_key":"DEFAULT_MEDIA"}}]}}
]}}}}"#,
        gst = rt(90_000.0, r),
        gap = range(0.0, 10.0, r),
        src = range(5.0, 50.0, r),
        avail = range(0.0, 500.0, r),
        mk = range(20.0, 0.0, r),
        six = rt(6.0, r),
    )
}

/// What the exporter writes for a small project with transitions, speed changes and linked audio.
fn exported_seed() -> String {
    let rate = FrameRate::FPS_24;
    let mut p = cfa4_project::Project::new("P");
    let m = media(&mut p, "/x/one.mov", true, true, rate);
    let s = sequence(&mut p, "S", rate, false);
    let a = clip(&mut p, s, TrackKind::Video, 0, m, 0, 48, 0);
    let b = clip(&mut p, s, TrackKind::Video, 0, m, 48, 48, 10);
    transition(&mut p, s, TrackKind::Video, 0, "cross_dissolve", Some(a), Some(b), 40, 16, cfa4_project::TransitionAlign::CenterAtCut);
    let v = clip(&mut p, s, TrackKind::Video, 1, m, 0, 72, 0);
    let au = clip(&mut p, s, TrackKind::Audio, 0, m, 0, 72, 0);
    link(&mut p, s, &[v, au]);
    let (bytes, _) = export(&p, s, Format::Otio, &ExportOptions::default()).expect("export");
    String::from_utf8(bytes).expect("utf8")
}

/// Sample documents of the oracle (OTIO-1.2), when the environment points to them.
fn oracle_seeds() -> Vec<(String, String)> {
    let Some(dir) = std::env::var_os("CFA4_OTIO_SAMPLES_DIR").map(|d| {
        let d = std::path::PathBuf::from(d);
        if d.is_absolute() { d } else { std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(d) }
    }) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).expect("samples dir").flatten() {
        let path = e.path();
        if path.extension().and_then(|x| x.to_str()) == Some("otio")
            && let Ok(text) = std::fs::read_to_string(&path)
        {
            out.push((path.file_name().unwrap().to_string_lossy().into_owned(), text));
        }
    }
    out.sort();
    out
}

// ------------------------------------------------------------------------------------ mutators

const NUMBER_TOKENS: &[&str] = &[
    "NaN",
    "-NaN",
    "Infinity",
    "-Infinity",
    "1e999",
    "-1e999",
    "1e308",
    "-1e308",
    "5e-324",
    "0",
    "-0",
    "-1",
    "0.0",
    "9223372036854775807",
    "-9223372036854775808",
    "18446744073709551615",
    "4294967296",
    "0.5",
    "1e-9",
    "123456789012345678901234567890",
];

fn mutate_bytes(rng: &mut Rng, seed: &[u8]) -> Vec<u8> {
    let mut b = seed.to_vec();
    for _ in 0..1 + rng.below(4) {
        if b.is_empty() {
            break;
        }
        match rng.below(7) {
            0 => {
                // flip bits
                for _ in 0..1 + rng.below(8) {
                    let i = rng.below(b.len());
                    b[i] ^= 1 << rng.below(8);
                }
            }
            1 => b.truncate(rng.below(b.len())),
            2 => {
                // cut a range
                let i = rng.below(b.len());
                let j = (i + 1 + rng.below(64)).min(b.len());
                b.drain(i..j);
            }
            3 => {
                // repeat a range
                let i = rng.below(b.len());
                let j = (i + 1 + rng.below(64)).min(b.len());
                let chunk = b[i..j].to_vec();
                for _ in 0..1 + rng.below(3) {
                    b.splice(i..i, chunk.iter().copied());
                }
            }
            4 => {
                // random byte
                let i = rng.below(b.len());
                b[i] = rng.next() as u8;
            }
            5 => {
                // replace one number token by a hostile one
                let digits: Vec<usize> = b.iter().enumerate().filter(|(_, c)| c.is_ascii_digit()).map(|(i, _)| i).collect();
                if !digits.is_empty() {
                    let at = digits[rng.below(digits.len())];
                    let (mut s, mut e) = (at, at + 1);
                    let numeric = |c: u8| c.is_ascii_digit() || matches!(c, b'.' | b'-' | b'+' | b'e' | b'E');
                    while s > 0 && numeric(b[s - 1]) {
                        s -= 1;
                    }
                    while e < b.len() && numeric(b[e]) {
                        e += 1;
                    }
                    let tok = NUMBER_TOKENS[rng.below(NUMBER_TOKENS.len())];
                    b.splice(s..e, tok.bytes());
                }
            }
            _ => {
                // insert structural junk
                let junk: &[&[u8]] = &[b"{", b"}", b"[", b"]", b",", b":", b"\"", b"\\", b"\0", b"\xEF\xBB\xBF", b"\\ud800", b"null"];
                let i = rng.below(b.len());
                b.splice(i..i, junk[rng.below(junk.len())].iter().copied());
            }
        }
    }
    b
}

fn hostile(rng: &mut Rng) -> Value {
    match rng.below(24) {
        0 => Value::Null,
        1 => Value::Bool(true),
        2 => Value::String(String::new()),
        3 => Value::String("x".repeat(1 << 16)),
        4 => Value::Array(Vec::new()),
        5 => Value::Object(Map::new()),
        6 => serde_json::json!(0),
        7 => serde_json::json!(-1),
        8 => serde_json::json!(0.0),
        9 => serde_json::json!(-0.0),
        10 => serde_json::json!(1e308),
        11 => serde_json::json!(-1e308),
        12 => serde_json::json!(f64::MAX),
        13 => serde_json::json!(f64::MIN_POSITIVE),
        14 => serde_json::json!(5e-324),
        15 => serde_json::json!(i64::MAX),
        16 => serde_json::json!(i64::MIN),
        17 => serde_json::json!(u64::MAX),
        18 => serde_json::json!(1u64 << 53),
        19 => serde_json::json!(1e-9),
        20 => serde_json::json!(48_000.5),
        21 => serde_json::json!(f64::MAX / 2.0),
        22 => serde_json::json!([1, 2, 3]),
        _ => serde_json::json!({"OTIO_SCHEMA": "Nope.99"}),
    }
}

/// Paths of every node, so a mutation can pick one uniformly.
fn paths(v: &Value, cur: &mut Vec<String>, out: &mut Vec<Vec<String>>) {
    out.push(cur.clone());
    match v {
        Value::Object(m) => {
            for (k, c) in m {
                cur.push(k.clone());
                paths(c, cur, out);
                cur.pop();
            }
        }
        Value::Array(a) => {
            for (i, c) in a.iter().enumerate() {
                cur.push(i.to_string());
                paths(c, cur, out);
                cur.pop();
            }
        }
        _ => {}
    }
}

fn node<'a>(v: &'a mut Value, path: &[String]) -> Option<&'a mut Value> {
    let mut cur = v;
    for k in path {
        cur = match cur {
            Value::Object(m) => m.get_mut(k)?,
            Value::Array(a) => a.get_mut(k.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(cur)
}

const SCHEMAS: &[&str] = &[
    "Timeline.1",
    "Timeline.99",
    "Stack.1",
    "Stack.2",
    "Track.1",
    "Track.2",
    "Clip.1",
    "Clip.2",
    "Clip.3",
    "Gap.1",
    "Transition.1",
    "Marker.1",
    "Marker.2",
    "Marker.3",
    "Effect.1",
    "LinearTimeWarp.1",
    "FreezeFrame.1",
    "TimeEffect.1",
    "RationalTime.1",
    "TimeRange.1",
    "TimeRange.2",
    "ExternalReference.1",
    "MissingReference.1",
    "ImageSequenceReference.1",
    "GeneratorReference.1",
    "SerializableCollection.1",
    "UnknownThing.7",
    "",
    "Clip",
    ".1",
    "Clip.-1",
    "Clip.99999999999999999999",
];

fn mutate_json(rng: &mut Rng, seed: &Value) -> Value {
    let mut v = seed.clone();
    for _ in 0..1 + rng.below(3) {
        let mut all = Vec::new();
        paths(&v, &mut Vec::new(), &mut all);
        let path = all[rng.below(all.len())].clone();
        match rng.below(8) {
            0 | 1 => {
                if let Some(n) = node(&mut v, &path) {
                    *n = hostile(rng);
                }
            }
            2 => {
                // remove a key / element
                if let Some((last, parent)) = path.split_last() {
                    match node(&mut v, parent) {
                        Some(Value::Object(m)) => {
                            m.remove(last);
                        }
                        Some(Value::Array(a)) => {
                            if let Ok(i) = last.parse::<usize>()
                                && i < a.len()
                            {
                                a.remove(i);
                            }
                        }
                        _ => {}
                    }
                }
            }
            3 => {
                // other or future schema name
                if let Some(Value::Object(m)) = node(&mut v, &path)
                    && m.contains_key("OTIO_SCHEMA")
                {
                    m.insert("OTIO_SCHEMA".into(), Value::String(SCHEMAS[rng.below(SCHEMAS.len())].into()));
                }
            }
            4 => {
                // swap the type: wrap into an array/object or unwrap
                if let Some(n) = node(&mut v, &path) {
                    let old = n.take();
                    *n = match old {
                        Value::Array(mut a) if !a.is_empty() => a.swap_remove(0),
                        Value::Object(m) if !m.is_empty() => m.into_iter().next().map(|(_, c)| c).unwrap_or(Value::Null),
                        other if rng.chance(2) => Value::Array(vec![other]),
                        other => serde_json::json!({ "x": other }),
                    };
                }
            }
            5 => {
                // duplicate a node next to itself (in an array) or under a new key
                if let Some(copy) = node(&mut v, &path).map(|n| n.clone())
                    && let Some((last, parent)) = path.split_last()
                {
                    match node(&mut v, parent) {
                        Some(Value::Array(a)) => {
                            if let Ok(i) = last.parse::<usize>() {
                                a.insert(i, copy);
                            }
                        }
                        Some(Value::Object(m)) => {
                            m.insert(format!("{last}_copy"), copy);
                        }
                        _ => {}
                    }
                }
            }
            6 => {
                // wrap a node in `depth` nested Stack/Track layers (deep nesting)
                let depth = 1 + rng.below(100);
                if let Some(n) = node(&mut v, &path) {
                    let mut inner = n.take();
                    for d in 0..depth {
                        let schema = if d % 2 == 0 { "Track.1" } else { "Stack.1" };
                        inner = serde_json::json!({"OTIO_SCHEMA": schema, "kind": "Video", "children": [inner]});
                    }
                    *n = inner;
                }
            }
            _ => {
                // a number to a neighbour of itself: off-by-one, sign flip, scale by a huge factor
                if let Some(Value::Number(num)) = node(&mut v, &path).cloned() {
                    let f = num.as_f64().unwrap_or(0.0);
                    let g = match rng.below(4) {
                        0 => f + 1.0,
                        1 => -f,
                        2 => f * 1e300,
                        _ => f / 1e300,
                    };
                    if let (Some(n), Some(g)) = (node(&mut v, &path), serde_json::Number::from_f64(g)) {
                        *n = Value::Number(g);
                    }
                }
            }
        }
    }
    v
}

/// Import (and, when that works, export and import again) one mutant. Returns a description of a panic.
fn exercise(bytes: &[u8]) -> Result<(), String> {
    let run = catch_unwind(AssertUnwindSafe(|| {
        let _ = detect(bytes, Some("otio"));
        let _ = detect(bytes, None);
        if let Ok((imp, _report)) = import(bytes, Format::Otio, Some("/proj")) {
            for &s in &imp.sequences {
                if let Ok((out, _)) = export(&imp.project, s, Format::Otio, &ExportOptions::default()) {
                    let _ = import(&out, Format::Otio, None);
                }
            }
        }
    }));
    run.map_err(|e| {
        e.downcast_ref::<String>().cloned().or_else(|| e.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_else(|| "non-string panic".into())
    })
}

fn run_seed(name: &str, text: &str, seed: u64, count: usize) {
    // The seed itself must be a valid document, or the mutants test nothing.
    let (imp, _) = import(text.as_bytes(), Format::Otio, Some("/proj")).unwrap_or_else(|e| panic!("{name}: the seed does not import: {e}"));
    assert!(!imp.sequences.is_empty(), "{name}: the seed has no sequence");
    let value: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{name}: the seed is not JSON: {e}"));
    let mut rng = Rng(seed);
    let mut failures = Vec::new();
    let (mut ok, mut err) = (0usize, 0usize);
    for i in 0..count {
        let bytes = if rng.chance(2) { mutate_bytes(&mut rng, text.as_bytes()) } else { serde_json::to_vec(&mutate_json(&mut rng, &value)).unwrap() };
        match exercise(&bytes) {
            Ok(()) => {
                if import(&bytes, Format::Otio, None).is_ok() {
                    ok += 1
                } else {
                    err += 1
                }
            }
            Err(msg) => {
                let dump = String::from_utf8_lossy(&bytes);
                let shown: String = dump.chars().take(600).collect();
                failures.push(format!("{name} mutant #{i}: panic: {msg}\n{shown}"));
                if failures.len() >= 5 {
                    break;
                }
            }
        }
    }
    assert!(failures.is_empty(), "{} panic(s) in {count} mutants of {name}:\n{}", failures.len(), failures.join("\n---\n"));
    // Both outcomes must occur, otherwise the mutators are too weak or too strong to exercise the reader.
    assert!(ok > count / 50, "{name}: only {ok} of {count} mutants still import");
    assert!(err > count / 50, "{name}: only {err} of {count} mutants are rejected");
}

#[test]
fn mutated_exporter_output_never_panics() {
    run_seed("exporter", &exported_seed(), 0xC0FFEE, PER_SEED);
}

#[test]
fn mutated_foreign_document_never_panics() {
    run_seed("foreign", &foreign_seed(), 0xF00D, PER_SEED);
}

#[test]
fn mutated_foreign_document_with_other_seed_never_panics() {
    // A second pass over the foreign document with a different stream: JSON-level mutations dominate
    // the reader coverage, and 4000 mutants of one stream leave deep branches untouched.
    run_seed("foreign-2", &foreign_seed(), 0xBADC0DE, PER_SEED);
}

#[test]
fn mutated_oracle_samples_never_panic() {
    let seeds = oracle_seeds();
    for (i, (name, text)) in seeds.iter().enumerate() {
        if import(text.as_bytes(), Format::Otio, Some("/media")).is_err() {
            continue;
        }
        run_seed(name, text, 0x5EED + i as u64, 300);
    }
}
