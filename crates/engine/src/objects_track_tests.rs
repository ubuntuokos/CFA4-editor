use serde_json::json;

use crate::Session;
use crate::masks_tests::{texture, tracking_session, truth};
use cfa4_geom::{Rect, Vec2};
use cfa4_project::ItemId;
use cfa4_project::object::{ObjectId, ObjectSample, ObjectSource, ObjectTrack};
use cfa4_time::{FrameRate, Tick};

const RATE: FrameRate = FrameRate::FPS_24;

/// An object with one manual box around the disc at `frame`; returns (item, object id).
fn with_object(s: &mut Session, frame: i64, half: f64) -> (ItemId, u64) {
    let item = s.active_sequence().unwrap().video_tracks[0].items[0].item;
    let c = truth(frame as f64).apply(Vec2::ZERO);
    let id = s
        .edit("Create Object", move |pr, _| {
            let id = ObjectId(pr.alloc_id());
            let mut t = ObjectTrack::new(id, "Disc", ObjectSource::Manual);
            t.insert_sample(ObjectSample {
                time: RATE.tick_of(frame),
                bbox: Rect::new(c.x - half, c.y - half, 2.0 * half, 2.0 * half),
                score: 1.0,
                mask: None,
            })
            .unwrap();
            pr.objects.entry(item).or_default().push(t);
            Ok(id.0)
        })
        .unwrap();
    (item, id)
}

fn centre(r: &Rect) -> Vec2 {
    Vec2::new(r.x + r.w / 2.0, r.y + r.h / 2.0)
}

fn samples(s: &Session, id: u64) -> Vec<ObjectSample> {
    s.project.objects.values().flatten().find(|t| t.id.0 == id).unwrap().samples().to_vec()
}

/// The template tracker follows position only: the disc here also turns, so it is followed for
/// the first frames and then the job ends with a "lost track" message (and keeps what it found).
#[test]
fn the_template_tracker_follows_until_the_picture_no_longer_matches() {
    let (mut s, _) = tracking_session();
    let (_, id) = with_object(&mut s, 10, 40.0);
    let r = s.execute("objects.track", json!({"id": id, "frames": 10, "wait": true, "tracker": "template"})).unwrap();
    assert_eq!(r["frames"], 10);
    assert!(s.object_jobs.is_empty());
    let v = samples(&s, id);
    assert!(v.len() >= 3, "followed at least two frames, got {}", v.len() - 1);
    for x in &v {
        let f = RATE.frame_at(x.time) as f64;
        let err = (centre(&x.bbox) - truth(f).apply(Vec2::ZERO)).length();
        assert!(err < 3.0, "frame {f}: centre error {err} px");
    }
    let status = r["status"].to_string();
    assert!(status.contains("lost track") || v.len() == 11, "{status}");
    // masks accept the name too, and an unknown one is an error that lists the choices
    s.execute("masks.set", json!({"tracker": "template"})).ok();
    let e = s.execute("objects.track", json!({"id": id, "tracker": "sideways"})).unwrap_err().to_string();
    assert!(e.contains("template"), "{e}");
}

#[test]
fn a_box_follows_known_motion_forward_and_backward() {
    for tracker in ["points", "correlation"] {
        let (mut s, _) = tracking_session();
        let (_, id) = with_object(&mut s, 10, 40.0);
        let r = s.execute("objects.track", json!({"id": id, "frames": 10, "wait": true, "tracker": tracker})).unwrap();
        assert_eq!(r["frames"], 10);
        assert!(s.object_jobs.is_empty());
        s.execute("objects.track", json!({"id": id, "direction": "backward", "frames": 6, "mediaTime": RATE.tick_of(10).0, "wait": true, "tracker": tracker}))
            .unwrap();
        let v = samples(&s, id);
        assert_eq!(v.len(), 17, "frames 4..=20 with {tracker}");
        let mut worst = 0.0f64;
        for x in &v {
            let f = RATE.frame_at(x.time) as f64;
            worst = worst.max((centre(&x.bbox) - truth(f).apply(Vec2::ZERO)).length());
        }
        eprintln!("object tracking ({tracker}): max centre error {worst:.3} px");
        assert!(worst < 3.0, "{tracker}: centre error {worst} px");
        let h = s.execute("history.list", json!({})).unwrap();
        let undo: Vec<&str> = h["undo"].as_array().unwrap().iter().filter_map(|v| v.as_str()).collect();
        assert_eq!(&undo[undo.len() - 2..], ["Track Object", "Track Object"], "{undo:?}");
        s.undo();
        s.undo();
        assert_eq!(samples(&s, id).len(), 1);
    }
}

#[test]
fn tracking_runs_in_the_background_and_can_be_cancelled() {
    let (mut s, _) = tracking_session();
    let (_, id) = with_object(&mut s, 10, 40.0);
    let r = s.execute("objects.track", json!({"id": id})).unwrap();
    let job = r["job"].as_u64().unwrap();
    assert_eq!(r["frames"], 37);
    assert!(s.execute("objects.track", json!({"id": id})).is_err(), "one job per object");
    s.execute("jobs.cancel", json!({"job": job})).unwrap();
    let t0 = std::time::Instant::now();
    while !s.object_jobs.is_empty() && t0.elapsed().as_secs() < 60 {
        s.poll_persistence();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(s.object_jobs.is_empty());
}

#[test]
fn hostile_parameters_are_refused() {
    let (mut s, _) = tracking_session();
    let (_, id) = with_object(&mut s, 10, 40.0);
    for p in [
        json!({}),
        json!({"id": "x"}),
        json!({"id": 424242}),
        json!({"id": id, "direction": "sideways"}),
        json!({"id": id, "method": "spin"}),
        json!({"id": id, "tracker": "magic"}),
        json!({"id": id, "frames": -1}),
        json!({"id": id, "frames": "all"}),
        json!({"id": id, "frames": 0}),
        json!({"id": id, "mediaTime": "now"}),
    ] {
        assert!(s.execute("objects.track", p.clone()).is_err(), "{p}");
    }
    assert!(s.object_jobs.is_empty());
    assert_eq!(samples(&s, id).len(), 1);
    // an object with no box cannot start
    let item = s.active_sequence().unwrap().video_tracks[0].items[0].item;
    let empty = s
        .edit("x", move |pr, _| {
            let id = ObjectId(pr.alloc_id());
            pr.objects.entry(item).or_default().push(ObjectTrack::new(id, "Empty", ObjectSource::Manual));
            Ok(id.0)
        })
        .unwrap();
    assert!(s.execute("objects.track", json!({"id": empty})).is_err());
    let _ = Tick::ZERO;
}

// ---- OSR-6 (CFA4-OPENSHOT-ELEMZES-002 §6.1): the analysis resolution does not change the unit ----

/// The `Moving` clip at 1920×1440 (6 × the 320×240 pose): a source this wide is tracked on a
/// 960-px-wide proxy (`TRACK_MAX_WIDTH`), so the analysis picture is half the source size.
struct WideMoving {
    info: cfa4_media::MediaInfo,
}

const WIDE: f64 = 6.0;

impl cfa4_media::MediaSource for WideMoving {
    fn info(&self) -> &cfa4_media::MediaInfo {
        &self.info
    }
    fn video_frame(&self, req: cfa4_media::FrameRequest) -> cfa4_media::Result<std::sync::Arc<cfa4_frame::VideoFrame>> {
        let k = RATE.frame_at(req.time) as f64;
        let inv = truth(k).inverse().unwrap();
        let s = f64::from(req.scale.clamp(0.05, 1.0));
        let (w, h) = ((1920.0 * s).round() as usize, (1440.0 * s).round() as usize);
        let mut px = vec![0u8; w * h * 4];
        for y in 0..h {
            for x in 0..w {
                // frame pixel → source pixel → the 320×240 space the pose is defined in
                let p = Vec2::new((x as f64 + 0.5) / s / WIDE, (y as f64 + 0.5) / s / WIDE);
                let o = inv.apply(p);
                let v = if o.length() < 70.0 { texture(o.x + 200.0, o.y + 300.0) } else { 0.25 + 0.1 * texture(p.x * 0.5 + 900.0, p.y * 0.5) };
                let b = (v * 255.0).round() as u8;
                px[(y * w + x) * 4..][..4].copy_from_slice(&[b, b, b, 255]);
            }
        }
        Ok(std::sync::Arc::new(cfa4_frame::VideoFrame::rgba8(w as u32, h as u32, px)))
    }
    fn audio(&self, _start: i64, frames: usize, sample_rate: u32) -> cfa4_media::Result<cfa4_frame::AudioBuffer> {
        Ok(cfa4_frame::AudioBuffer::silence(sample_rate, 2, frames))
    }
}

/// A tracked box is in the source's own pixels, also when the analysis ran on a smaller picture:
/// its size and position are those of the 1920×1440 source, not of the 960×720 proxy.
#[test]
fn a_box_tracked_on_a_smaller_picture_is_in_source_pixels() {
    let (mut s, _) = tracking_session();
    let item = s.active_sequence().unwrap().video_tracks[0].items[0].item;
    let g = cfa4_media::generators::GeneratorSource::new(cfa4_media::Generator::ColorMatte { color: [0.5, 0.5, 0.5, 1.0] }, 1920, 1440, RATE, RATE.tick_of(48));
    let info = cfa4_media::MediaSource::info(&g).clone();
    s.media.insert(item, std::sync::Arc::new(WideMoving { info: info.clone() }));
    let mut p = (*s.project).clone();
    if let Some(cfa4_project::ItemKind::Media(m)) = p.items.get_mut(&item).map(|i| &mut i.kind) {
        m.info = info;
    }
    s.project = std::sync::Arc::new(p);
    assert_eq!(cfa4_render::source_size(&s.project, item), Some((1920, 1440)));

    let half = 40.0 * WIDE;
    let c0 = truth(10.0).apply(Vec2::ZERO) * WIDE;
    let id = s
        .edit("Create Object", move |pr, _| {
            let id = ObjectId(pr.alloc_id());
            let mut t = ObjectTrack::new(id, "Disc", ObjectSource::Manual);
            t.insert_sample(ObjectSample { time: RATE.tick_of(10), bbox: Rect::new(c0.x - half, c0.y - half, 2.0 * half, 2.0 * half), score: 1.0, mask: None })
                .unwrap();
            pr.objects.entry(item).or_default().push(t);
            Ok(id.0)
        })
        .unwrap();
    let r = s.execute("objects.track", json!({"id": id, "frames": 8, "wait": true, "tracker": "points"})).unwrap();
    assert_eq!(r["frames"], 8);
    let v = samples(&s, id);
    assert!(v.len() >= 5, "tracked frames: {}", v.len() - 1);
    for x in &v {
        let f = RATE.frame_at(x.time) as f64;
        let want = truth(f).apply(Vec2::ZERO) * WIDE;
        let err = (centre(&x.bbox) - want).length();
        // the unit is under test, not the tracker's accuracy (on this smooth, oversampled picture the
        // points tracker lags behind the motion): a box left in proxy pixels, or scaled the wrong way,
        // is off by more than half its own size within a few frames
        assert!(err < half, "frame {f}: centre error {err} source px");
        // a box left in proxy pixels would be about half this size
        assert!(x.bbox.w > 0.8 * 2.0 * half && x.bbox.w < 1.6 * 2.0 * half, "frame {f}: width {} is not in source pixels", x.bbox.w);
    }
}
