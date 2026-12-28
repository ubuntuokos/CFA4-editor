//! Media files changing on disk while the project is open (Settings ▸ Media ▸ Automatically
//! refresh growing files, `media_watch`): a re-rendered movie is read again (new length, new
//! picture, new identity) without an undo step, a file still being written is tried again, and
//! the background look does the same.

use cfa4_media::DemoScene;
use serde_json::json;

use crate::Session;
use crate::media_test_util::{frame_rgba, make_movie, psnr, session_with, tmp_dir};

const W: u32 = 160;
const H: u32 = 90;

/// Write a movie over `path` so its modification time moves even on coarse file systems.
fn rerender(path: &std::path::Path, scene: DemoScene, frames: i64) {
    std::thread::sleep(std::time::Duration::from_millis(30));
    make_movie(path, scene, W, H, frames);
}

fn refresh(s: &mut Session) -> serde_json::Value {
    s.execute("media.refreshChanged", json!({})).unwrap()
}

/// What frame 3 of a fresh import of `scene` looks like.
fn reference(name: &str, scene: DemoScene, frames: i64) -> Vec<u8> {
    let root = tmp_dir(name);
    let f = root.join("ref.mov");
    make_movie(&f, scene, W, H, frames);
    let (mut r, _, _) = session_with(&[&f]);
    frame_rgba(&mut r, 3, 1.0).2
}

#[test]
fn a_rerendered_movie_is_read_again_without_an_undo_step() {
    let root = tmp_dir("watch-rerender");
    let a = root.join("a.mov");
    make_movie(&a, DemoScene::Aurora, W, H, 12);
    let (mut s, items, _) = session_with(&[&a]);
    let item = items[0];
    let before = frame_rgba(&mut s, 3, 1.0).2;
    let length = s.project.item(item).unwrap().duration();
    s.saved_revision = s.revision;
    let undo = s.history.undo.len();
    // First look: remembered, nothing to read.
    assert_eq!(refresh(&mut s), json!({"refreshed": []}));
    rerender(&a, DemoScene::CityNight, 24);
    assert_eq!(refresh(&mut s), json!({"refreshed": [item.0]}));
    let m = s.project.item(item).unwrap().as_media().unwrap().clone();
    assert_eq!(m.info.duration.0, length.0 * 2, "the new length");
    assert_eq!(m.identity, crate::relink::identity_of(&*s.services, &a.to_string_lossy()).ok(), "relinking compares with the new file");
    let after = frame_rgba(&mut s, 3, 1.0).2;
    assert!(psnr(&after, &reference("watch-rerender-ref", DemoScene::CityNight, 24)) > 40.0, "the new picture");
    assert!(psnr(&after, &before) < 30.0, "not the old one");
    assert_eq!(s.history.undo.len(), undo, "the file changed, not the edit");
    assert!(!s.is_dirty());
    assert_eq!(refresh(&mut s), json!({"refreshed": []}), "acted on once");
}

#[test]
fn a_file_still_being_written_is_tried_again() {
    let root = tmp_dir("watch-partial");
    let a = root.join("a.mov");
    make_movie(&a, DemoScene::Aurora, W, H, 12);
    let (mut s, items, _) = session_with(&[&a]);
    refresh(&mut s);
    // The other app has only written the start of the file so far.
    let full = root.join("full.mov");
    make_movie(&full, DemoScene::CityNight, W, H, 24);
    let bytes = std::fs::read(&full).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(30));
    std::fs::write(&a, &bytes[..64]).unwrap();
    assert_eq!(refresh(&mut s), json!({"refreshed": []}));
    std::thread::sleep(std::time::Duration::from_millis(30));
    std::fs::write(&a, &bytes).unwrap();
    assert_eq!(refresh(&mut s), json!({"refreshed": [items[0].0]}));
}

#[test]
fn a_background_look_reads_changed_media_again() {
    let root = tmp_dir("watch-scan");
    let a = root.join("a.mov");
    make_movie(&a, DemoScene::Aurora, W, H, 12);
    let (mut s, items, _) = session_with(&[&a]);
    let look = |s: &mut Session| {
        s.start_media_scan();
        let t0 = std::time::Instant::now();
        loop {
            if let Some(r) = s.poll_media_scan() {
                return r.unwrap();
            }
            assert!(t0.elapsed().as_secs() < 10, "the look never finished");
            std::thread::yield_now();
        }
    };
    assert_eq!(look(&mut s), json!({"refreshed": []}));
    rerender(&a, DemoScene::CityNight, 24);
    assert_eq!(look(&mut s), json!({"refreshed": [items[0].0]}));
    assert!(s.media_scan.is_none());
}

/// The interface asks on every frame whether there is anything to watch: file media that is not
/// made offline. Generators are not files.
#[test]
fn only_file_media_is_watched() {
    let mut s = Session::default();
    s.execute("file.importDemoFootage", json!({"scene": "Aurora"})).unwrap();
    assert!(!crate::media_watch::has_media_files(&s.project));
    let a = tmp_dir("watch-has-files").join("a.mov");
    make_movie(&a, DemoScene::Aurora, W, H, 12);
    let item = s.execute("file.import", json!({"paths": [a.to_string_lossy()]})).unwrap()["items"][0].as_u64().unwrap();
    assert!(crate::media_watch::has_media_files(&s.project));
    s.execute("media.makeOffline", json!({"items": [item]})).unwrap();
    assert!(!crate::media_watch::has_media_files(&s.project));
}

// ---- IN-2: a file a recorder is still writing (CFA4-TV-INGEST-RUNDOWN-001) ----

/// What frame `frame` of a fresh import of `scene` looks like.
fn reference_at(name: &str, scene: DemoScene, frames: i64, frame: i64) -> Vec<u8> {
    let root = tmp_dir(name);
    let f = root.join("ref.mov");
    make_movie(&f, scene, W, H, frames);
    let (mut r, _, _) = session_with(&[&f]);
    frame_rgba(&mut r, frame, 1.0).2
}

fn tick_of_frame(frame: i64) -> cfa4_time::Tick {
    cfa4_time::FrameRate::FPS_24.tick_of(frame)
}

/// The decoded pixels of source frame `frame` of an item (or the error), for equality checks.
fn source_pixels(s: &Session, item: cfa4_project::ItemId, frame: i64) -> String {
    let src = s.media.cached(item).expect("the item's source is open");
    match src.video_frame(cfa4_media::FrameRequest::full(tick_of_frame(frame))) {
        Ok(f) => format!("{:?}", f.data),
        Err(e) => format!("error: {e}"),
    }
}

/// The same, for a fresh import of `scene`.
fn reference_pixels(name: &str, scene: DemoScene, frames: i64, frame: i64) -> String {
    let root = tmp_dir(name);
    let f = root.join("ref.mov");
    make_movie(&f, scene, W, H, frames);
    let (r, items, _) = session_with(&[&f]);
    source_pixels(&r, items[0], frame)
}

fn not_yet(s: &Session, item: cfa4_project::ItemId, frame: i64) -> bool {
    let src = s.media.cached(item).expect("the item's source is open");
    matches!(src.video_frame(cfa4_media::FrameRequest::full(tick_of_frame(frame))), Err(cfa4_media::MediaError::NotYet(_)))
}

#[test]
fn a_growing_file_is_held_to_the_boundary_and_released_when_the_recording_ends() {
    let root = tmp_dir("watch-growing");
    let a = root.join("a.mov");
    let path = a.to_string_lossy().into_owned();
    make_movie(&a, DemoScene::Aurora, W, H, 12);
    let (mut s, items, _) = session_with(&[&a]);
    let item = items[0];
    s.saved_revision = s.revision;
    let undo = s.history.undo.len();

    // The recorder has written nothing durably yet: nothing of the file may be shown.
    let extent = cfa4_ingest::SharedExtent::new();
    assert_eq!(s.follow_growing(&path, extent.clone()).unwrap(), json!({"refreshed": [item.0]}));
    assert!(not_yet(&s, item, 3));
    let ref12 = reference_at("watch-growing-ref12", DemoScene::Aurora, 12, 3);
    let shown = frame_rgba(&mut s, 3, 1.0).2;
    assert!(psnr(&shown, &ref12) < 30.0, "no picture invented for a frame that is not durable");

    // The recorder reports 12 frames durable: they are served, and the render sees it at once.
    extent.publish(tick_of_frame(12), 12);
    assert!(!not_yet(&s, item, 3));
    assert!(psnr(&frame_rgba(&mut s, 3, 1.0).2, &ref12) > 40.0);

    // The file grows to 24 frames; only 18 are durable.
    rerender(&a, DemoScene::Aurora, 24);
    extent.publish(tick_of_frame(18), 18);
    assert_eq!(refresh(&mut s), json!({"refreshed": [item.0]}));
    assert_eq!(s.project.item(item).unwrap().duration().0, tick_of_frame(24).0, "the new length");
    let ref24_3 = reference_at("watch-growing-ref24a", DemoScene::Aurora, 24, 3);
    let ref24_15 = reference_pixels("watch-growing-ref24b", DemoScene::Aurora, 24, 15);
    let ref24_20 = reference_pixels("watch-growing-ref24c", DemoScene::Aurora, 24, 20);
    assert!(psnr(&frame_rgba(&mut s, 3, 1.0).2, &ref24_3) > 40.0, "frames inside the boundary are the same after growth");
    // (the clips already on the timeline keep their length: growing the edit is an edit, not a refresh)
    assert_eq!(source_pixels(&s, item, 15), ref24_15, "the new frames are the file's own");
    assert!(not_yet(&s, item, 20));
    assert_ne!(source_pixels(&s, item, 20), ref24_20, "past the boundary nothing is invented");

    // The recording is finalized: the final file is read as it is, with no boundary.
    assert_eq!(s.finish_growing(&path).unwrap(), json!({"refreshed": [item.0]}));
    assert!(s.growing.is_empty());
    assert!(!not_yet(&s, item, 20));
    assert_eq!(source_pixels(&s, item, 20), ref24_20);
    assert_eq!(s.history.undo.len(), undo, "the file changed, not the edit");
    assert!(!s.is_dirty());
    assert_eq!(s.finish_growing(&path).unwrap(), json!({"refreshed": []}), "nothing to finish twice");
}

#[test]
fn a_file_imported_while_it_is_written_is_held_at_the_first_look() {
    let root = tmp_dir("watch-growing-import");
    let a = root.join("a.mov");
    let path = a.to_string_lossy().into_owned();
    make_movie(&a, DemoScene::Aurora, W, H, 12);
    // The recorder registers the file before the project has it.
    let mut s = Session::default();
    let extent = cfa4_ingest::SharedExtent::new();
    s.growing_for_test(&path, extent.clone());
    let r = s.execute("file.import", json!({"paths": [path.clone()]})).unwrap();
    let item = cfa4_project::ItemId(r["items"][0].as_u64().unwrap());
    // Remembered on the first look, but a file being written is read again then, held to the boundary.
    assert_eq!(refresh(&mut s), json!({"refreshed": [item.0]}));
    assert!(not_yet(&s, item, 3));
    extent.publish(tick_of_frame(12), 12);
    assert!(!not_yet(&s, item, 3));
}
