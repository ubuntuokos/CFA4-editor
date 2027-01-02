use super::*;

fn level<'a>(stride: usize, cols: usize, rows: usize, cls: &'a [f32], obj: &'a [f32], bbox: &'a [f32], kps: &'a [f32]) -> Level<'a> {
    Level { stride, cols, rows, cls, obj, bbox, kps }
}

#[test]
fn decode_reads_the_cell_offsets_in_stride_units() {
    // 2 × 2 cells at stride 8; only cell (col 1, row 1) is a face
    let cls = [0.0, 0.0, 0.0, 0.81];
    let obj = [0.0, 0.0, 0.0, 1.0];
    let mut bbox = [0.0f32; 16];
    // centre offset (0.5, 0.25) cells, width e^1 and height e^0 strides
    bbox[12..16].copy_from_slice(&[0.5, 0.25, 1.0, 0.0]);
    let mut kps = [0.0f32; 40];
    kps[30..40].copy_from_slice(&[0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 0.0, 1.0, 1.0, 1.0]);
    let faces = decode(&[level(8, 2, 2, &cls, &obj, &bbox, &kps)], 0.6);
    assert_eq!(faces.len(), 1);
    let f = faces[0];
    assert!((f.score - 0.9).abs() < 1e-6, "sqrt(cls × obj)");
    let (cx, cy) = f.center();
    assert!((cx - 12.0).abs() < 1e-4 && (cy - 10.0).abs() < 1e-4, "{cx} {cy}");
    assert!((f.w - std::f32::consts::E * 8.0).abs() < 1e-3 && (f.h - 8.0).abs() < 1e-4);
    assert_eq!(f.landmarks[0], [8.0, 8.0]);
    assert_eq!(f.landmarks[4], [16.0, 16.0]);
    // below the threshold: nothing
    assert!(decode(&[level(8, 2, 2, &cls, &obj, &bbox, &kps)], 0.95).is_empty());
}

#[test]
fn decode_survives_hostile_outputs() {
    // short arrays, NaN and huge values, zero columns: no panic, no non-finite box
    let nan = [f32::NAN; 4];
    let huge = [f32::MAX; 40];
    for l in [
        level(8, 2, 2, &[1.0; 4], &[1.0; 4], &[0.0; 3], &[0.0; 2]),
        level(8, 2, 2, &nan, &nan, &huge, &huge),
        level(8, 2, 2, &[1.0; 4], &[1.0; 4], &huge, &huge),
        level(8, 0, 5, &[1.0; 4], &[1.0; 4], &huge, &huge),
        level(8, usize::MAX, usize::MAX, &[1.0; 4], &[1.0; 4], &[0.0; 16], &[0.0; 40]),
    ] {
        for f in decode(&[l], 0.5) {
            assert!([f.x, f.y, f.w, f.h, f.score].iter().all(|v| v.is_finite()), "{f:?}");
        }
    }
}

fn face(x: f32, y: f32, w: f32, score: f32) -> Face {
    Face { x, y, w, h: w, score, landmarks: [[0.0; 2]; 5] }
}

#[test]
fn nms_keeps_the_best_of_overlapping_boxes() {
    let faces = vec![face(0.0, 0.0, 10.0, 0.7), face(1.0, 1.0, 10.0, 0.9), face(50.0, 50.0, 10.0, 0.8)];
    let kept = nms(faces, NMS_IOU);
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].score, 0.9);
    assert_eq!(kept[1].score, 0.8);
    // bounded: a picture full of separate faces keeps at most MAX_FACES
    let many: Vec<Face> = (0..500).map(|i| face(i as f32 * 20.0, 0.0, 10.0, 0.9)).collect();
    assert_eq!(nms(many, NMS_IOU).len(), MAX_FACES);
}

#[test]
fn pick_follows_size_side_and_score() {
    let faces = [face(10.0, 0.0, 20.0, 0.9), face(100.0, 0.0, 40.0, 0.8), face(200.0, 0.0, 10.0, 0.95)];
    assert_eq!(pick(&faces, Pick::Largest).map(|f| f.x), Some(100.0));
    assert_eq!(pick(&faces, Pick::Leftmost).map(|f| f.x), Some(10.0));
    assert_eq!(pick(&faces, Pick::Rightmost).map(|f| f.x), Some(200.0));
    assert_eq!(pick(&[], Pick::Largest), None);
    assert_eq!(Pick::from_index(1), Pick::Leftmost);
    assert_eq!(Pick::from_index(2), Pick::Rightmost);
    assert_eq!(Pick::from_index(99), Pick::Largest);
}

#[test]
fn the_model_record_is_pinned() {
    assert_eq!(MODEL.files.len(), 1);
    let f = MODEL.files[0];
    // a commit, never a branch (R5.11 spirit: no moving targets)
    assert!(f.url.contains("/dca340aa082c71081a68d17db8e58b33a58a914b/"), "{}", f.url);
    assert_eq!(f.sha256.len(), 64);
    assert!(MODEL.license.starts_with("BSD-3-Clause"));
    assert_eq!(MODEL.size(), f.size);
}

#[test]
fn a_missing_or_modified_model_is_not_installed() {
    let dir = std::env::temp_dir().join(format!("cfa4-face-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!installed(&dir));
    std::fs::create_dir_all(model_dir(&dir)).unwrap();
    // right size, wrong content
    std::fs::write(model_dir(&dir).join(FILE.name), vec![0u8; FILE.size as usize]).unwrap();
    assert!(!installed(&dir));
    let _ = std::fs::remove_dir_all(&dir);
}

/// End to end with the real model: `CFA4_YUNET_MODEL` names the downloaded `yunet_n_dynamic.onnx`, else it
/// is `$CFA4_MODELS_DIR/yunet/` (default `/opt/AI-modells/CFA4`, the shared test-model folder). The model is
/// never committed; without it the test says so and passes.
#[cfg(feature = "yunet")]
#[test]
fn the_model_runs_and_finds_no_face_in_a_flat_picture() {
    let shared = std::env::var_os("CFA4_MODELS_DIR").map_or_else(|| std::path::PathBuf::from("/opt/AI-modells/CFA4"), std::path::PathBuf::from);
    let Some(path) = std::env::var_os("CFA4_YUNET_MODEL")
        .map(std::path::PathBuf::from)
        .or_else(|| MODEL.files.first().map(|f| model_dir(&shared).join(f.name)).filter(|p| p.is_file()))
    else {
        eprintln!("skipped: no YuNet model in {} (or set CFA4_YUNET_MODEL)", shared.display());
        return;
    };
    let net = YuNet::from_file(std::path::Path::new(&path)).expect("the model loads");
    // a grey gradient (what an ffmpeg test source without people looks like): no face
    let (w, h) = (100, 70);
    let rgb: Vec<u8> = (0..w * h).flat_map(|i| [(i % w * 2) as u8, 128, (i / w * 3) as u8]).collect();
    assert!(net.detect(&rgb, w, h).expect("runs on a size that is not a multiple of 32").is_empty());
    // hostile sizes are refused, not run
    assert!(net.detect(&rgb, 0, h).is_err());
    assert!(net.detect(&rgb, w + 1, h).is_err());
    assert!(net.detect(&[], 5000, 5000).is_err());
}
