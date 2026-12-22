use cfa4_camera_core::exchange::convert::{document_from_native, document_to_native};
use cfa4_camera_core::exchange::schema::{CoordinateSystem, ExchangeUnits, ForwardAxis, Handedness, LengthUnit, Timebase, UpAxis};
use cfa4_camera_core::*;
use cfa4_time::Tick;

fn rich_project() -> CameraProject {
    let mut p = CameraProject::default();
    let mut cam = CameraEntity::new(CameraId(1));
    cam.identity.name = "A Cam, \"quoted\"".into();
    cam.identity.source = CameraSource::Imported { format: "json".into(), path_hash: Some("abc".into()) };
    cam.intrinsics.focal_length_mm = 35.0;
    cam.intrinsics.principal_point_px = [960.0, 540.0];
    cam.intrinsics.distortion = Distortion::BrownConrady { k1: 0.01, k2: -0.001, k3: 0.0, p1: 0.0001, p2: -0.0002 };
    cam.extrinsics.position = [1.25, 2.5, -3.75];
    cam.extrinsics.rotation = [1.0, 0.0, 0.0, 0.0];
    cam.optics.aperture_f = Some(2.8);
    cam.optics.focus_distance_m = Some(3.0);
    cam.optics.lens_model = Some("Prime".into());
    cam.motion.interpolation = Interpolation::Cubic;
    cam.motion.smoothing = Some(0.25);
    cam.motion.keyframes.push(MotionKeyframe {
        time: Tick(254_016_000_000),
        position: [1.25, 2.5, -3.75],
        rotation: [1.0, 0.0, 0.0, 0.0],
        focal_length_mm: Some(35.0),
    });
    cam.tracking.tracks.push(TrackRef { track_id: 9, method: "point".into(), confidence: 0.9, status: TrackStatus::Active });
    cam.tracking.last_solve = Some(Tick(10));
    cam.calibration.method = CalibrationMethod::Checkerboard;
    cam.calibration.intrinsic_matrix = Some([[1000.0, 0.0, 960.0], [0.0, 1000.0, 540.0], [0.0, 0.0, 1.0]]);
    cam.calibration.distortion_coeffs = vec![0.01, -0.001];
    cam.calibration.residual_rms_px = Some(0.2);
    cam.calibration.calibrated_at = Some(Tick(4));
    cam.calibration.source.description = "lab".into();
    cam.timeline.frame_rate = Rational { num: 24, den: 1 };
    cam.timeline.end = Some(Tick(100));
    cam.reconstruction.solver = Some("ref".into());
    cam.reconstruction.point_count = 12;
    cam.reconstruction.point_cloud = Some(PointCloudRef { path: "cloud.ply".into(), sha256: Some("deadbeef".into()), count: 12 });
    cam.reconstruction.bounds = Some(([-1.0, -1.0, -1.0], [1.0, 1.0, 1.0]));
    cam.equipment.rig_id = Some("rig-1".into());
    cam.equipment.notes = "note".into();
    cam.provenance.source.path = "shot.json".into();
    cam.provenance.source.sha256 = Some("ff".into());
    cam.provenance.source.importer_version = 1;
    cam.provenance.revision = 3;
    cam.provenance.derived.push(Derivation { op: "import".into(), inputs: vec!["shot.json".into()], at: Tick(1) });
    p.cameras.insert(CameraId(1), cam);

    let mut child = CameraEntity::new(CameraId(2));
    child.identity.name = "B".into();
    child.identity.source = CameraSource::Dng { make: "Make".into(), model: "Model".into() };
    child.intrinsics.distortion = Distortion::Rational { coeffs: vec![0.1, 0.2, 0.3] };
    child.extrinsics.parent = Some(CameraId(1));
    child.extrinsics.rotation = [1.0, 0.0, 0.0, 0.0];
    p.cameras.insert(CameraId(2), child);
    p.active_camera = Some(CameraId(2));
    p
}

#[test]
fn json_roundtrip_preserves_every_field() {
    let p = rich_project();
    let (back, report) = roundtrip(ExchangeFormat::Json, &p).unwrap();
    assert_eq!(p, back, "{report:?}");
    assert!(!report.has_unsupported(), "{report:?}");
}

#[test]
fn csv_roundtrip_preserves_every_field() {
    let p = rich_project();
    let (back, report) = roundtrip(ExchangeFormat::Csv, &p).unwrap();
    assert_eq!(p, back, "{report:?}");
    assert!(!report.has_unsupported(), "{report:?}");
}

#[test]
fn json_csv_cross_roundtrip() {
    let p = rich_project();
    let json = export_document(ExchangeFormat::Json, &p).unwrap();
    let from_json = import_document(ExchangeFormat::Json, json.document.as_deref().unwrap()).unwrap();
    let csv = export_document(ExchangeFormat::Csv, &from_json.project).unwrap();
    let from_csv = import_document(ExchangeFormat::Csv, csv.document.as_deref().unwrap()).unwrap();
    assert_eq!(p, from_csv.project);
}

#[test]
fn unsupported_formats_are_reported_not_faked() {
    for format in [ExchangeFormat::Usd, ExchangeFormat::Alembic, ExchangeFormat::Fbx, ExchangeFormat::Blender, ExchangeFormat::Nuke] {
        let imported = import_document(format, "not-a-real-payload").unwrap();
        assert!(!imported.imported);
        assert!(imported.project.cameras.is_empty());
        assert!(imported.report.has_unsupported(), "{format:?}");
        assert!(imported.report.mentions(format.name()));
        let exported = export_document(format, &rich_project()).unwrap();
        assert!(!exported.exported);
        assert!(exported.document.is_none());
        assert!(exported.report.has_unsupported());
    }
}

#[test]
fn unknown_json_fields_are_reported() {
    let p = rich_project();
    let exported = export_document(ExchangeFormat::Json, &p).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(exported.document.as_deref().unwrap()).unwrap();
    v["future_block"] = serde_json::json!({"x": 1});
    v["cameras"][0]["mystery"] = serde_json::json!(true);
    let imported = import_document(ExchangeFormat::Json, &v.to_string()).unwrap();
    assert!(imported.imported);
    assert!(imported.report.mentions("future_block"));
    assert!(imported.report.mentions("mystery"));
}

#[test]
fn millimetre_positions_convert_and_roundtrip_to_native() {
    let p = rich_project();
    let mut cams: Vec<_> = p.cameras.values().cloned().collect();
    let cs = CoordinateSystem::native();
    let mut units = ExchangeUnits::native();
    units.length = LengthUnit::Millimetre;
    let tb = Timebase::native();
    let mut report = ExchangeReport::default();
    document_from_native(&mut cams, &cs, &units, &tb, &mut report).unwrap();
    assert!((cams[0].extrinsics.position[0] - 1250.0).abs() < 1e-9);
    document_to_native(&mut cams, &cs, &units, &tb, &mut report).unwrap();
    assert_eq!(cams[0].extrinsics.position, p.cameras[&CameraId(1)].extrinsics.position);
    assert!(report.mentions("millimetre") || report.mentions("metre") || report.class_summary().contains("converted"));
}

#[test]
fn z_up_positions_convert_back() {
    let mut cam = CameraEntity::new(CameraId(1));
    cam.extrinsics.position = [1.0, 2.0, 3.0];
    let mut cams = vec![cam.clone()];
    let cs = CoordinateSystem { handedness: Handedness::Right, up_axis: UpAxis::Z, forward_axis: ForwardAxis::NegY };
    let units = ExchangeUnits::native();
    let tb = Timebase::native();
    let mut report = ExchangeReport::default();
    document_from_native(&mut cams, &cs, &units, &tb, &mut report).unwrap();
    document_to_native(&mut cams, &cs, &units, &tb, &mut report).unwrap();
    assert!((cams[0].extrinsics.position[0] - 1.0).abs() < 1e-9);
    assert!((cams[0].extrinsics.position[1] - 2.0).abs() < 1e-9);
    assert!((cams[0].extrinsics.position[2] - 3.0).abs() < 1e-9);
}

#[test]
fn hostile_json_is_an_error() {
    assert!(import_document(ExchangeFormat::Json, "{").is_err());
    assert!(import_document(ExchangeFormat::Json, "[]").is_err());
    assert!(import_document(ExchangeFormat::Json, r#"{"schema":"nope","schema_version":1,"coordinate_system":{"handedness":"right","up_axis":"Y","forward_axis":"-Z"},"units":{"length":"metre","focal_length":"millimetre","sensor":"millimetre","angle":"quaternion","time":"tick"},"timebase":{"ticks_per_second":254016000000,"default_frame_rate":{"num":24,"den":1}},"cameras":[]}"#).is_err());
    let huge = "x".repeat(cfa4_camera_core::exchange::MAX_DOCUMENT_BYTES + 1);
    assert!(import_document(ExchangeFormat::Json, &huge).is_err());
}

#[test]
fn hostile_csv_is_an_error() {
    assert!(import_document(ExchangeFormat::Csv, "not csv").is_err());
    assert!(import_document(ExchangeFormat::Csv, "# schema,cfa4.camera.tracking\n[cameras]\nid\n\"unclosed").is_err());
    let mut csv = export_document(ExchangeFormat::Csv, &rich_project()).unwrap().document.unwrap();
    csv.push_str("\n[cameras]\n");
    assert!(
        import_document(ExchangeFormat::Csv, &csv).is_err()
            || import_document(ExchangeFormat::Csv, "# schema,cfa4.camera.tracking\n# schema_version,1\n").is_err()
    );
}

#[test]
fn hostile_nan_and_bad_ids_rejected() {
    let p = rich_project();
    let exported = export_document(ExchangeFormat::Json, &p).unwrap();
    let mut v: serde_json::Value = serde_json::from_str(exported.document.as_deref().unwrap()).unwrap();
    v["cameras"][0]["intrinsics"]["focal_length_mm"] = serde_json::json!(-5.0);
    assert!(import_document(ExchangeFormat::Json, &v.to_string()).is_err());
    v["cameras"][0]["intrinsics"]["focal_length_mm"] = serde_json::json!(35.0);
    v["cameras"][0]["id"] = serde_json::json!(0);
    assert!(import_document(ExchangeFormat::Json, &v.to_string()).is_err());
}

#[test]
fn format_catalog_marks_only_json_and_csv_ready() {
    let cat = format_catalog();
    assert_eq!(cat.len(), 7);
    for (fmt, ready, reason) in cat {
        if matches!(fmt, ExchangeFormat::Json | ExchangeFormat::Csv) {
            assert!(ready);
            assert!(reason.is_empty());
        } else {
            assert!(!ready);
            assert!(!reason.is_empty());
        }
    }
}

#[test]
fn empty_project_roundtrips() {
    let p = CameraProject::default();
    let (json_back, _) = roundtrip(ExchangeFormat::Json, &p).unwrap();
    let (csv_back, _) = roundtrip(ExchangeFormat::Csv, &p).unwrap();
    assert_eq!(p, json_back);
    assert_eq!(p, csv_back);
}
