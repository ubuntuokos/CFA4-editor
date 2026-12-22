//! Walk a JSON value and report keys the F5/F1 schema does not store.

use serde_json::Value;

use super::report::ExchangeReport;
use super::schema::MAX_STRING_LEN;

const DOC_KEYS: &[&str] = &["schema", "schema_version", "coordinate_system", "units", "timebase", "cameras", "active_camera"];
const CS_KEYS: &[&str] = &["handedness", "up_axis", "forward_axis"];
const UNIT_KEYS: &[&str] = &["length", "focal_length", "sensor", "angle", "time"];
const TB_KEYS: &[&str] = &["ticks_per_second", "default_frame_rate"];
const RATE_KEYS: &[&str] = &["num", "den"];
const CAM_KEYS: &[&str] =
    &["id", "identity", "intrinsics", "extrinsics", "optics", "motion", "tracking", "calibration", "timeline", "reconstruction", "equipment", "provenance"];
const IDENTITY_KEYS: &[&str] = &["name", "source"];
const INTR_KEYS: &[&str] = &["focal_length_mm", "sensor_width_mm", "sensor_height_mm", "principal_point_px", "distortion", "skew"];
const EXTR_KEYS: &[&str] = &["position", "rotation", "parent"];
const OPT_KEYS: &[&str] = &["aperture_f", "focus_distance_m", "lens_model", "anamorphic", "squeeze"];
const MOT_KEYS: &[&str] = &["keyframes", "interpolation", "smoothing"];
const KF_KEYS: &[&str] = &["time", "position", "rotation", "focal_length_mm"];
const TR_KEYS: &[&str] = &["tracks", "last_solve"];
const TRACK_KEYS: &[&str] = &["track_id", "method", "confidence", "status"];
const CAL_KEYS: &[&str] = &["method", "intrinsic_matrix", "distortion_coeffs", "residual_rms_px", "calibrated_at", "source"];
const CAL_SRC_KEYS: &[&str] = &["description"];
const TL_KEYS: &[&str] = &["start", "end", "frame_rate", "timecode_format", "drop_frame"];
const REC_KEYS: &[&str] = &["solver", "solved_at", "reprojection_rms_px", "point_count", "point_cloud", "bounds"];
const PC_KEYS: &[&str] = &["path", "sha256", "count"];
const EQ_KEYS: &[&str] = &["rig_id", "mount", "sensor_id", "notes"];
const PROV_KEYS: &[&str] = &["source", "derived", "revision"];
const SRC_KEYS: &[&str] = &["path", "sha256", "importer_version"];
const DER_KEYS: &[&str] = &["op", "inputs", "at"];
const DIST_NONE: &[&str] = &["kind"];
const DIST_BC: &[&str] = &["kind", "k1", "k2", "k3", "p1", "p2"];
const DIST_RAT: &[&str] = &["kind", "coeffs"];

pub fn report_unknown_fields(v: &Value, report: &mut ExchangeReport) {
    let Some(obj) = v.as_object() else {
        return;
    };
    report_unknown(obj, DOC_KEYS, "document", report);
    if let Some(cs) = obj.get("coordinate_system").and_then(Value::as_object) {
        report_unknown(cs, CS_KEYS, "coordinate_system", report);
    }
    if let Some(u) = obj.get("units").and_then(Value::as_object) {
        report_unknown(u, UNIT_KEYS, "units", report);
    }
    if let Some(tb) = obj.get("timebase").and_then(Value::as_object) {
        report_unknown(tb, TB_KEYS, "timebase", report);
        if let Some(r) = tb.get("default_frame_rate").and_then(Value::as_object) {
            report_unknown(r, RATE_KEYS, "timebase.default_frame_rate", report);
        }
    }
    if let Some(cams) = obj.get("cameras").and_then(Value::as_array) {
        for (i, cam) in cams.iter().enumerate() {
            report_camera(cam, &format!("cameras[{i}]"), report);
        }
    }
}

fn report_camera(v: &Value, loc: &str, report: &mut ExchangeReport) {
    let Some(obj) = v.as_object() else {
        return;
    };
    report_unknown(obj, CAM_KEYS, loc, report);
    if let Some(id) = obj.get("identity") {
        report_identity(id, &format!("{loc}.identity"), report);
    }
    if let Some(intr) = obj.get("intrinsics").and_then(Value::as_object) {
        report_unknown(intr, INTR_KEYS, &format!("{loc}.intrinsics"), report);
        if let Some(d) = intr.get("distortion") {
            report_distortion(d, &format!("{loc}.intrinsics.distortion"), report);
        }
    }
    if let Some(ex) = obj.get("extrinsics").and_then(Value::as_object) {
        report_unknown(ex, EXTR_KEYS, &format!("{loc}.extrinsics"), report);
    }
    if let Some(op) = obj.get("optics").and_then(Value::as_object) {
        report_unknown(op, OPT_KEYS, &format!("{loc}.optics"), report);
    }
    if let Some(m) = obj.get("motion").and_then(Value::as_object) {
        report_unknown(m, MOT_KEYS, &format!("{loc}.motion"), report);
        if let Some(kfs) = m.get("keyframes").and_then(Value::as_array) {
            for (i, kf) in kfs.iter().enumerate() {
                if let Some(k) = kf.as_object() {
                    report_unknown(k, KF_KEYS, &format!("{loc}.motion.keyframes[{i}]"), report);
                }
            }
        }
    }
    if let Some(t) = obj.get("tracking").and_then(Value::as_object) {
        report_unknown(t, TR_KEYS, &format!("{loc}.tracking"), report);
        if let Some(tracks) = t.get("tracks").and_then(Value::as_array) {
            for (i, tr) in tracks.iter().enumerate() {
                if let Some(row) = tr.as_object() {
                    report_unknown(row, TRACK_KEYS, &format!("{loc}.tracking.tracks[{i}]"), report);
                }
            }
        }
    }
    if let Some(c) = obj.get("calibration").and_then(Value::as_object) {
        report_unknown(c, CAL_KEYS, &format!("{loc}.calibration"), report);
        if let Some(src) = c.get("source").and_then(Value::as_object) {
            report_unknown(src, CAL_SRC_KEYS, &format!("{loc}.calibration.source"), report);
        }
    }
    if let Some(tl) = obj.get("timeline").and_then(Value::as_object) {
        report_unknown(tl, TL_KEYS, &format!("{loc}.timeline"), report);
        if let Some(r) = tl.get("frame_rate").and_then(Value::as_object) {
            report_unknown(r, RATE_KEYS, &format!("{loc}.timeline.frame_rate"), report);
        }
    }
    if let Some(r) = obj.get("reconstruction").and_then(Value::as_object) {
        report_unknown(r, REC_KEYS, &format!("{loc}.reconstruction"), report);
        if let Some(pc) = r.get("point_cloud").and_then(Value::as_object) {
            report_unknown(pc, PC_KEYS, &format!("{loc}.reconstruction.point_cloud"), report);
        }
    }
    if let Some(e) = obj.get("equipment").and_then(Value::as_object) {
        report_unknown(e, EQ_KEYS, &format!("{loc}.equipment"), report);
    }
    if let Some(p) = obj.get("provenance").and_then(Value::as_object) {
        report_unknown(p, PROV_KEYS, &format!("{loc}.provenance"), report);
        if let Some(src) = p.get("source").and_then(Value::as_object) {
            report_unknown(src, SRC_KEYS, &format!("{loc}.provenance.source"), report);
        }
        if let Some(der) = p.get("derived").and_then(Value::as_array) {
            for (i, d) in der.iter().enumerate() {
                if let Some(row) = d.as_object() {
                    report_unknown(row, DER_KEYS, &format!("{loc}.provenance.derived[{i}]"), report);
                }
            }
        }
    }
}

fn report_identity(v: &Value, loc: &str, report: &mut ExchangeReport) {
    let Some(obj) = v.as_object() else {
        return;
    };
    report_unknown(obj, IDENTITY_KEYS, loc, report);
    match obj.get("source") {
        Some(Value::String(_)) | None => {}
        Some(Value::Object(map)) => {
            if map.len() != 1 {
                report.unsupported_at(loc, "exchange.unknown_field", "identity.source must be one tagged variant");
                return;
            }
            if let Some(inner) = map.get("Dng").and_then(Value::as_object) {
                report_unknown(inner, &["make", "model"], &format!("{loc}.source.Dng"), report);
            } else if let Some(inner) = map.get("Imported").and_then(Value::as_object) {
                report_unknown(inner, &["format", "path_hash"], &format!("{loc}.source.Imported"), report);
            } else if !(map.contains_key("Manual") || map.contains_key("Virtual")) {
                report.unsupported_at(loc, "exchange.unknown_field", "unknown identity.source variant");
            }
        }
        Some(_) => report.unsupported_at(loc, "exchange.unknown_field", "identity.source has an unexpected type"),
    }
}

fn report_distortion(v: &Value, loc: &str, report: &mut ExchangeReport) {
    let Some(obj) = v.as_object() else {
        return;
    };
    let kind = obj.get("kind").and_then(Value::as_str).unwrap_or("");
    let keys = match kind {
        "None" => DIST_NONE,
        "BrownConrady" => DIST_BC,
        "Rational" => DIST_RAT,
        _ => {
            report.unsupported_at(loc, "exchange.unknown_field", format!("unknown distortion kind {kind:?}"));
            return;
        }
    };
    report_unknown(obj, keys, loc, report);
}

fn report_unknown(obj: &serde_json::Map<String, Value>, known: &[&str], loc: &str, report: &mut ExchangeReport) {
    for (k, v) in obj {
        if !known.contains(&k.as_str()) {
            report.unsupported_at(loc, "exchange.unknown_field", format!("unknown field {k:?} was not imported"));
        }
        if let Value::String(s) = v
            && s.len() > MAX_STRING_LEN
        {
            report.unsupported_at(loc, "exchange.string_too_long", format!("field {k:?} exceeds {MAX_STRING_LEN} bytes"));
        }
    }
}
