//! CSV adapter for Camera Tracking Exchange.
//!
//! The document is a UTF-8 text file: `# key,value` metadata, then named tables.
//! Every F1 field that JSON carries is written, so a CSV round trip is lossless.

use std::collections::BTreeMap;

use crate::entity::*;
use crate::ids::CameraId;
use crate::units::Rational;
use crate::validate::{validate_entity, validate_project};
use cfa4_time::Tick;

use super::convert::document_to_native;
use super::report::ExchangeReport;
use super::schema::{
    AngleUnit, CoordinateSystem, ExchangeUnits, FocalUnit, ForwardAxis, Handedness, LengthUnit, MAX_CAMERAS, MAX_CSV_ROWS, MAX_DOCUMENT_BYTES, MAX_KEYFRAMES,
    MAX_STRING_LEN, SCHEMA_NAME, SCHEMA_VERSION, TimeUnit, Timebase, UpAxis,
};
use super::{ExchangeError, ImportResult};

const CAMERA_HEADER: &[&str] = &[
    "id",
    "name",
    "source_kind",
    "source_make",
    "source_model",
    "source_format",
    "source_path_hash",
    "focal_length_mm",
    "sensor_width_mm",
    "sensor_height_mm",
    "principal_x",
    "principal_y",
    "skew",
    "distortion_kind",
    "k1",
    "k2",
    "k3",
    "p1",
    "p2",
    "pos_x",
    "pos_y",
    "pos_z",
    "rot_w",
    "rot_x",
    "rot_y",
    "rot_z",
    "parent",
    "aperture_f",
    "focus_distance_m",
    "lens_model",
    "anamorphic",
    "squeeze",
    "interpolation",
    "smoothing",
    "last_solve",
    "calib_method",
    "residual_rms_px",
    "calibrated_at",
    "calib_source",
    "tl_start",
    "tl_end",
    "fps_num",
    "fps_den",
    "timecode_format",
    "drop_frame",
    "solver",
    "solved_at",
    "reprojection_rms_px",
    "point_count",
    "pc_path",
    "pc_sha256",
    "pc_count",
    "bounds_min_x",
    "bounds_min_y",
    "bounds_min_z",
    "bounds_max_x",
    "bounds_max_y",
    "bounds_max_z",
    "rig_id",
    "mount",
    "sensor_id",
    "notes",
    "prov_path",
    "prov_sha256",
    "prov_importer_version",
    "prov_revision",
];

pub fn export_csv(project: &CameraProject, _report: &mut ExchangeReport) -> Result<String, ExchangeError> {
    validate_project(project).map_err(|e| ExchangeError::Invalid(e.to_string()))?;
    if project.cameras.len() > MAX_CAMERAS {
        return Err(ExchangeError::Invalid("too many cameras to export".into()));
    }
    let mut out = String::new();
    let tb = Timebase::native();
    push_meta(&mut out, "schema", SCHEMA_NAME);
    push_meta(&mut out, "schema_version", &SCHEMA_VERSION.to_string());
    push_meta(&mut out, "handedness", "right");
    push_meta(&mut out, "up_axis", "Y");
    push_meta(&mut out, "forward_axis", "-Z");
    push_meta(&mut out, "length", "metre");
    push_meta(&mut out, "focal_length", "millimetre");
    push_meta(&mut out, "sensor", "millimetre");
    push_meta(&mut out, "angle", "quaternion");
    push_meta(&mut out, "time", "tick");
    push_meta(&mut out, "ticks_per_second", &tb.ticks_per_second.to_string());
    push_meta(&mut out, "default_fps_num", &tb.default_frame_rate.num.to_string());
    push_meta(&mut out, "default_fps_den", &tb.default_frame_rate.den.to_string());
    if let Some(active) = project.active_camera {
        push_meta(&mut out, "active_camera", &active.0.to_string());
    } else {
        push_meta(&mut out, "active_camera", "");
    }
    out.push('\n');
    out.push_str("[cameras]\n");
    out.push_str(&join_row(CAMERA_HEADER.iter().copied()));
    out.push('\n');
    for cam in project.cameras.values() {
        if cam.motion.keyframes.len() > MAX_KEYFRAMES {
            return Err(ExchangeError::Invalid(format!("camera {} has too many keyframes", cam.id.0)));
        }
        out.push_str(&camera_row(cam)?);
        out.push('\n');
    }
    out.push_str("\n[motion]\ncamera_id,time,pos_x,pos_y,pos_z,rot_w,rot_x,rot_y,rot_z,focal_length_mm\n");
    for cam in project.cameras.values() {
        for k in &cam.motion.keyframes {
            let fl = k.focal_length_mm.map(fmt_f64).transpose()?.unwrap_or_default();
            out.push_str(&join_owned([
                cam.id.0.to_string(),
                k.time.0.to_string(),
                fmt_f64(k.position[0])?,
                fmt_f64(k.position[1])?,
                fmt_f64(k.position[2])?,
                fmt_f64(k.rotation[0])?,
                fmt_f64(k.rotation[1])?,
                fmt_f64(k.rotation[2])?,
                fmt_f64(k.rotation[3])?,
                fl,
            ]));
            out.push('\n');
        }
    }
    out.push_str("\n[tracks]\ncamera_id,track_id,method,confidence,status\n");
    for cam in project.cameras.values() {
        for t in &cam.tracking.tracks {
            out.push_str(&join_owned([cam.id.0.to_string(), t.track_id.to_string(), t.method.clone(), fmt_f64(t.confidence)?, status_name(t.status).into()]));
            out.push('\n');
        }
    }
    out.push_str("\n[distortion_rational]\ncamera_id,index,value\n");
    for cam in project.cameras.values() {
        if let Distortion::Rational { coeffs } = &cam.intrinsics.distortion {
            for (i, c) in coeffs.iter().enumerate() {
                out.push_str(&join_owned([cam.id.0.to_string(), i.to_string(), fmt_f64(*c)?]));
                out.push('\n');
            }
        }
    }
    out.push_str("\n[calibration_coeffs]\ncamera_id,index,value\n");
    for cam in project.cameras.values() {
        for (i, c) in cam.calibration.distortion_coeffs.iter().enumerate() {
            out.push_str(&join_owned([cam.id.0.to_string(), i.to_string(), fmt_f64(*c)?]));
            out.push('\n');
        }
    }
    out.push_str("\n[intrinsic_matrix]\ncamera_id,row,col,value\n");
    for cam in project.cameras.values() {
        if let Some(m) = cam.calibration.intrinsic_matrix {
            for r in 0..3 {
                for c in 0..3 {
                    out.push_str(&join_owned([cam.id.0.to_string(), r.to_string(), c.to_string(), fmt_f64(m[r][c])?]));
                    out.push('\n');
                }
            }
        }
    }
    out.push_str("\n[derivations]\ncamera_id,index,op,inputs,at\n");
    for cam in project.cameras.values() {
        for (i, d) in cam.provenance.derived.iter().enumerate() {
            out.push_str(&join_owned([cam.id.0.to_string(), i.to_string(), d.op.clone(), d.inputs.join("|"), d.at.0.to_string()]));
            out.push('\n');
        }
    }
    if out.len() > MAX_DOCUMENT_BYTES {
        return Err(ExchangeError::Invalid("CSV document exceeds the size limit".into()));
    }
    Ok(out)
}

pub fn import_csv(text: &str) -> Result<ImportResult, ExchangeError> {
    if text.len() > MAX_DOCUMENT_BYTES {
        return Err(ExchangeError::Invalid("CSV document exceeds the size limit".into()));
    }
    let mut report = ExchangeReport::default();
    let parsed = parse_csv_document(text, &mut report)?;
    if parsed.schema != SCHEMA_NAME {
        return Err(ExchangeError::Invalid(format!("unknown schema {:?}", parsed.schema)));
    }
    if parsed.schema_version == 0 || parsed.schema_version > SCHEMA_VERSION {
        return Err(ExchangeError::Invalid(format!("unsupported schema_version {}", parsed.schema_version)));
    }
    let mut cameras = parsed.cameras;
    document_to_native(&mut cameras, &parsed.coordinate_system, &parsed.units, &parsed.timebase, &mut report)?;
    let mut project = CameraProject::default();
    for cam in cameras {
        validate_entity(&cam).map_err(|e| ExchangeError::Invalid(e.to_string()))?;
        if cam.id.0 == 0 {
            return Err(ExchangeError::Invalid("camera id 0 is not allowed in an exchange document".into()));
        }
        if project.cameras.insert(cam.id, cam).is_some() {
            return Err(ExchangeError::Invalid("duplicate camera id".into()));
        }
    }
    project.active_camera = parsed.active_camera;
    validate_project(&project).map_err(|e| ExchangeError::Invalid(e.to_string()))?;
    if report.has_unsupported() {
        report.converted("exchange.partial", "import finished with unsupported fields listed in the report");
    }
    Ok(ImportResult { project, report, imported: true })
}

struct ParsedCsv {
    schema: String,
    schema_version: u32,
    coordinate_system: CoordinateSystem,
    units: ExchangeUnits,
    timebase: Timebase,
    active_camera: Option<CameraId>,
    cameras: Vec<CameraEntity>,
}

fn parse_csv_document(text: &str, report: &mut ExchangeReport) -> Result<ParsedCsv, ExchangeError> {
    let mut meta: BTreeMap<String, String> = BTreeMap::new();
    let mut section = String::new();
    let mut headers: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut rows: BTreeMap<String, Vec<Vec<String>>> = BTreeMap::new();
    let mut row_count = 0usize;
    for (lineno, raw) in text.lines().enumerate() {
        if row_count > MAX_CSV_ROWS {
            return Err(ExchangeError::Invalid("too many CSV rows".into()));
        }
        let line = raw.trim_end_matches('\r');
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('#') {
            let rest = rest.trim();
            if rest.is_empty() || !rest.contains(',') {
                continue;
            }
            let fields = split_csv_line(rest).map_err(|e| ExchangeError::Invalid(format!("line {}: {e}", lineno + 1)))?;
            if fields.len() >= 2 {
                meta.insert(fields[0].clone(), fields[1].clone());
            }
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].to_string();
            continue;
        }
        if section.is_empty() {
            return Err(ExchangeError::Invalid(format!("line {}: data before a section header", lineno + 1)));
        }
        let fields = split_csv_line(line).map_err(|e| ExchangeError::Invalid(format!("line {}: {e}", lineno + 1)))?;
        row_count = row_count.saturating_add(1);
        if !headers.contains_key(&section) {
            headers.insert(section.clone(), fields);
        } else {
            rows.entry(section.clone()).or_default().push(fields);
        }
    }
    let known_meta = [
        "schema",
        "schema_version",
        "handedness",
        "up_axis",
        "forward_axis",
        "length",
        "focal_length",
        "sensor",
        "angle",
        "time",
        "ticks_per_second",
        "default_fps_num",
        "default_fps_den",
        "active_camera",
    ];
    for k in meta.keys() {
        if !known_meta.contains(&k.as_str()) {
            report.unsupported_at("csv.meta", "exchange.unknown_field", format!("unknown metadata {k:?} was not imported"));
        }
    }
    let schema = meta.get("schema").cloned().ok_or_else(|| ExchangeError::Invalid("CSV is missing schema".into()))?;
    let schema_version = parse_u32(meta.get("schema_version").map(String::as_str).unwrap_or(""), "schema_version")?;
    let coordinate_system = CoordinateSystem {
        handedness: parse_handedness(meta.get("handedness").map(String::as_str).unwrap_or(""))?,
        up_axis: parse_up(meta.get("up_axis").map(String::as_str).unwrap_or(""))?,
        forward_axis: parse_forward(meta.get("forward_axis").map(String::as_str).unwrap_or(""))?,
    };
    let units = ExchangeUnits {
        length: parse_length(meta.get("length").map(String::as_str).unwrap_or(""))?,
        focal_length: parse_focal(meta.get("focal_length").map(String::as_str).unwrap_or(""))?,
        sensor: parse_focal(meta.get("sensor").map(String::as_str).unwrap_or(""))?,
        angle: parse_angle(meta.get("angle").map(String::as_str).unwrap_or(""))?,
        time: parse_time(meta.get("time").map(String::as_str).unwrap_or(""))?,
    };
    let timebase = Timebase {
        ticks_per_second: parse_i64(meta.get("ticks_per_second").map(String::as_str).unwrap_or(""), "ticks_per_second")?,
        default_frame_rate: Rational {
            num: parse_i64(meta.get("default_fps_num").map(String::as_str).unwrap_or("24"), "default_fps_num")?,
            den: parse_i64(meta.get("default_fps_den").map(String::as_str).unwrap_or("1"), "default_fps_den")?,
        },
    };
    let active_camera = match meta.get("active_camera").map(String::as_str).unwrap_or("") {
        "" => None,
        s => Some(CameraId(parse_u64(s, "active_camera")?)),
    };
    let cam_header = headers.get("cameras").ok_or_else(|| ExchangeError::Invalid("CSV is missing the [cameras] table".into()))?;
    for h in cam_header {
        if !CAMERA_HEADER.contains(&h.as_str()) {
            report.unsupported_at("cameras", "exchange.unknown_field", format!("unknown cameras column {h:?} was not imported"));
        }
    }
    for required in CAMERA_HEADER {
        if !cam_header.iter().any(|h| h == required) {
            return Err(ExchangeError::Invalid(format!("CSV cameras table is missing column {required}")));
        }
    }
    let mut cameras = Vec::new();
    let empty: Vec<Vec<String>> = Vec::new();
    let cam_rows = rows.get("cameras").unwrap_or(&empty);
    if cam_rows.len() > MAX_CAMERAS {
        return Err(ExchangeError::Invalid("too many cameras".into()));
    }
    for row in cam_rows {
        cameras.push(camera_from_row(cam_header, row)?);
    }
    attach_motion(&mut cameras, headers.get("motion"), rows.get("motion").unwrap_or(&empty), report)?;
    attach_tracks(&mut cameras, headers.get("tracks"), rows.get("tracks").unwrap_or(&empty), report)?;
    attach_indexed_f64(&mut cameras, headers.get("distortion_rational"), rows.get("distortion_rational").unwrap_or(&empty), true)?;
    attach_indexed_f64(&mut cameras, headers.get("calibration_coeffs"), rows.get("calibration_coeffs").unwrap_or(&empty), false)?;
    attach_matrix(&mut cameras, headers.get("intrinsic_matrix"), rows.get("intrinsic_matrix").unwrap_or(&empty))?;
    attach_derivations(&mut cameras, headers.get("derivations"), rows.get("derivations").unwrap_or(&empty))?;
    for name in headers.keys() {
        if !["cameras", "motion", "tracks", "distortion_rational", "calibration_coeffs", "intrinsic_matrix", "derivations"].contains(&name.as_str()) {
            report.unsupported_at(name, "exchange.unknown_field", format!("unknown CSV section {name:?} was not imported"));
        }
    }
    Ok(ParsedCsv { schema, schema_version, coordinate_system, units, timebase, active_camera, cameras })
}

fn camera_row(cam: &CameraEntity) -> Result<String, ExchangeError> {
    let (kind, make, model, format, path_hash) = match &cam.identity.source {
        CameraSource::Dng { make, model } => ("Dng", make.as_str(), model.as_str(), "", ""),
        CameraSource::Imported { format, path_hash } => ("Imported", "", "", format.as_str(), path_hash.as_deref().unwrap_or("")),
        CameraSource::Manual => ("Manual", "", "", "", ""),
        CameraSource::Virtual => ("Virtual", "", "", "", ""),
    };
    let (dk, k1, k2, k3, p1, p2) = match &cam.intrinsics.distortion {
        Distortion::None => ("None", String::new(), String::new(), String::new(), String::new(), String::new()),
        Distortion::BrownConrady { k1, k2, k3, p1, p2 } => ("BrownConrady", fmt_f64(*k1)?, fmt_f64(*k2)?, fmt_f64(*k3)?, fmt_f64(*p1)?, fmt_f64(*p2)?),
        Distortion::Rational { .. } => ("Rational", String::new(), String::new(), String::new(), String::new(), String::new()),
    };
    let parent = cam.extrinsics.parent.map(|p| p.0.to_string()).unwrap_or_default();
    let aperture = opt_f64(cam.optics.aperture_f)?;
    let focus = opt_f64(cam.optics.focus_distance_m)?;
    let lens = cam.optics.lens_model.clone().unwrap_or_default();
    let smoothing = opt_f64(cam.motion.smoothing)?;
    let last_solve = cam.tracking.last_solve.map(|t| t.0.to_string()).unwrap_or_default();
    let residual = opt_f64(cam.calibration.residual_rms_px)?;
    let calibrated = cam.calibration.calibrated_at.map(|t| t.0.to_string()).unwrap_or_default();
    let tl_end = cam.timeline.end.map(|t| t.0.to_string()).unwrap_or_default();
    let solver = cam.reconstruction.solver.clone().unwrap_or_default();
    let solved = cam.reconstruction.solved_at.map(|t| t.0.to_string()).unwrap_or_default();
    let reproj = opt_f64(cam.reconstruction.reprojection_rms_px)?;
    let (pc_path, pc_sha, pc_count) = match &cam.reconstruction.point_cloud {
        Some(pc) => (pc.path.clone(), pc.sha256.clone().unwrap_or_default(), pc.count.to_string()),
        None => (String::new(), String::new(), String::new()),
    };
    let bounds = cam.reconstruction.bounds;
    let b = |i: usize, max: bool| -> Result<String, ExchangeError> {
        match bounds {
            Some((mn, mx)) => fmt_f64(if max { mx[i] } else { mn[i] }),
            None => Ok(String::new()),
        }
    };
    Ok(join_owned([
        cam.id.0.to_string(),
        cam.identity.name.clone(),
        kind.into(),
        make.into(),
        model.into(),
        format.into(),
        path_hash.into(),
        fmt_f64(cam.intrinsics.focal_length_mm)?,
        fmt_f64(cam.intrinsics.sensor_width_mm)?,
        fmt_f64(cam.intrinsics.sensor_height_mm)?,
        fmt_f64(cam.intrinsics.principal_point_px[0])?,
        fmt_f64(cam.intrinsics.principal_point_px[1])?,
        fmt_f64(cam.intrinsics.skew)?,
        dk.into(),
        k1,
        k2,
        k3,
        p1,
        p2,
        fmt_f64(cam.extrinsics.position[0])?,
        fmt_f64(cam.extrinsics.position[1])?,
        fmt_f64(cam.extrinsics.position[2])?,
        fmt_f64(cam.extrinsics.rotation[0])?,
        fmt_f64(cam.extrinsics.rotation[1])?,
        fmt_f64(cam.extrinsics.rotation[2])?,
        fmt_f64(cam.extrinsics.rotation[3])?,
        parent,
        aperture,
        focus,
        lens,
        bool_str(cam.optics.anamorphic).into(),
        fmt_f64(cam.optics.squeeze)?,
        interp_name(cam.motion.interpolation).into(),
        smoothing,
        last_solve,
        calib_name(cam.calibration.method).into(),
        residual,
        calibrated,
        cam.calibration.source.description.clone(),
        cam.timeline.start.0.to_string(),
        tl_end,
        cam.timeline.frame_rate.num.to_string(),
        cam.timeline.frame_rate.den.to_string(),
        tc_name(cam.timeline.timecode_format).into(),
        bool_str(cam.timeline.drop_frame).into(),
        solver,
        solved,
        reproj,
        cam.reconstruction.point_count.to_string(),
        pc_path,
        pc_sha,
        pc_count,
        b(0, false)?,
        b(1, false)?,
        b(2, false)?,
        b(0, true)?,
        b(1, true)?,
        b(2, true)?,
        cam.equipment.rig_id.clone().unwrap_or_default(),
        cam.equipment.mount.clone().unwrap_or_default(),
        cam.equipment.sensor_id.clone().unwrap_or_default(),
        cam.equipment.notes.clone(),
        cam.provenance.source.path.clone(),
        cam.provenance.source.sha256.clone().unwrap_or_default(),
        cam.provenance.source.importer_version.to_string(),
        cam.provenance.revision.to_string(),
    ]))
}

fn camera_from_row(header: &[String], row: &[String]) -> Result<CameraEntity, ExchangeError> {
    let g = |name: &str| -> Result<&str, ExchangeError> {
        let idx = header.iter().position(|h| h == name).ok_or_else(|| ExchangeError::Invalid(format!("missing column {name}")))?;
        row.get(idx).map(String::as_str).ok_or_else(|| ExchangeError::Invalid(format!("row is missing column {name}")))
    };
    let id = CameraId(parse_u64(g("id")?, "id")?);
    let mut cam = CameraEntity::new(id);
    cam.identity.name = checked_string(g("name")?)?;
    cam.identity.source = match g("source_kind")? {
        "Dng" => CameraSource::Dng { make: checked_string(g("source_make")?)?, model: checked_string(g("source_model")?)? },
        "Imported" => CameraSource::Imported { format: checked_string(g("source_format")?)?, path_hash: opt_string(g("source_path_hash")?)? },
        "Manual" => CameraSource::Manual,
        "Virtual" => CameraSource::Virtual,
        other => return Err(ExchangeError::Invalid(format!("unknown source_kind {other:?}"))),
    };
    cam.intrinsics.focal_length_mm = parse_f64(g("focal_length_mm")?, "focal_length_mm")?;
    cam.intrinsics.sensor_width_mm = parse_f64(g("sensor_width_mm")?, "sensor_width_mm")?;
    cam.intrinsics.sensor_height_mm = parse_f64(g("sensor_height_mm")?, "sensor_height_mm")?;
    cam.intrinsics.principal_point_px = [parse_f64(g("principal_x")?, "principal_x")?, parse_f64(g("principal_y")?, "principal_y")?];
    cam.intrinsics.skew = parse_f64(g("skew")?, "skew")?;
    cam.intrinsics.distortion = match g("distortion_kind")? {
        "None" | "" => Distortion::None,
        "BrownConrady" => Distortion::BrownConrady {
            k1: parse_f64(g("k1")?, "k1")?,
            k2: parse_f64(g("k2")?, "k2")?,
            k3: parse_f64(g("k3")?, "k3")?,
            p1: parse_f64(g("p1")?, "p1")?,
            p2: parse_f64(g("p2")?, "p2")?,
        },
        "Rational" => Distortion::Rational { coeffs: Vec::new() },
        other => return Err(ExchangeError::Invalid(format!("unknown distortion_kind {other:?}"))),
    };
    cam.extrinsics.position = [parse_f64(g("pos_x")?, "pos_x")?, parse_f64(g("pos_y")?, "pos_y")?, parse_f64(g("pos_z")?, "pos_z")?];
    cam.extrinsics.rotation =
        [parse_f64(g("rot_w")?, "rot_w")?, parse_f64(g("rot_x")?, "rot_x")?, parse_f64(g("rot_y")?, "rot_y")?, parse_f64(g("rot_z")?, "rot_z")?];
    cam.extrinsics.parent = opt_u64(g("parent")?)?.map(CameraId);
    cam.optics.aperture_f = opt_f64_parse(g("aperture_f")?, "aperture_f")?;
    cam.optics.focus_distance_m = opt_f64_parse(g("focus_distance_m")?, "focus_distance_m")?;
    cam.optics.lens_model = opt_string(g("lens_model")?)?;
    cam.optics.anamorphic = parse_bool(g("anamorphic")?, "anamorphic")?;
    cam.optics.squeeze = parse_f64(g("squeeze")?, "squeeze")?;
    cam.motion.interpolation = match g("interpolation")? {
        "Linear" | "" => Interpolation::Linear,
        "Cubic" => Interpolation::Cubic,
        other => return Err(ExchangeError::Invalid(format!("unknown interpolation {other:?}"))),
    };
    cam.motion.smoothing = opt_f64_parse(g("smoothing")?, "smoothing")?;
    cam.tracking.last_solve = opt_tick(g("last_solve")?)?;
    cam.calibration.method = match g("calib_method")? {
        "Manual" | "" => CalibrationMethod::Manual,
        "Checkerboard" => CalibrationMethod::Checkerboard,
        "Charuco" => CalibrationMethod::Charuco,
        "AprilTag" => CalibrationMethod::AprilTag,
        "Imported" => CalibrationMethod::Imported,
        other => return Err(ExchangeError::Invalid(format!("unknown calib_method {other:?}"))),
    };
    cam.calibration.residual_rms_px = opt_f64_parse(g("residual_rms_px")?, "residual_rms_px")?;
    cam.calibration.calibrated_at = opt_tick(g("calibrated_at")?)?;
    cam.calibration.source.description = checked_string(g("calib_source")?)?;
    cam.timeline.start = Tick(parse_i64(g("tl_start")?, "tl_start")?);
    cam.timeline.end = opt_tick(g("tl_end")?)?;
    cam.timeline.frame_rate = Rational { num: parse_i64(g("fps_num")?, "fps_num")?, den: parse_i64(g("fps_den")?, "fps_den")? };
    cam.timeline.timecode_format = match g("timecode_format")? {
        "Unknown" | "" => TimecodeFormat::Unknown,
        "Smpte12M" => TimecodeFormat::Smpte12M,
        "Atsc" => TimecodeFormat::Atsc,
        other => return Err(ExchangeError::Invalid(format!("unknown timecode_format {other:?}"))),
    };
    cam.timeline.drop_frame = parse_bool(g("drop_frame")?, "drop_frame")?;
    cam.reconstruction.solver = opt_string(g("solver")?)?;
    cam.reconstruction.solved_at = opt_tick(g("solved_at")?)?;
    cam.reconstruction.reprojection_rms_px = opt_f64_parse(g("reprojection_rms_px")?, "reprojection_rms_px")?;
    cam.reconstruction.point_count = parse_u64(g("point_count")?, "point_count")?;
    let pc_path = g("pc_path")?;
    if !pc_path.is_empty() {
        cam.reconstruction.point_cloud =
            Some(PointCloudRef { path: checked_string(pc_path)?, sha256: opt_string(g("pc_sha256")?)?, count: parse_u64(g("pc_count")?, "pc_count")? });
    }
    let bmin = [g("bounds_min_x")?, g("bounds_min_y")?, g("bounds_min_z")?];
    let bmax = [g("bounds_max_x")?, g("bounds_max_y")?, g("bounds_max_z")?];
    if bmin.iter().chain(bmax.iter()).any(|s| !s.is_empty()) {
        if bmin.iter().chain(bmax.iter()).any(|s| s.is_empty()) {
            return Err(ExchangeError::Invalid("incomplete reconstruction bounds".into()));
        }
        cam.reconstruction.bounds = Some((
            [parse_f64(bmin[0], "bounds_min_x")?, parse_f64(bmin[1], "bounds_min_y")?, parse_f64(bmin[2], "bounds_min_z")?],
            [parse_f64(bmax[0], "bounds_max_x")?, parse_f64(bmax[1], "bounds_max_y")?, parse_f64(bmax[2], "bounds_max_z")?],
        ));
    }
    cam.equipment.rig_id = opt_string(g("rig_id")?)?;
    cam.equipment.mount = opt_string(g("mount")?)?;
    cam.equipment.sensor_id = opt_string(g("sensor_id")?)?;
    cam.equipment.notes = checked_string(g("notes")?)?;
    cam.provenance.source.path = checked_string(g("prov_path")?)?;
    cam.provenance.source.sha256 = opt_string(g("prov_sha256")?)?;
    cam.provenance.source.importer_version = parse_u32(g("prov_importer_version")?, "prov_importer_version")?;
    cam.provenance.revision = parse_u64(g("prov_revision")?, "prov_revision")?;
    Ok(cam)
}

fn attach_motion(cameras: &mut [CameraEntity], header: Option<&Vec<String>>, rows: &[Vec<String>], _report: &mut ExchangeReport) -> Result<(), ExchangeError> {
    let Some(header) = header else {
        return Ok(());
    };
    for row in rows {
        let id = CameraId(parse_u64(col(header, row, "camera_id")?, "camera_id")?);
        let cam = cameras.iter_mut().find(|c| c.id == id).ok_or_else(|| ExchangeError::Invalid(format!("motion row for unknown camera {}", id.0)))?;
        if cam.motion.keyframes.len() >= MAX_KEYFRAMES {
            return Err(ExchangeError::Invalid("too many keyframes".into()));
        }
        let fl = col(header, row, "focal_length_mm")?;
        cam.motion.keyframes.push(MotionKeyframe {
            time: Tick(parse_i64(col(header, row, "time")?, "time")?),
            position: [
                parse_f64(col(header, row, "pos_x")?, "pos_x")?,
                parse_f64(col(header, row, "pos_y")?, "pos_y")?,
                parse_f64(col(header, row, "pos_z")?, "pos_z")?,
            ],
            rotation: [
                parse_f64(col(header, row, "rot_w")?, "rot_w")?,
                parse_f64(col(header, row, "rot_x")?, "rot_x")?,
                parse_f64(col(header, row, "rot_y")?, "rot_y")?,
                parse_f64(col(header, row, "rot_z")?, "rot_z")?,
            ],
            focal_length_mm: if fl.is_empty() { None } else { Some(parse_f64(fl, "focal_length_mm")?) },
        });
    }
    Ok(())
}

fn attach_tracks(cameras: &mut [CameraEntity], header: Option<&Vec<String>>, rows: &[Vec<String>], _report: &mut ExchangeReport) -> Result<(), ExchangeError> {
    let Some(header) = header else {
        return Ok(());
    };
    for row in rows {
        let id = CameraId(parse_u64(col(header, row, "camera_id")?, "camera_id")?);
        let cam = cameras.iter_mut().find(|c| c.id == id).ok_or_else(|| ExchangeError::Invalid(format!("track row for unknown camera {}", id.0)))?;
        cam.tracking.tracks.push(TrackRef {
            track_id: parse_u64(col(header, row, "track_id")?, "track_id")?,
            method: checked_string(col(header, row, "method")?)?,
            confidence: parse_f64(col(header, row, "confidence")?, "confidence")?,
            status: match col(header, row, "status")? {
                "Active" => TrackStatus::Active,
                "Lost" => TrackStatus::Lost,
                "Finished" => TrackStatus::Finished,
                other => return Err(ExchangeError::Invalid(format!("unknown track status {other:?}"))),
            },
        });
    }
    Ok(())
}

fn attach_indexed_f64(cameras: &mut [CameraEntity], header: Option<&Vec<String>>, rows: &[Vec<String>], rational: bool) -> Result<(), ExchangeError> {
    let Some(header) = header else {
        return Ok(());
    };
    for row in rows {
        let id = CameraId(parse_u64(col(header, row, "camera_id")?, "camera_id")?);
        let cam = cameras.iter_mut().find(|c| c.id == id).ok_or_else(|| ExchangeError::Invalid(format!("coeff row for unknown camera {}", id.0)))?;
        let value = parse_f64(col(header, row, "value")?, "value")?;
        if rational {
            match &mut cam.intrinsics.distortion {
                Distortion::Rational { coeffs } => coeffs.push(value),
                _ => return Err(ExchangeError::Invalid("rational distortion coeff for a camera that is not Rational".into())),
            }
        } else {
            cam.calibration.distortion_coeffs.push(value);
        }
    }
    Ok(())
}

fn attach_matrix(cameras: &mut [CameraEntity], header: Option<&Vec<String>>, rows: &[Vec<String>]) -> Result<(), ExchangeError> {
    let Some(header) = header else {
        return Ok(());
    };
    for row in rows {
        let id = CameraId(parse_u64(col(header, row, "camera_id")?, "camera_id")?);
        let cam = cameras.iter_mut().find(|c| c.id == id).ok_or_else(|| ExchangeError::Invalid(format!("matrix row for unknown camera {}", id.0)))?;
        let r = parse_u64(col(header, row, "row")?, "row")?;
        let c = parse_u64(col(header, row, "col")?, "col")?;
        if r > 2 || c > 2 {
            return Err(ExchangeError::Invalid("intrinsic_matrix index out of range".into()));
        }
        let (r, c) = (r as usize, c as usize);
        let m = cam.calibration.intrinsic_matrix.get_or_insert([[0.0; 3]; 3]);
        m[r][c] = parse_f64(col(header, row, "value")?, "value")?;
    }
    Ok(())
}

fn attach_derivations(cameras: &mut [CameraEntity], header: Option<&Vec<String>>, rows: &[Vec<String>]) -> Result<(), ExchangeError> {
    let Some(header) = header else {
        return Ok(());
    };
    for row in rows {
        let id = CameraId(parse_u64(col(header, row, "camera_id")?, "camera_id")?);
        let cam = cameras.iter_mut().find(|c| c.id == id).ok_or_else(|| ExchangeError::Invalid(format!("derivation row for unknown camera {}", id.0)))?;
        let inputs = col(header, row, "inputs")?;
        cam.provenance.derived.push(Derivation {
            op: checked_string(col(header, row, "op")?)?,
            inputs: if inputs.is_empty() { Vec::new() } else { inputs.split('|').map(|s| s.to_string()).collect() },
            at: Tick(parse_i64(col(header, row, "at")?, "at")?),
        });
    }
    Ok(())
}

fn col<'a>(header: &[String], row: &'a [String], name: &str) -> Result<&'a str, ExchangeError> {
    let idx = header.iter().position(|h| h == name).ok_or_else(|| ExchangeError::Invalid(format!("missing column {name}")))?;
    row.get(idx).map(String::as_str).ok_or_else(|| ExchangeError::Invalid(format!("row is missing column {name}")))
}

fn split_csv_line(line: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut chars = line.chars().peekable();
    let mut quoted = false;
    while let Some(ch) = chars.next() {
        if quoted {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    cur.push('"');
                } else {
                    quoted = false;
                }
            } else {
                cur.push(ch);
            }
        } else if ch == '"' {
            if !cur.is_empty() {
                return Err("quote inside an unquoted field".into());
            }
            quoted = true;
        } else if ch == ',' {
            out.push(std::mem::take(&mut cur));
        } else {
            cur.push(ch);
        }
        if cur.len() > MAX_STRING_LEN {
            return Err("CSV field exceeds the length limit".into());
        }
    }
    if quoted {
        return Err("unclosed quoted field".into());
    }
    out.push(cur);
    Ok(out)
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
}

fn join_row<'a>(fields: impl IntoIterator<Item = &'a str>) -> String {
    fields.into_iter().map(csv_escape).collect::<Vec<_>>().join(",")
}

fn join_owned<const N: usize>(fields: [String; N]) -> String {
    fields.iter().map(|s| csv_escape(s)).collect::<Vec<_>>().join(",")
}

fn push_meta(out: &mut String, key: &str, value: &str) {
    out.push('#');
    out.push(' ');
    out.push_str(key);
    out.push(',');
    out.push_str(&csv_escape(value));
    out.push('\n');
}

fn fmt_f64(v: f64) -> Result<String, ExchangeError> {
    if !v.is_finite() {
        return Err(ExchangeError::Invalid("non-finite number cannot be written".into()));
    }
    serde_json::Number::from_f64(v).map(|n| n.to_string()).ok_or_else(|| ExchangeError::Invalid("non-finite number cannot be written".into()))
}

fn opt_f64(v: Option<f64>) -> Result<String, ExchangeError> {
    match v {
        Some(x) => fmt_f64(x),
        None => Ok(String::new()),
    }
}

fn parse_f64(s: &str, name: &str) -> Result<f64, ExchangeError> {
    let v: f64 = s.parse().map_err(|_| ExchangeError::Invalid(format!("{name} is not a number")))?;
    if !v.is_finite() {
        return Err(ExchangeError::Invalid(format!("{name} is not finite")));
    }
    Ok(v)
}

fn opt_f64_parse(s: &str, name: &str) -> Result<Option<f64>, ExchangeError> {
    if s.is_empty() { Ok(None) } else { Ok(Some(parse_f64(s, name)?)) }
}

fn parse_i64(s: &str, name: &str) -> Result<i64, ExchangeError> {
    s.parse().map_err(|_| ExchangeError::Invalid(format!("{name} is not an integer")))
}

fn parse_u64(s: &str, name: &str) -> Result<u64, ExchangeError> {
    s.parse().map_err(|_| ExchangeError::Invalid(format!("{name} is not an unsigned integer")))
}

fn parse_u32(s: &str, name: &str) -> Result<u32, ExchangeError> {
    s.parse().map_err(|_| ExchangeError::Invalid(format!("{name} is not an unsigned integer")))
}

fn opt_u64(s: &str) -> Result<Option<u64>, ExchangeError> {
    if s.is_empty() { Ok(None) } else { Ok(Some(parse_u64(s, "id")?)) }
}

fn opt_tick(s: &str) -> Result<Option<Tick>, ExchangeError> {
    if s.is_empty() { Ok(None) } else { Ok(Some(Tick(parse_i64(s, "tick")?))) }
}

fn parse_bool(s: &str, name: &str) -> Result<bool, ExchangeError> {
    match s {
        "true" | "1" => Ok(true),
        "false" | "0" | "" => Ok(false),
        _ => Err(ExchangeError::Invalid(format!("{name} is not a boolean"))),
    }
}

fn bool_str(v: bool) -> &'static str {
    if v { "true" } else { "false" }
}

fn checked_string(s: &str) -> Result<String, ExchangeError> {
    if s.len() > MAX_STRING_LEN {
        return Err(ExchangeError::Invalid("string field exceeds the length limit".into()));
    }
    Ok(s.to_string())
}

fn opt_string(s: &str) -> Result<Option<String>, ExchangeError> {
    if s.is_empty() { Ok(None) } else { Ok(Some(checked_string(s)?)) }
}

fn parse_handedness(s: &str) -> Result<Handedness, ExchangeError> {
    match s {
        "right" => Ok(Handedness::Right),
        "left" => Ok(Handedness::Left),
        _ => Err(ExchangeError::Invalid(format!("unknown handedness {s:?}"))),
    }
}

fn parse_up(s: &str) -> Result<UpAxis, ExchangeError> {
    match s {
        "Y" => Ok(UpAxis::Y),
        "Z" => Ok(UpAxis::Z),
        _ => Err(ExchangeError::Invalid(format!("unknown up_axis {s:?}"))),
    }
}

fn parse_forward(s: &str) -> Result<ForwardAxis, ExchangeError> {
    match s {
        "-Z" => Ok(ForwardAxis::NegZ),
        "+Z" => Ok(ForwardAxis::PosZ),
        "-Y" => Ok(ForwardAxis::NegY),
        "+Y" => Ok(ForwardAxis::PosY),
        _ => Err(ExchangeError::Invalid(format!("unknown forward_axis {s:?}"))),
    }
}

fn parse_length(s: &str) -> Result<LengthUnit, ExchangeError> {
    match s {
        "metre" => Ok(LengthUnit::Metre),
        "millimetre" => Ok(LengthUnit::Millimetre),
        "centimetre" => Ok(LengthUnit::Centimetre),
        _ => Err(ExchangeError::Invalid(format!("unknown length unit {s:?}"))),
    }
}

fn parse_focal(s: &str) -> Result<FocalUnit, ExchangeError> {
    match s {
        "millimetre" => Ok(FocalUnit::Millimetre),
        "metre" => Ok(FocalUnit::Metre),
        _ => Err(ExchangeError::Invalid(format!("unknown focal/sensor unit {s:?}"))),
    }
}

fn parse_angle(s: &str) -> Result<AngleUnit, ExchangeError> {
    match s {
        "quaternion" => Ok(AngleUnit::Quaternion),
        _ => Err(ExchangeError::Invalid(format!("unknown angle unit {s:?}"))),
    }
}

fn parse_time(s: &str) -> Result<TimeUnit, ExchangeError> {
    match s {
        "tick" => Ok(TimeUnit::Tick),
        "frame" => Ok(TimeUnit::Frame),
        _ => Err(ExchangeError::Invalid(format!("unknown time unit {s:?}"))),
    }
}

fn status_name(s: TrackStatus) -> &'static str {
    match s {
        TrackStatus::Active => "Active",
        TrackStatus::Lost => "Lost",
        TrackStatus::Finished => "Finished",
    }
}

fn interp_name(s: Interpolation) -> &'static str {
    match s {
        Interpolation::Linear => "Linear",
        Interpolation::Cubic => "Cubic",
    }
}

fn calib_name(s: CalibrationMethod) -> &'static str {
    match s {
        CalibrationMethod::Manual => "Manual",
        CalibrationMethod::Checkerboard => "Checkerboard",
        CalibrationMethod::Charuco => "Charuco",
        CalibrationMethod::AprilTag => "AprilTag",
        CalibrationMethod::Imported => "Imported",
    }
}

fn tc_name(s: TimecodeFormat) -> &'static str {
    match s {
        TimecodeFormat::Unknown => "Unknown",
        TimecodeFormat::Smpte12M => "Smpte12M",
        TimecodeFormat::Atsc => "Atsc",
    }
}
