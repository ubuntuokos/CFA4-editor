//! Several cut ranges in one `export.plan` / `export.start` (K1 of CFA4-LOSSLESS-MEDIA-TOOLS-001):
//! one verified file per range, everything planned before anything is written.

use serde_json::{Value, json};

use crate::smart_cut_tests::{frame, session};

fn range(a: i64, b: i64) -> Value {
    json!({"in": frame(a), "out": frame(b)})
}

#[test]
fn plan_reports_every_range_and_the_totals() {
    let (mut s, _) = session();
    let r = s.execute("export.plan", json!({"path": "clip.mp4", "ranges": [range(0, 10), range(20, 40)]})).unwrap();
    let ranges = r["ranges"].as_array().unwrap();
    assert_eq!(ranges.len(), 2);
    assert_eq!(ranges[0]["range"], 1);
    assert_eq!(ranges[1]["summary"]["copiedFrames"], 20);
    assert_eq!(r["summary"], json!({"ranges": 2, "lossless": true, "requiresConfirmation": false, "copiedFrames": 30, "reencodedFrames": 0}));
    assert_eq!(r["problems"], json!([]));
}

#[test]
fn start_writes_one_verified_file_per_range() {
    let (mut s, files) = session();
    let r = s
        .execute(
            "export.start",
            json!({"path": "clip.mp4", "output": "out/{n}-{name}.mp4", "ranges": [
                {"in": frame(0), "out": frame(10), "name": "intro"},
                {"in": frame(20), "out": frame(30), "name": "../a/b"},
                {"in": frame(30), "out": frame(40), "output": "own.mov"},
            ]}),
        )
        .unwrap();
    assert_eq!(r["verified"], true);
    let outputs: Vec<&str> = r["ranges"].as_array().unwrap().iter().map(|x| x["output"].as_str().unwrap()).collect();
    // a name never leaves its path component
    assert_eq!(outputs, ["out/1-intro.mp4", "out/2-_a_b.mp4", "own.mov"]);
    let written = files.0.lock().unwrap();
    for o in outputs {
        assert!(written.get(o).is_some_and(|b| b.len() > 100), "{o} was not written");
    }
}

#[test]
fn a_range_that_cannot_run_stops_the_batch_before_anything_is_written() {
    let (mut s, files) = session();
    // the second range starts mid-GOP: refused in GOP-boundary mode
    let e = s.execute("export.start", json!({"path": "clip.mp4", "output": "o{n}.mp4", "ranges": [range(0, 10), range(5, 30)]})).unwrap_err().to_string();
    assert!(e.contains("range 2"), "{e}");
    let written = files.0.lock().unwrap();
    assert!(!written.contains_key("o1.mp4"), "nothing may be written when a range is refused");
}

#[test]
fn re_encoding_ranges_need_one_confirmation_for_the_batch() {
    let (mut s, files) = session();
    let mut p = json!({"path": "clip.mp4", "output": "c{n}.mp4", "mode": "frame-accurate", "ranges": [range(0, 10), range(5, 30)]});
    let e = s.execute("export.start", p.clone()).unwrap_err().to_string();
    assert!(e.contains("confirm") && e.contains("ranges 2"), "{e}");
    assert!(!files.0.lock().unwrap().contains_key("c1.mp4"));
    p["confirm"] = json!(true);
    let r = s.execute("export.start", p).unwrap();
    assert_eq!(r["ranges"].as_array().unwrap().len(), 2);
    assert!(r["summary"]["reencodedFrames"].as_u64().unwrap() > 0);
    let written = files.0.lock().unwrap();
    assert!(written.contains_key("c1.mp4") && written.contains_key("c2.mp4"));
}

#[test]
fn bad_range_lists_are_refused() {
    let (mut s, _) = session();
    let cases = [
        json!({"path": "clip.mp4", "output": "x{n}.mp4", "ranges": []}),
        json!({"path": "clip.mp4", "output": "x{n}.mp4", "ranges": "0-10"}),
        json!({"path": "clip.mp4", "output": "x{n}.mp4", "ranges": [42]}),
        json!({"path": "clip.mp4", "output": "x{n}.mp4", "ranges": [{"in": frame(0)}]}),
        json!({"path": "clip.mp4", "output": "x{n}.mp4", "ranges": [{"in": frame(0), "out": frame(10), "name": 7}]}),
        // two ranges, one output without {n}
        json!({"path": "clip.mp4", "output": "same.mp4", "ranges": [range(0, 10), range(10, 20)]}),
        // two ranges written to one file
        json!({"path": "clip.mp4", "ranges": [{"in": frame(0), "out": frame(10), "output": "a.mp4"}, {"in": frame(10), "out": frame(20), "output": "a.mp4"}]}),
        // no output at all
        json!({"path": "clip.mp4", "ranges": [range(0, 10)]}),
        // ranges are for a source, not for the timeline
        json!({"scope": "timeline", "output": "x{n}.mp4", "ranges": [range(0, 10)]}),
    ];
    for p in cases {
        assert!(s.execute("export.start", p.clone()).is_err(), "accepted: {p}");
    }
    let too_many: Vec<Value> = (0..=crate::smart_cut_ranges::MAX_RANGES).map(|_| range(0, 10)).collect();
    let e = s.execute("export.plan", json!({"path": "clip.mp4", "ranges": too_many})).unwrap_err().to_string();
    assert!(e.contains("at most"), "{e}");
}

#[test]
fn hostile_range_values_never_panic() {
    let (mut s, _) = session();
    let values = [json!(null), json!(-1), json!(u64::MAX), json!("x"), json!({"frame": -5}), json!({"seconds": 1e300}), json!([1, 2])];
    for a in &values {
        for b in &values {
            let p = json!({"path": "clip.mp4", "output": "h{n}.mp4", "ranges": [{"in": a, "out": b, "name": "\u{0}/.."}]});
            let _ = s.execute("export.plan", p.clone());
            let _ = s.execute("export.start", p);
        }
    }
}

/// §7 of the plan: an existing output is replaced only on `"overwrite": true`, and a batch that
/// would replace one writes nothing.
#[test]
fn an_existing_output_needs_overwrite_and_a_batch_writes_nothing_without_it() {
    let (mut s, files) = session();
    files.0.lock().unwrap().insert("o2.mp4".into(), b"precious".to_vec());
    let p = json!({"path": "clip.mp4", "output": "o{n}.mp4", "ranges": [range(0, 10), range(20, 30)]});
    let e = s.execute("export.start", p.clone()).unwrap_err().to_string();
    assert!(e.contains("o2.mp4 already exists") && e.contains("overwrite") && e.contains("nothing was written"), "{e}");
    assert!(!files.0.lock().unwrap().contains_key("o1.mp4"), "the first range must not be written");
    assert_eq!(files.0.lock().unwrap()["o2.mp4"], b"precious");
    // one range and the single-range path say the same
    let one = json!({"path": "clip.mp4", "in": frame(0), "out": frame(10), "output": "o2.mp4"});
    assert!(s.execute("export.start", one.clone()).unwrap_err().to_string().contains("already exists"));
    assert_eq!(files.0.lock().unwrap()["o2.mp4"], b"precious");
    // with overwrite it is replaced
    let mut q = p;
    q["overwrite"] = json!(true);
    s.execute("export.start", q).unwrap();
    assert!(files.0.lock().unwrap()["o2.mp4"].len() > 100);
    let mut one = one;
    one["overwrite"] = json!(true);
    s.execute("export.start", one).unwrap();
}

/// K1: `joinOutput` writes one more file that plays the ranges back to back, every sample of every
/// range in it, video and audio.
#[test]
fn join_output_plays_the_ranges_back_to_back() {
    let (mut s, files) = session();
    files.0.lock().unwrap().insert("av.mp4".into(), crate::smart_cut_tests::av_mp4());
    let r =
        s.execute("export.start", json!({"path": "av.mp4", "output": "p{n}.mp4", "joinOutput": "all.mp4", "ranges": [range(10, 20), range(30, 40)]})).unwrap();
    assert_eq!(r["joined"]["verified"], true, "{}", r["joined"]);
    assert_eq!(r["joined"]["parts"], 2);
    let get = |name: &str| files.0.lock().unwrap().get(name).cloned().unwrap();
    let (p1, p2, all) = (get("p1.mp4"), get("p2.mp4"), get("all.mp4"));
    let (f1, f2, fa) = (cfa4_isobmff::open(p1.as_slice()).unwrap(), cfa4_isobmff::open(p2.as_slice()).unwrap(), cfa4_isobmff::open(all.as_slice()).unwrap());
    assert_eq!(fa.tracks.len(), 3, "video, AAC and PCM");
    for t in 0..3 {
        let n = |f: &cfa4_isobmff::Mp4File| f.tracks[t].samples.len();
        assert_eq!(n(&fa), n(&f1) + n(&f2), "track {t}");
        let ticks = |f: &cfa4_isobmff::Mp4File| f.tracks[t].samples.iter().map(|s| u64::from(s.duration)).sum::<u64>();
        assert_eq!(ticks(&fa), ticks(&f1) + ticks(&f2), "track {t}");
    }
    // the video of the joined file is 20 pictures, the two ranges' payloads in order
    assert_eq!(fa.tracks[0].samples.len(), 20);
    // ffprobe, the external oracle, counts the same pictures and finds no error in the file
    if let Some(ffprobe) = cfa4_testkit::ffprobe_or_skip("joined smart cut") {
        let dir = std::env::temp_dir().join(format!("fc-join-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("all.mp4");
        std::fs::write(&path, &all).unwrap();
        let out = std::process::Command::new(ffprobe)
            .args(["-v", "error", "-count_packets", "-select_streams", "v:0", "-show_entries", "stream=nb_read_packets", "-of", "csv=p=0"])
            .arg(&path)
            .output()
            .unwrap();
        // (the fixture's AAC payload is synthetic, so ffprobe may grumble about it on stderr)
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "20");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_join_that_cannot_run_refuses_before_anything_is_written() {
    let (mut s, files) = session();
    let ranges = json!([range(0, 10), range(20, 30)]);
    let run = |s: &mut crate::Session, extra: Value| {
        let mut p = json!({"path": "clip.mp4", "output": "o{n}.mp4", "ranges": ranges});
        for (k, v) in extra.as_object().unwrap() {
            p[k] = v.clone();
        }
        s.execute("export.start", p).unwrap_err().to_string()
    };
    assert!(run(&mut s, json!({"joinOutput": "all.mkv"})).contains(".mp4"));
    assert!(run(&mut s, json!({"joinOutput": "o1.mp4"})).contains("differ"));
    assert!(run(&mut s, json!({"joinOutput": "clip.mp4", "overwrite": true})).contains("source file"));
    assert!(run(&mut s, json!({"joinOutput": 5})).contains("file name"));
    assert!(files.0.lock().unwrap().keys().all(|k| k == "clip.mp4"), "nothing may be written: {:?}", files.0.lock().unwrap().keys().collect::<Vec<_>>());
}
