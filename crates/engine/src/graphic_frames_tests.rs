//! OF-3: the frame sheet shows the frames the monitor renders, and each layout check has a clean
//! and a failing case.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use crate::Session;
use cfa4_project::ClipId;

fn title(text_params: Value) -> (Session, ClipId) {
    let mut s = Session::default();
    s.execute("file.newSequence", json!({"name": "Sheet", "fps": 24, "width": 320, "height": 180, "video": 1, "audio": 1})).unwrap();
    let mut p = json!({"text": "Hello", "size": 30, "seconds": 2.0, "time": 0});
    if let (Some(o), Some(extra)) = (p.as_object_mut(), text_params.as_object()) {
        o.extend(extra.clone());
    }
    let clip = ClipId(s.execute("graphics.newText", p).unwrap()["clip"].as_u64().unwrap());
    (s, clip)
}

fn kinds(s: &mut Session) -> Vec<String> {
    let r = s.execute("graphics.checkLegibility", json!({"markers": false, "titleSafe": false, "minSize": 0, "minContrast": 1, "largeContrast": 1})).unwrap();
    r["issues"].as_array().unwrap().iter().map(|i| i["kind"].as_str().unwrap().to_string()).collect()
}

fn temp(name: &str) -> String {
    std::env::temp_dir().join(format!("cfa4-sheet-{}-{name}.png", std::process::id())).to_string_lossy().into_owned()
}

fn decode(path: &str) -> (usize, Vec<u8>) {
    let img = image::open(path).unwrap().to_rgba8();
    (img.width() as usize, img.into_raw())
}

#[test]
fn each_tile_is_the_rendered_frame_and_the_project_is_untouched() {
    let (mut s, clip) = title(json!({}));
    let before = s.project.clone();
    let path = temp("tiles");
    let r = s.execute("graphics.frameSheet", json!({"clip": clip.0, "count": 3, "columns": 3, "tileWidth": 320, "path": path})).unwrap();
    assert!(Arc::ptr_eq(&before, &s.project), "nothing changed");
    let times: Vec<i64> = r["times"].as_array().unwrap().iter().map(|t| t.as_i64().unwrap()).collect();
    assert_eq!(times.len(), 3);
    let (width, px) = decode(&path);
    let gap = (width - 3 * 320) / 4;
    for (k, t) in times.iter().enumerate() {
        let img = s.render_program_at(1.0, cfa4_time::Tick(*t)).unwrap();
        let want = img.over_black_rgba8();
        let x0 = gap + k * (320 + gap);
        for y in 0..img.h {
            let row = ((gap + y) * width + x0) * 4;
            assert_eq!(&px[row..row + 320 * 4], &want[y * 320 * 4..(y + 1) * 320 * 4], "tile {k}, row {y}");
        }
    }
    let _ = std::fs::remove_file(&path);
}

#[test]
fn bad_requests_are_refused_and_a_cancelled_sheet_stops() {
    let (mut s, clip) = title(json!({}));
    let path = temp("refused");
    for p in [
        json!({"path": path}),
        json!({"clip": clip.0, "count": 65, "path": path}),
        json!({"clip": clip.0, "range": [5, 1], "path": path}),
        json!({"clip": clip.0, "count": 64, "columns": 1, "tileWidth": 4096, "path": path}),
    ] {
        assert!(s.execute("graphics.frameSheet", p.clone()).is_err(), "{p}");
    }
    let stop = Arc::new(AtomicBool::new(true));
    stop.store(true, Ordering::Relaxed);
    let r = cfa4_media::cancel::with_cancel(&stop, || s.execute("graphics.frameSheet", json!({"clip": clip.0, "path": path})));
    assert!(r.is_err_and(|e| e.to_string().contains("cancelled")));
    assert!(!std::path::Path::new(&path).exists());
}

#[test]
fn a_background_sheet_is_a_job() {
    let (mut s, clip) = title(json!({}));
    let path = temp("job");
    let r = s.execute("graphics.frameSheet", json!({"clip": clip.0, "background": true, "path": path})).unwrap();
    let job = s.jobs.iter().find(|j| Some(j.id) == r["job"].as_u64()).unwrap().result.clone();
    for _ in 0..600 {
        if job.lock().unwrap().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(job.lock().unwrap().as_ref().unwrap().is_ok());
    assert!(std::path::Path::new(&path).exists());
    let _ = std::fs::remove_file(&path);
}

#[test]
fn a_clean_title_has_no_layout_problem() {
    let (mut s, _) = title(json!({}));
    assert_eq!(kinds(&mut s), Vec::<String>::new());
}

#[test]
fn text_outside_the_frame_is_reported() {
    let (mut s, _) = title(json!({"position": [300, 90]}));
    assert_eq!(kinds(&mut s), ["offFrame"]);
}

#[test]
fn a_full_paragraph_box_is_reported() {
    let (mut s, clip) = title(json!({}));
    s.execute("graphics.set", json!({"clip": clip.0, "layer": 0, "props": {"text": "one two three four five six seven", "box_width": 80, "box_height": 36}}))
        .unwrap();
    assert!(kinds(&mut s).contains(&"textOverflow".to_string()));
}

#[test]
fn overlapping_texts_and_a_missing_font_are_reported() {
    let (mut s, clip) = title(json!({}));
    s.execute("graphics.newText", json!({"clip": clip.0, "text": "World", "size": 30, "position": [40, 90]})).unwrap();
    s.execute("graphics.set", json!({"clip": clip.0, "layer": 0, "props": {"position": [40, 90]}})).unwrap();
    assert!(kinds(&mut s).contains(&"textOverlap".to_string()));
    s.execute("graphics.set", json!({"clip": clip.0, "layer": 0, "props": {"font": "No Such Family 93"}})).unwrap();
    assert!(kinds(&mut s).contains(&"missingFont".to_string()));
}

#[test]
fn a_media_layer_without_its_file_is_reported() {
    let (mut s, clip) = title(json!({}));
    let item = s.execute("file.newColorMatte", json!({"color": "#ff0000", "seconds": 2.0})).unwrap()["item"].as_u64().unwrap();
    s.execute("graphics.newMedia", json!({"clip": clip.0, "item": item, "size": [40, 40], "position": [200, 40]})).unwrap();
    assert!(!kinds(&mut s).contains(&"missingMedia".to_string()));
    s.edit("Drop item", |p, _| {
        p.items.remove(&cfa4_project::ItemId(item));
        Ok(())
    })
    .unwrap();
    assert!(kinds(&mut s).contains(&"missingMedia".to_string()));
}

/// TASK-CONTROL-CENTER T1: a background frame sheet waits for its turn.
#[test]
fn a_background_sheet_waits_for_the_task_queue() {
    let (mut s, clip) = title(json!({}));
    let path = temp("queued");
    crate::background::starved::waits_cancels_and_runs(&mut s, "graphics.frameSheet", json!({"clip": clip.0, "background": true, "path": path}));
    let _ = std::fs::remove_file(&path);
}
