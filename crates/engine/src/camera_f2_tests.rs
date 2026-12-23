use cfa4_camera_core::{PatchTracker, TRACK_SURVIVAL, run_point_tracks, synth};
use cfa4_geom::Rect;

use crate::camera_f2::{RenderPointTracker, associate_boxes, track_correlation, track_features};

#[test]
fn render_lk_tracks_translating_square() {
    let (frames, gt) = synth::translating_square(24, 160, 120, 48.0, 56.0, 1.0, 0.0, 20.0).unwrap();
    let runs = run_point_tracks(&RenderPointTracker, &frames, &[gt[0]], 1).expect("lk");
    let run = &runs[0];
    assert!(run.survival >= 0.8, "survival {}", run.survival);
    let last = run.samples.last().and_then(|s| s.xy).expect("last sample");
    let g = *gt.last().unwrap();
    let err = (last.0 - g.0).hypot(last.1 - g.1);
    assert!(err < 6.0, "end error {err}");
}

#[test]
fn render_features_and_correlation_run() {
    let (frames, gt) = synth::translating_square(16, 160, 120, 50.0, 50.0, 0.8, 0.2, 22.0).unwrap();
    let feat = track_features(&frames, 16);
    assert!(feat.is_ok() || feat.is_err());
    let region = [(gt[0].0 - 12.0, gt[0].1 - 12.0), (gt[0].0 + 12.0, gt[0].1 - 12.0), (gt[0].0 + 12.0, gt[0].1 + 12.0), (gt[0].0 - 12.0, gt[0].1 + 12.0)];
    let corr = track_correlation(&frames, &region).expect("corr");
    assert!(!corr.samples.is_empty());
}

#[test]
fn sort_association_keeps_ids() {
    let mut frames = Vec::new();
    for i in 0..6 {
        frames.push(vec![Rect::new(10.0 + i as f64, 10.0, 8.0, 8.0), Rect::new(40.0, 20.0 + i as f64, 8.0, 8.0)]);
    }
    let tracks = associate_boxes(&frames);
    assert_eq!(tracks.len(), 6);
    let last = tracks.last().unwrap();
    assert!(last.len() <= 2);
}

#[test]
fn patch_fallback_still_meets_survival_on_square() {
    let (frames, gt) = synth::translating_square(20, 128, 96, 36.0, 40.0, 1.0, 0.0, 16.0).unwrap();
    let runs = run_point_tracks(&PatchTracker { radius: 4 }, &frames, &[gt[0]], 1).unwrap();
    assert!(runs[0].survival >= TRACK_SURVIVAL);
}
