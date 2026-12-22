//! CA4 acceptance: viewfinder, shots, continuity, units, PDF/CSV/JSON, schema compatibility.

use cfa4_camera_apps::checks::run_checks;
use cfa4_camera_apps::csv::{export_csv, import_csv_shots};
use cfa4_camera_apps::mark::{CameraMarkProject, MarkBlocking, MarkCamera, MarkMarker, MarkMarkerKind, MarkShot};
use cfa4_camera_apps::pdf::inspect_pdf;
use cfa4_camera_apps::png::looks_like_png;
use cfa4_camera_apps::report::{animatics_manifest, export_pdf};
use cfa4_camera_apps::viewfinder::{PreviewRequest, preview};
use cfa4_camera_apps::{CameraProject, feet_to_metres, metres_to_feet};
use cfa4_time::Tick;

fn ids() -> impl FnMut() -> u64 {
    let mut n = 1u64;
    move || {
        let id = n;
        n += 1;
        id
    }
}

fn stage() -> (CameraMarkProject, u64, u64, u64) {
    let mut mark = CameraMarkProject::default();
    let mut alloc = ids();
    let plan = mark.add_plan("Stage".into(), None, Some(20.0), Some(12.0), &mut alloc).unwrap();
    let cam_a =
        mark.add_camera(MarkCamera { plan_id: plan, name: "A".into(), x_m: 4.0, y_m: 2.0, heading_deg: 90.0, ..MarkCamera::default() }, &mut alloc).unwrap();
    let actor1 = mark
        .add_marker(MarkMarker { plan_id: plan, kind: MarkMarkerKind::Actor, name: "Lead".into(), x_m: 8.0, y_m: 6.0, ..MarkMarker::default() }, &mut alloc)
        .unwrap();
    let actor2 = mark
        .add_marker(MarkMarker { plan_id: plan, kind: MarkMarkerKind::Actor, name: "Partner".into(), x_m: 10.0, y_m: 6.0, ..MarkMarker::default() }, &mut alloc)
        .unwrap();
    (mark, cam_a, actor1, actor2)
}

#[test]
fn unit_round_trip_error_stays_within_one_thousandth() {
    for metres in [0.001, 0.3048, 1.0, 12.5, 100.0, 1234.567] {
        let feet = metres_to_feet(metres).unwrap();
        let back = feet_to_metres(feet).unwrap();
        let err = (back - metres).abs() / metres;
        assert!(err <= 0.001, "round-trip error {err} for {metres} m");
    }
}

#[test]
fn viewfinder_preview_is_deterministic_and_syncs_fov() {
    let (mark, cam, _, _) = stage();
    let cameras = CameraProject::default();
    let req = PreviewRequest { camera_mark_id: cam, include_png: true, width: Some(160), height: Some(90), ..PreviewRequest::default() };
    let a = preview(&mark, &cameras, &req).unwrap();
    let b = preview(&mark, &cameras, &req).unwrap();
    assert_eq!(a, b);
    assert!((a.hfov_deg - 39.5978).abs() < 0.05, "hfov {}", a.hfov_deg);
    assert!(a.frame_w > 0.0 && a.frame_h > 0.0);
    let png = cfa4_camera_apps::viewfinder::base64_decode(&a.png_base64).unwrap();
    assert!(looks_like_png(&png));
}

#[test]
fn continuity_known_geometry_is_exact() {
    let (mut mark, cam_a, actor1, actor2) = stage();
    let mut alloc = ids();
    // second allocator continues from 1; use high ids via add after bumping by creating more items
    let _ = &mut alloc;
    let mut n = 100u64;
    let mut alloc = || {
        let id = n;
        n += 1;
        id
    };
    let cam_same = mark
        .add_camera(MarkCamera { plan_id: mark.active_plan, name: "A2".into(), x_m: 5.0, y_m: 2.2, heading_deg: 80.0, ..MarkCamera::default() }, &mut alloc)
        .unwrap();
    let cam_cross = mark
        .add_camera(MarkCamera { plan_id: mark.active_plan, name: "B".into(), x_m: 9.0, y_m: 10.0, heading_deg: 270.0, ..MarkCamera::default() }, &mut alloc)
        .unwrap();
    let cam_far = mark
        .add_camera(MarkCamera { plan_id: mark.active_plan, name: "C".into(), x_m: 2.0, y_m: 6.0, heading_deg: 0.0, ..MarkCamera::default() }, &mut alloc)
        .unwrap();

    // 180: same side, then opposite.
    mark.shots.clear();
    mark.add_shot(
        MarkShot { name: "S1".into(), camera_id: cam_a, actor_ids: vec![actor1, actor2], subject_id: actor1, duration: Tick(24), ..MarkShot::default() },
        &mut alloc,
    )
    .unwrap();
    mark.add_shot(
        MarkShot { name: "S2".into(), camera_id: cam_same, actor_ids: vec![actor1, actor2], subject_id: actor1, duration: Tick(24), ..MarkShot::default() },
        &mut alloc,
    )
    .unwrap();
    let same = run_checks(&mark).unwrap();
    assert!(!same.iter().any(|f| f.rule_id == "continuity.180"), "{same:?}");

    mark.shots[1].camera_id = cam_cross;
    let crossed = run_checks(&mark).unwrap();
    assert!(crossed.iter().any(|f| f.rule_id == "continuity.180" && f.reason.contains("180-degree")), "{crossed:?}");

    // 30-degree: small move vs large move around the subject.
    mark.shots[1].camera_id = cam_same;
    let tight = run_checks(&mark).unwrap();
    assert!(tight.iter().any(|f| f.rule_id == "continuity.30"), "{tight:?}");
    mark.shots[1].camera_id = cam_far;
    let wide = run_checks(&mark).unwrap();
    assert!(!wide.iter().any(|f| f.rule_id == "continuity.30"), "{wide:?}");

    // Actor position.
    mark.shots[0].blocking = vec![MarkBlocking { marker_id: actor1, x_m: 8.0, y_m: 6.0 }];
    mark.shots[1].blocking = vec![MarkBlocking { marker_id: actor1, x_m: 8.1, y_m: 6.0 }];
    mark.shots[1].camera_id = cam_far;
    let still = run_checks(&mark).unwrap();
    assert!(!still.iter().any(|f| f.rule_id == "continuity.actor_position"), "{still:?}");
    mark.shots[1].blocking = vec![MarkBlocking { marker_id: actor1, x_m: 11.0, y_m: 6.0 }];
    let jumped = run_checks(&mark).unwrap();
    assert!(jumped.iter().any(|f| f.rule_id == "continuity.actor_position" && f.element_ids.contains(&actor1)), "{jumped:?}");

    // Light direction.
    mark.shots[0].has_light = true;
    mark.shots[0].light_heading_deg = 10.0;
    mark.shots[1].has_light = true;
    mark.shots[1].light_heading_deg = 12.0;
    mark.shots[1].blocking = vec![MarkBlocking { marker_id: actor1, x_m: 8.0, y_m: 6.0 }];
    let lit = run_checks(&mark).unwrap();
    assert!(!lit.iter().any(|f| f.rule_id == "continuity.light_direction"), "{lit:?}");
    mark.shots[1].light_heading_deg = 80.0;
    let flipped = run_checks(&mark).unwrap();
    assert!(flipped.iter().any(|f| f.rule_id == "continuity.light_direction"), "{flipped:?}");

    // Equipment.
    mark.shots[0].equipment_ids = vec![77];
    mark.shots[1].equipment_ids = vec![77];
    let eq_ok = run_checks(&mark).unwrap();
    assert!(!eq_ok.iter().any(|f| f.rule_id == "continuity.equipment"), "{eq_ok:?}");
    mark.shots[1].equipment_ids = vec![];
    let eq_bad = run_checks(&mark).unwrap();
    assert!(eq_bad.iter().any(|f| f.rule_id == "continuity.equipment"), "{eq_bad:?}");
}

#[test]
fn pdf_csv_json_round_trip_keeps_shots_and_pdf_text() {
    let (mut mark, cam, actor1, actor2) = stage();
    let mut n = 200u64;
    let mut alloc = || {
        let id = n;
        n += 1;
        id
    };
    mark.add_shot(
        MarkShot {
            name: "Wide".into(),
            camera_id: cam,
            duration: Tick(48),
            notes: "open".into(),
            actor_ids: vec![actor1, actor2],
            focal_length_mm: 35.0,
            ..MarkShot::default()
        },
        &mut alloc,
    )
    .unwrap();
    let json = serde_json::to_string(&mark).unwrap();
    let back: CameraMarkProject = serde_json::from_str(&json).unwrap();
    back.validate().unwrap();
    assert_eq!(back.shots[0].name, "Wide");
    assert_eq!(back.shots[0].notes, "open");

    let csv = export_csv(&mark).unwrap();
    let shots = import_csv_shots(&csv).unwrap();
    assert_eq!(shots.len(), 1);
    assert_eq!(shots[0].name, "Wide");
    assert_eq!(shots[0].notes, "open");
    assert_eq!(shots[0].duration, Tick(48));
    assert_eq!(shots[0].actor_ids, vec![actor1, actor2]);
    assert!((shots[0].focal_length_mm - 35.0).abs() < 1e-6);

    let pdf = export_pdf(&mark).unwrap();
    let info = inspect_pdf(&pdf).unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    assert!(info.pages >= 1);
    assert!(info.has_helvetica);
    assert!(info.strings.iter().any(|s| s.contains("Shot list")));
    assert!(info.strings.iter().any(|s| s.contains("Wide")));
    assert!(info.strings.iter().any(|s| s.contains("Camera and lens")));
    assert!(pdf.windows(4).any(|w| w == b"xref"));
    assert!(pdf.windows(5).any(|w| w == b"%%EOF"));

    let manifest = animatics_manifest(&mark, &CameraProject::default()).unwrap();
    assert_eq!(manifest.frames.len(), 1);
    let png = cfa4_camera_apps::viewfinder::base64_decode(&manifest.frames[0].png_base64).unwrap();
    assert!(looks_like_png(&png));
}

#[test]
fn ca3_and_legacy_json_still_load() {
    let raw = r#"{"display_unit":"feet","elements":[{"id":1,"kind":"wall","name":"W","x_m":1.0,"y_m":2.0}],"cameras":[{"id":2,"name":"A","camera_id":0,"focal_length_mm":35.0}],"shots":[{"id":3,"name":"A","duration":24}]}"#;
    let mark: CameraMarkProject = serde_json::from_str(raw).unwrap();
    mark.validate().unwrap();
    assert_eq!(mark.shots[0].name, "A");
    assert_eq!(mark.viewfinder.aspect_w, 16.0);
    assert!(mark.storyboard_sets.is_empty());
}

#[test]
fn hostile_preview_and_csv_are_rejected() {
    let mark = CameraMarkProject::default();
    assert!(preview(&mark, &CameraProject::default(), &PreviewRequest::default()).is_err());
    assert!(import_csv_shots("nope").is_err());
    assert!(cfa4_camera_apps::pdf::inspect_pdf(b"not a pdf").is_err());
}
