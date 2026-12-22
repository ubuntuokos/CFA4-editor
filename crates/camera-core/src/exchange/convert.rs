//! Unit, axis and timebase conversion for Tracking Exchange (F5).
//!
//! Import always lands in the native Camera Core conventions. Export may emit a
//! requested convention; every conversion is recorded on the report.

use crate::entity::{CameraEntity, CameraProject};
use crate::exchange::report::ExchangeReport;
use crate::exchange::schema::{AngleUnit, CoordinateSystem, ExchangeUnits, FocalUnit, ForwardAxis, Handedness, LengthUnit, TimeUnit, Timebase};
use crate::units::{Quat, quat_normalize};
use cfa4_time::{TICKS_PER_SECOND, Tick};

use super::ExchangeError;

type Mat3 = [[f64; 3]; 3];

pub fn length_to_metre(v: f64, unit: LengthUnit) -> f64 {
    match unit {
        LengthUnit::Metre => v,
        LengthUnit::Millimetre => v / 1000.0,
        LengthUnit::Centimetre => v / 100.0,
    }
}

pub fn length_from_metre(v: f64, unit: LengthUnit) -> f64 {
    match unit {
        LengthUnit::Metre => v,
        LengthUnit::Millimetre => v * 1000.0,
        LengthUnit::Centimetre => v * 100.0,
    }
}

pub fn focal_to_mm(v: f64, unit: FocalUnit) -> f64 {
    match unit {
        FocalUnit::Millimetre => v,
        FocalUnit::Metre => v * 1000.0,
    }
}

pub fn focal_from_mm(v: f64, unit: FocalUnit) -> f64 {
    match unit {
        FocalUnit::Millimetre => v,
        FocalUnit::Metre => v / 1000.0,
    }
}

/// Map a document-space position into native right-handed Y-up metres.
pub fn position_to_native(p: [f64; 3], cs: &CoordinateSystem, length: LengthUnit) -> [f64; 3] {
    let m = [length_to_metre(p[0], length), length_to_metre(p[1], length), length_to_metre(p[2], length)];
    apply_mat(basis_to_native(cs), m)
}

/// Map a native position into the document convention.
pub fn position_from_native(p: [f64; 3], cs: &CoordinateSystem, length: LengthUnit) -> [f64; 3] {
    let n = apply_mat(basis_from_native(cs), p);
    [length_from_metre(n[0], length), length_from_metre(n[1], length), length_from_metre(n[2], length)]
}

pub fn rotation_to_native(q: Quat, cs: &CoordinateSystem) -> Option<Quat> {
    rotate_quat(q, basis_to_native(cs))
}

pub fn rotation_from_native(q: Quat, cs: &CoordinateSystem) -> Option<Quat> {
    rotate_quat(q, basis_from_native(cs))
}

fn basis_to_native(cs: &CoordinateSystem) -> Mat3 {
    // Start from the document axes, then map into native (right, Y-up, -Z forward).
    let mut m = identity();
    if cs.up_axis == crate::exchange::schema::UpAxis::Z {
        // Z-up (x, y, z) -> Y-up (x, z, -y)
        m = [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, -1.0, 0.0]];
    }
    if cs.handedness == Handedness::Left {
        m = mul(reflect_z(), m);
    }
    // Forward axis is recorded for the reader; native cameras look down -Z.
    // +Z forward is a 180° yaw after the up-axis map.
    if matches!(cs.forward_axis, ForwardAxis::PosZ | ForwardAxis::PosY) {
        m = mul([[-1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]], m);
    }
    m
}

fn basis_from_native(cs: &CoordinateSystem) -> Mat3 {
    invert_orthogonal(basis_to_native(cs))
}

fn identity() -> Mat3 {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]
}

fn reflect_z() -> Mat3 {
    [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]]
}

fn mul(a: Mat3, b: Mat3) -> Mat3 {
    let mut o = [[0.0; 3]; 3];
    for r in 0..3 {
        for c in 0..3 {
            o[r][c] = a[r][0] * b[0][c] + a[r][1] * b[1][c] + a[r][2] * b[2][c];
        }
    }
    o
}

fn apply_mat(m: Mat3, p: [f64; 3]) -> [f64; 3] {
    [m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2], m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2], m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2]]
}

fn invert_orthogonal(m: Mat3) -> Mat3 {
    // Inverse of an orthogonal matrix (including reflections) is its transpose.
    [[m[0][0], m[1][0], m[2][0]], [m[0][1], m[1][1], m[2][1]], [m[0][2], m[1][2], m[2][2]]]
}

fn quat_to_mat(q: Quat) -> Mat3 {
    let (w, x, y, z) = (q[0], q[1], q[2], q[3]);
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - w * z), 2.0 * (x * z + w * y)],
        [2.0 * (x * y + w * z), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - w * x)],
        [2.0 * (x * z - w * y), 2.0 * (y * z + w * x), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

fn mat_to_quat(m: Mat3) -> Option<Quat> {
    let trace = m[0][0] + m[1][1] + m[2][2];
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        if s == 0.0 || !s.is_finite() {
            return None;
        }
        [(0.25 * s), (m[2][1] - m[1][2]) / s, (m[0][2] - m[2][0]) / s, (m[1][0] - m[0][1]) / s]
    } else if m[0][0] > m[1][1] && m[0][0] > m[2][2] {
        let s = (1.0 + m[0][0] - m[1][1] - m[2][2]).sqrt() * 2.0;
        if s == 0.0 || !s.is_finite() {
            return None;
        }
        [(m[2][1] - m[1][2]) / s, 0.25 * s, (m[0][1] + m[1][0]) / s, (m[0][2] + m[2][0]) / s]
    } else if m[1][1] > m[2][2] {
        let s = (1.0 + m[1][1] - m[0][0] - m[2][2]).sqrt() * 2.0;
        if s == 0.0 || !s.is_finite() {
            return None;
        }
        [(m[0][2] - m[2][0]) / s, (m[0][1] + m[1][0]) / s, 0.25 * s, (m[1][2] + m[2][1]) / s]
    } else {
        let s = (1.0 + m[2][2] - m[0][0] - m[1][1]).sqrt() * 2.0;
        if s == 0.0 || !s.is_finite() {
            return None;
        }
        [(m[1][0] - m[0][1]) / s, (m[0][2] + m[2][0]) / s, (m[1][2] + m[2][1]) / s, 0.25 * s]
    };
    quat_normalize(q)
}

fn rotate_quat(q: Quat, basis: Mat3) -> Option<Quat> {
    let r = quat_to_mat(q);
    // R' = B R B^T, then restore a proper rotation if B is a reflection.
    let bt = invert_orthogonal(basis);
    let mut rp = mul(mul(basis, r), bt);
    if det(basis) < 0.0 {
        // Keep a right-handed stored quaternion: undo the reflection on the result.
        rp = mul(reflect_z(), rp);
    }
    mat_to_quat(rp)
}

fn det(m: Mat3) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn scale_tick(t: Tick, from_tps: i64, to_tps: i64) -> Result<Tick, ExchangeError> {
    if from_tps <= 0 || to_tps <= 0 {
        return Err(ExchangeError::Invalid("ticks_per_second must be positive".into()));
    }
    if from_tps == to_tps {
        return Ok(t);
    }
    let n = (t.0 as i128).checked_mul(to_tps as i128).ok_or_else(|| ExchangeError::Invalid("tick conversion overflow".into()))?;
    if n % (from_tps as i128) != 0 {
        return Err(ExchangeError::Invalid(format!("tick {} at {from_tps}/s is not exact at {to_tps}/s", t.0)));
    }
    let v = n / (from_tps as i128);
    if v < i64::MIN as i128 || v > i64::MAX as i128 {
        return Err(ExchangeError::Invalid("tick conversion overflow".into()));
    }
    Ok(Tick(v as i64))
}

fn frame_to_tick(frame: i64, rate_num: i64, rate_den: i64) -> Result<Tick, ExchangeError> {
    if rate_num <= 0 || rate_den <= 0 {
        return Err(ExchangeError::Invalid("frame rate must be positive".into()));
    }
    let n = (frame as i128)
        .checked_mul(TICKS_PER_SECOND as i128)
        .and_then(|v| v.checked_mul(rate_den as i128))
        .ok_or_else(|| ExchangeError::Invalid("frame-to-tick overflow".into()))?;
    if n % (rate_num as i128) != 0 {
        return Err(ExchangeError::Invalid(format!("frame {frame} is not an exact tick at {rate_num}/{rate_den}")));
    }
    let v = n / (rate_num as i128);
    if v < i64::MIN as i128 || v > i64::MAX as i128 {
        return Err(ExchangeError::Invalid("frame-to-tick overflow".into()));
    }
    Ok(Tick(v as i64))
}

fn tick_to_frame(t: Tick, rate_num: i64, rate_den: i64) -> Result<i64, ExchangeError> {
    if rate_num <= 0 || rate_den <= 0 {
        return Err(ExchangeError::Invalid("frame rate must be positive".into()));
    }
    let n = (t.0 as i128).checked_mul(rate_num as i128).ok_or_else(|| ExchangeError::Invalid("tick-to-frame overflow".into()))?;
    let d = (TICKS_PER_SECOND as i128).checked_mul(rate_den as i128).ok_or_else(|| ExchangeError::Invalid("tick-to-frame overflow".into()))?;
    if d == 0 || n % d != 0 {
        return Err(ExchangeError::Invalid(format!("tick {} is not an exact frame at {rate_num}/{rate_den}", t.0)));
    }
    let v = n / d;
    if v < i64::MIN as i128 || v > i64::MAX as i128 {
        return Err(ExchangeError::Invalid("tick-to-frame overflow".into()));
    }
    Ok(v as i64)
}

fn convert_time_to_native(t: Tick, units: &ExchangeUnits, timebase: &Timebase, rate_num: i64, rate_den: i64) -> Result<Tick, ExchangeError> {
    let as_tick = match units.time {
        TimeUnit::Tick => t,
        TimeUnit::Frame => frame_to_tick(t.0, rate_num, rate_den)?,
    };
    scale_tick(as_tick, timebase.ticks_per_second, TICKS_PER_SECOND)
}

fn convert_time_from_native(t: Tick, units: &ExchangeUnits, timebase: &Timebase, rate_num: i64, rate_den: i64) -> Result<Tick, ExchangeError> {
    let scaled = scale_tick(t, TICKS_PER_SECOND, timebase.ticks_per_second)?;
    match units.time {
        TimeUnit::Tick => Ok(scaled),
        TimeUnit::Frame => Ok(Tick(tick_to_frame(scaled, rate_num, rate_den)?)),
    }
}

fn convert_camera_to_native(cam: &mut CameraEntity, cs: &CoordinateSystem, units: &ExchangeUnits, timebase: &Timebase) -> Result<(), ExchangeError> {
    cam.extrinsics.position = position_to_native(cam.extrinsics.position, cs, units.length);
    cam.extrinsics.rotation =
        rotation_to_native(cam.extrinsics.rotation, cs).ok_or_else(|| ExchangeError::Invalid("rotation could not be converted".into()))?;
    cam.intrinsics.focal_length_mm = focal_to_mm(cam.intrinsics.focal_length_mm, units.focal_length);
    cam.intrinsics.sensor_width_mm = focal_to_mm(cam.intrinsics.sensor_width_mm, units.sensor);
    cam.intrinsics.sensor_height_mm = focal_to_mm(cam.intrinsics.sensor_height_mm, units.sensor);
    if let Some(d) = cam.optics.focus_distance_m {
        cam.optics.focus_distance_m = Some(length_to_metre(d, units.length));
    }
    let num = cam.timeline.frame_rate.num;
    let den = cam.timeline.frame_rate.den;
    cam.timeline.start = convert_time_to_native(cam.timeline.start, units, timebase, num, den)?;
    if let Some(end) = cam.timeline.end {
        cam.timeline.end = Some(convert_time_to_native(end, units, timebase, num, den)?);
    }
    if let Some(t) = cam.tracking.last_solve {
        cam.tracking.last_solve = Some(convert_time_to_native(t, units, timebase, num, den)?);
    }
    if let Some(t) = cam.calibration.calibrated_at {
        cam.calibration.calibrated_at = Some(convert_time_to_native(t, units, timebase, num, den)?);
    }
    if let Some(t) = cam.reconstruction.solved_at {
        cam.reconstruction.solved_at = Some(convert_time_to_native(t, units, timebase, num, den)?);
    }
    for d in &mut cam.provenance.derived {
        d.at = convert_time_to_native(d.at, units, timebase, num, den)?;
    }
    for k in &mut cam.motion.keyframes {
        k.time = convert_time_to_native(k.time, units, timebase, num, den)?;
        k.position = position_to_native(k.position, cs, units.length);
        k.rotation = rotation_to_native(k.rotation, cs).ok_or_else(|| ExchangeError::Invalid("keyframe rotation could not be converted".into()))?;
        if let Some(f) = k.focal_length_mm {
            k.focal_length_mm = Some(focal_to_mm(f, units.focal_length));
        }
    }
    if let Some((mn, mx)) = cam.reconstruction.bounds {
        cam.reconstruction.bounds = Some((position_to_native(mn, cs, units.length), position_to_native(mx, cs, units.length)));
    }
    Ok(())
}

fn convert_camera_from_native(cam: &mut CameraEntity, cs: &CoordinateSystem, units: &ExchangeUnits, timebase: &Timebase) -> Result<(), ExchangeError> {
    cam.extrinsics.position = position_from_native(cam.extrinsics.position, cs, units.length);
    cam.extrinsics.rotation =
        rotation_from_native(cam.extrinsics.rotation, cs).ok_or_else(|| ExchangeError::Invalid("rotation could not be converted".into()))?;
    cam.intrinsics.focal_length_mm = focal_from_mm(cam.intrinsics.focal_length_mm, units.focal_length);
    cam.intrinsics.sensor_width_mm = focal_from_mm(cam.intrinsics.sensor_width_mm, units.sensor);
    cam.intrinsics.sensor_height_mm = focal_from_mm(cam.intrinsics.sensor_height_mm, units.sensor);
    if let Some(d) = cam.optics.focus_distance_m {
        cam.optics.focus_distance_m = Some(length_from_metre(d, units.length));
    }
    let num = cam.timeline.frame_rate.num;
    let den = cam.timeline.frame_rate.den;
    cam.timeline.start = convert_time_from_native(cam.timeline.start, units, timebase, num, den)?;
    if let Some(end) = cam.timeline.end {
        cam.timeline.end = Some(convert_time_from_native(end, units, timebase, num, den)?);
    }
    if let Some(t) = cam.tracking.last_solve {
        cam.tracking.last_solve = Some(convert_time_from_native(t, units, timebase, num, den)?);
    }
    if let Some(t) = cam.calibration.calibrated_at {
        cam.calibration.calibrated_at = Some(convert_time_from_native(t, units, timebase, num, den)?);
    }
    if let Some(t) = cam.reconstruction.solved_at {
        cam.reconstruction.solved_at = Some(convert_time_from_native(t, units, timebase, num, den)?);
    }
    for d in &mut cam.provenance.derived {
        d.at = convert_time_from_native(d.at, units, timebase, num, den)?;
    }
    for k in &mut cam.motion.keyframes {
        k.time = convert_time_from_native(k.time, units, timebase, num, den)?;
        k.position = position_from_native(k.position, cs, units.length);
        k.rotation = rotation_from_native(k.rotation, cs).ok_or_else(|| ExchangeError::Invalid("keyframe rotation could not be converted".into()))?;
        if let Some(f) = k.focal_length_mm {
            k.focal_length_mm = Some(focal_from_mm(f, units.focal_length));
        }
    }
    if let Some((mn, mx)) = cam.reconstruction.bounds {
        cam.reconstruction.bounds = Some((position_from_native(mn, cs, units.length), position_from_native(mx, cs, units.length)));
    }
    Ok(())
}

/// Convert an imported document into native Camera Core storage.
pub fn document_to_native(
    cameras: &mut [CameraEntity],
    cs: &CoordinateSystem,
    units: &ExchangeUnits,
    timebase: &Timebase,
    report: &mut ExchangeReport,
) -> Result<(), ExchangeError> {
    if units.angle != AngleUnit::Quaternion {
        return Err(ExchangeError::Invalid("only quaternion rotations are supported".into()));
    }
    let native_cs = cs.is_native();
    let native_units = units.is_native() && timebase.ticks_per_second == TICKS_PER_SECOND;
    if native_cs && native_units {
        return Ok(());
    }
    if !native_cs {
        report
            .converted("exchange.coordinate_system", format!("converted {:?} {:?} {:?} into right-handed Y-up -Z", cs.handedness, cs.up_axis, cs.forward_axis));
    }
    if units.length != LengthUnit::Metre {
        report.converted("exchange.units.length", format!("converted {:?} positions into metres", units.length));
    }
    if units.focal_length != FocalUnit::Millimetre {
        report.converted("exchange.units.focal_length", format!("converted {:?} focal length into millimetres", units.focal_length));
    }
    if units.sensor != FocalUnit::Millimetre {
        report.converted("exchange.units.sensor", format!("converted {:?} sensor size into millimetres", units.sensor));
    }
    if units.time != TimeUnit::Tick {
        report.converted("exchange.units.time", "converted frame times into Tick");
    }
    if timebase.ticks_per_second != TICKS_PER_SECOND {
        report.converted("exchange.timebase.ticks_per_second", format!("converted ticks from {}/s into {TICKS_PER_SECOND}/s", timebase.ticks_per_second));
    }
    for cam in cameras {
        convert_camera_to_native(cam, cs, units, timebase)?;
        cam.extrinsics.rotation =
            crate::units::quat_normalize(cam.extrinsics.rotation).ok_or_else(|| ExchangeError::Invalid("rotation is not a usable quaternion".into()))?;
        for k in &mut cam.motion.keyframes {
            k.rotation =
                crate::units::quat_normalize(k.rotation).ok_or_else(|| ExchangeError::Invalid("keyframe rotation is not a usable quaternion".into()))?;
        }
    }
    Ok(())
}

/// Convert native storage into the requested export conventions.
pub fn document_from_native(
    cameras: &mut [CameraEntity],
    cs: &CoordinateSystem,
    units: &ExchangeUnits,
    timebase: &Timebase,
    report: &mut ExchangeReport,
) -> Result<(), ExchangeError> {
    if units.angle != AngleUnit::Quaternion {
        return Err(ExchangeError::Invalid("only quaternion rotations are supported".into()));
    }
    let native_cs = cs.is_native();
    let native_units = units.is_native() && timebase.ticks_per_second == TICKS_PER_SECOND;
    if native_cs && native_units {
        return Ok(());
    }
    if !native_cs {
        report.converted("exchange.coordinate_system", format!("converted native poses into {:?} {:?} {:?}", cs.handedness, cs.up_axis, cs.forward_axis));
    }
    if !units.is_native() || timebase.ticks_per_second != TICKS_PER_SECOND {
        report.converted("exchange.units", "converted native units/timebase into the requested export conventions");
    }
    for cam in cameras {
        convert_camera_from_native(cam, cs, units, timebase)?;
        cam.extrinsics.rotation =
            crate::units::quat_normalize(cam.extrinsics.rotation).ok_or_else(|| ExchangeError::Invalid("rotation is not a usable quaternion".into()))?;
        for k in &mut cam.motion.keyframes {
            k.rotation =
                crate::units::quat_normalize(k.rotation).ok_or_else(|| ExchangeError::Invalid("keyframe rotation is not a usable quaternion".into()))?;
        }
    }
    Ok(())
}

/// Compare two projects field-by-field after a round trip. Differences become report rows.
pub fn diff_projects(before: &CameraProject, after: &CameraProject, report: &mut ExchangeReport) {
    if before.schema_version != after.schema_version {
        report.unsupported("roundtrip.schema_version", format!("{} vs {}", before.schema_version, after.schema_version));
    }
    if before.active_camera != after.active_camera {
        report.unsupported("roundtrip.active_camera", format!("{:?} vs {:?}", before.active_camera, after.active_camera));
    }
    if before.cameras.len() != after.cameras.len() {
        report.unsupported("roundtrip.camera_count", format!("{} vs {}", before.cameras.len(), after.cameras.len()));
    }
    for (id, cam) in &before.cameras {
        match after.cameras.get(id) {
            None => report.unsupported_at(format!("camera {}", id.0), "roundtrip.missing_camera", "camera missing after round trip"),
            Some(other) if cam != other => {
                report.unsupported_at(format!("camera {}", id.0), "roundtrip.camera_mismatch", "camera fields differ after round trip");
            }
            Some(_) => {}
        }
    }
}
