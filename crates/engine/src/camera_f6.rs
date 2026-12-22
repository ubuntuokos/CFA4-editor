//! F6 multi-camera commands and clock adapters.
//!
//! Wires `cfa4-capture` `FrameClocks`, `cfa4-st2110` PTP/RTP clocks and `cfa4-tcsync`
//! LTC labels into Camera Core ticks. No `camera.track.*` / `camera.ctrl.*` /
//! `camera.mark.*` commands (those belong to CFA4-CAMERA-APPS-001).

use cfa4_camera_core::{
    CameraId, ClockSample, ClockSource, Compat, DEVICE_COMPAT, FUSION_ORI_DEG, FUSION_POS_FRAC, FusionCamera, IntrinsicsK, MultiCameraRig, Observation, Pose,
    PoseEstimate, Rational, SYNC_ERROR_FRAMES, apply_shared_frame, device_compat, entity_pose, estimate_multiview_pose, estimate_offsets, fuse_poses,
    locked_sync_error, next_rig_id, tick_from_capture_stream, tick_from_rtp90k, tick_from_tai_ns, tick_from_timecode_frame, unwrap_rtp32, validate_project,
};
use cfa4_capture::FrameClocks;
use cfa4_st2110::clock::PtpTime;
use cfa4_tcsync::ltc::LtcFrame;
use cfa4_time::{FrameRate, Tick};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad};
use crate::{Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal };
    vec![
        c("camera.rig.list", "List Camera Rigs", "{}", list, false),
        c("camera.rig.set", "Set Camera Rig", r#"{"rig":{}}"#, set, true),
        c("camera.rig.delete", "Delete Camera Rig", r#"{"id":n}"#, delete, true),
        c("camera.rig.sync", "Synchronise Camera Rig Clocks", r#"{"samples":[]}"#, sync, false),
        c("camera.rig.calibrate", "Calibrate Camera Rig Shared Frame", r#"{"id":n}"#, calibrate, true),
        c("camera.rig.fuse", "Fuse Multi-View Camera Pose", r#"{"cameras":[],"estimates":[]}"#, fuse, false),
        c("camera.rig.devices", "List Multi-Camera Device Compatibility", "{}", devices, false),
    ]
}

fn list(s: &mut Session, _p: &Value) -> Result<Value> {
    let rigs = serde_json::to_value(&s.project.camera.rigs).map_err(|e| bad("camera.rig.list", e.to_string()))?;
    Ok(json!({ "rigs": rigs }))
}

fn set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.rig.set";
    let raw = p.get("rig").ok_or_else(|| bad(C, "need `rig`"))?;
    let mut rig: MultiCameraRig = serde_json::from_value(raw.clone()).map_err(|e| bad(C, e.to_string()))?;
    let id = s.edit(C, |proj, _| {
        if rig.id.0 == 0 {
            rig.id = next_rig_id(&proj.camera.rigs);
        }
        if let Some(slot) = proj.camera.rigs.iter_mut().find(|r| r.id == rig.id) {
            *slot = rig.clone();
        } else {
            proj.camera.rigs.push(rig.clone());
        }
        validate_project(&proj.camera).map_err(|e| bad(C, e.to_string()))?;
        Ok(rig.id.0)
    })?;
    Ok(json!({ "id": id }))
}

fn delete(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.rig.delete";
    let id = p.get("id").and_then(Value::as_u64).ok_or_else(|| bad(C, "need `id`"))?;
    s.edit(C, |proj, _| {
        let before = proj.camera.rigs.len();
        proj.camera.rigs.retain(|r| r.id.0 != id);
        if proj.camera.rigs.len() == before {
            return Err(bad(C, "unknown rig id"));
        }
        Ok(())
    })?;
    Ok(json!({}))
}

fn parse_source(s: &str) -> Option<ClockSource> {
    Some(match s {
        "localTick" | "LocalTick" => ClockSource::LocalTick,
        "captureStream" | "CaptureStream" => ClockSource::CaptureStream,
        "captureTai" | "CaptureTai" => ClockSource::CaptureTai,
        "st2110Ptp" | "St2110Ptp" => ClockSource::St2110Ptp,
        "st2110Rtp90k" | "St2110Rtp90k" => ClockSource::St2110Rtp90k,
        "ltc" | "Ltc" => ClockSource::Ltc,
        "mtc" | "Mtc" => ClockSource::Mtc,
        _ => return None,
    })
}

fn sync(_s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.rig.sync";
    let arr = p.get("samples").and_then(Value::as_array).ok_or_else(|| bad(C, "need `samples`"))?;
    if arr.len() > 100_000 {
        return Err(bad(C, "too many samples"));
    }
    let mut samples = Vec::with_capacity(arr.len());
    for v in arr {
        let camera = v.get("camera").and_then(Value::as_u64).ok_or_else(|| bad(C, "sample needs `camera`"))?;
        let source = v.get("source").and_then(Value::as_str).and_then(parse_source).ok_or_else(|| bad(C, "sample needs `source`"))?;
        let local = v.get("local").and_then(Value::as_i64).ok_or_else(|| bad(C, "sample needs `local`"))?;
        let reference = v.get("reference").and_then(Value::as_i64).ok_or_else(|| bad(C, "sample needs `reference`"))?;
        samples.push(ClockSample { camera: CameraId(camera), source, local: Tick(local), reference: Tick(reference) });
    }
    let lock = estimate_offsets(&samples).map_err(|e| bad(C, e.to_string()))?;
    let rate = parse_rate(p).unwrap_or(Rational { num: 24, den: 1 });
    let mut event = Vec::new();
    if let Some(ev) = p.get("event").and_then(Value::as_array) {
        for v in ev {
            let camera = v.get("camera").and_then(Value::as_u64).ok_or_else(|| bad(C, "event needs `camera`"))?;
            let local = v.get("local").and_then(Value::as_i64).ok_or_else(|| bad(C, "event needs `local`"))?;
            event.push((CameraId(camera), Tick(local)));
        }
    }
    let err = if event.len() >= 2 { Some(locked_sync_error(&event, &lock, rate).map_err(|e| bad(C, e.to_string()))?) } else { None };
    let offsets: Vec<Value> = lock.offsets.iter().map(|(id, t)| json!({"camera": id.0, "offset": t.0})).collect();
    Ok(json!({
        "offsets": offsets,
        "syncErrorFrames": err,
        "thresholdFrames": SYNC_ERROR_FRAMES,
        "pass": err.is_none_or(|e| e <= SYNC_ERROR_FRAMES),
    }))
}

fn parse_rate(p: &Value) -> Option<Rational> {
    let num = p.get("rateNum").and_then(Value::as_i64)?;
    let den = p.get("rateDen").and_then(Value::as_i64)?;
    Rational::new(num, den).map(|r| r.normalized())
}

fn calibrate(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.rig.calibrate";
    let id = p.get("id").and_then(Value::as_u64).ok_or_else(|| bad(C, "need `id`"))?;
    let rebase = p.get("rebase").and_then(Value::as_bool).unwrap_or(true);
    s.edit(C, |proj, _| {
        let rig = proj.camera.rigs.iter().find(|r| r.id.0 == id).cloned().ok_or_else(|| bad(C, "unknown rig id"))?;
        let mut poses = std::collections::BTreeMap::new();
        for cid in &rig.cameras {
            let cam = proj.camera.cameras.get(cid).ok_or_else(|| bad(C, "rig camera missing"))?;
            poses.insert(*cid, entity_pose(cam).map_err(|e| bad(C, e.to_string()))?);
        }
        apply_shared_frame(&mut proj.camera.cameras, &rig, &poses, rebase).map_err(|e| bad(C, e.to_string()))?;
        validate_project(&proj.camera).map_err(|e| bad(C, e.to_string()))?;
        Ok(())
    })?;
    Ok(json!({ "id": id, "rebase": rebase }))
}

fn fuse(_s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "camera.rig.fuse";
    if let Some(ests) = p.get("estimates").and_then(Value::as_array)
        && !ests.is_empty()
    {
        let mut parsed = Vec::new();
        for e in ests {
            let pose = parse_pose(e).ok_or_else(|| bad(C, "estimate needs pose r/t"))?;
            let weight = e.get("weight").and_then(Value::as_f64).unwrap_or(1.0);
            parsed.push(PoseEstimate { pose, weight });
        }
        let fused = fuse_poses(&parsed).map_err(|e| bad(C, e.to_string()))?;
        return Ok(pose_json(&fused));
    }
    let cams_v = p.get("cameras").and_then(Value::as_array).ok_or_else(|| bad(C, "need `cameras` or `estimates`"))?;
    let model_v = p.get("model").and_then(Value::as_array).ok_or_else(|| bad(C, "need `model`"))?;
    let views_v = p.get("views").and_then(Value::as_array).ok_or_else(|| bad(C, "need `views`"))?;
    let mut cams = Vec::new();
    for c in cams_v {
        cams.push(parse_fusion_camera(c).ok_or_else(|| bad(C, "bad fusion camera"))?);
    }
    let mut model = Vec::new();
    for m in model_v {
        model.push(parse_xyz(m).ok_or_else(|| bad(C, "bad model point"))?);
    }
    let mut views = Vec::new();
    for row in views_v {
        let obs = row.as_array().ok_or_else(|| bad(C, "view row must be an array"))?;
        let mut one = Vec::new();
        for o in obs {
            let camera = o.get("camera").and_then(Value::as_u64).ok_or_else(|| bad(C, "obs needs camera"))?;
            let u = o.get("u").and_then(Value::as_f64).ok_or_else(|| bad(C, "obs needs u"))?;
            let v = o.get("v").and_then(Value::as_f64).ok_or_else(|| bad(C, "obs needs v"))?;
            one.push(Observation { camera: CameraId(camera), uv: (u, v) });
        }
        views.push(one);
    }
    let pose = estimate_multiview_pose(&cams, &model, &views).map_err(|e| bad(C, e.to_string()))?;
    let mut out = pose_json(&pose);
    if let Some(obj) = out.as_object_mut() {
        obj.insert("posFracThreshold".into(), json!(FUSION_POS_FRAC));
        obj.insert("oriDegThreshold".into(), json!(FUSION_ORI_DEG));
    }
    Ok(out)
}

fn devices(_s: &mut Session, _p: &Value) -> Result<Value> {
    let rows: Vec<Value> = DEVICE_COMPAT
        .iter()
        .map(|d| {
            json!({
                "id": d.id,
                "name": d.name,
                "capture": compat_str(d.capture),
                "timestamps": compat_str(d.timestamps),
                "hardwareTrigger": compat_str(d.hardware_trigger),
                "notes": d.notes,
            })
        })
        .collect();
    Ok(json!({ "devices": rows, "hardwareTriggerBlocked": cfa4_camera_core::hardware_trigger_blocked() }))
}

fn compat_str(c: Compat) -> &'static str {
    match c {
        Compat::Supported => "supported",
        Compat::SoftwareOnly => "softwareOnly",
        Compat::DiscoveryOnly => "discoveryOnly",
        Compat::Blocked => "BLOCKED",
        Compat::NoGo => "NO-GO",
    }
}

fn parse_xyz(v: &Value) -> Option<[f64; 3]> {
    let a = v.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}

fn parse_pose(v: &Value) -> Option<Pose> {
    let r = v.get("r")?.as_array()?;
    if r.len() != 3 {
        return None;
    }
    let mut m = [[0.0; 3]; 3];
    for i in 0..3 {
        let row = r.get(i)?.as_array()?;
        for j in 0..3 {
            m[i][j] = row.get(j)?.as_f64()?;
        }
    }
    let t = parse_xyz(v.get("t")?)?;
    Some(Pose { r: m, t })
}

fn parse_fusion_camera(v: &Value) -> Option<FusionCamera> {
    let id = CameraId(v.get("id")?.as_u64()?);
    let fx = v.get("fx")?.as_f64()?;
    let fy = v.get("fy")?.as_f64()?;
    let cx = v.get("cx")?.as_f64()?;
    let cy = v.get("cy")?.as_f64()?;
    let k = IntrinsicsK { fx, fy, cx, cy, skew: 0.0, k1: 0.0, k2: 0.0, k3: 0.0, p1: 0.0, p2: 0.0 };
    let pose = parse_pose(v)?;
    Some(FusionCamera { id, k, pose })
}

fn pose_json(p: &Pose) -> Value {
    json!({ "r": p.r, "t": p.t, "center": p.center_world() })
}

/// Capture `FrameClocks` → Camera Core ticks (stream Tick and optional TAI).
pub fn sample_from_capture(camera: CameraId, clocks: &FrameClocks, reference: Tick) -> std::result::Result<ClockSample, String> {
    if let Some(tai) = clocks.tai_ns {
        let local = tick_from_tai_ns(tai).map_err(|e| e.to_string())?;
        return Ok(ClockSample { camera, source: ClockSource::CaptureTai, local, reference });
    }
    let local = tick_from_capture_stream(clocks.stream).map_err(|e| e.to_string())?;
    Ok(ClockSample { camera, source: ClockSource::CaptureStream, local, reference })
}

/// ST 2110 PTP time → Tick.
pub fn tick_from_st2110_ptp(t: PtpTime) -> std::result::Result<Tick, String> {
    let ns = u64::try_from(t.as_nanos()).map_err(|_| "PTP nanoseconds out of range".to_string())?;
    tick_from_tai_ns(ns).map_err(|e| e.to_string())
}

/// ST 2110 32-bit RTP timestamp, unwrapped, 90 kHz → Tick.
pub fn tick_from_st2110_rtp(prev_unwrapped: Option<u64>, rtp: u32) -> Tick {
    tick_from_rtp90k(unwrap_rtp32(prev_unwrapped, rtp))
}

/// LTC label → Tick at `rate`.
pub fn tick_from_ltc(frame: &LtcFrame, rate: FrameRate) -> std::result::Result<Tick, String> {
    let n = frame.frame_number(rate);
    let rational = Rational::new(rate.sane().num, rate.sane().den).ok_or_else(|| "bad LTC rate".to_string())?;
    tick_from_timecode_frame(n, rational.normalized()).map_err(|e| e.to_string())
}

/// Device row helper for tests and diagnostics.
pub fn hardware_trigger_status(id: &str) -> Option<&'static str> {
    device_compat(id).map(|d| compat_str(d.hardware_trigger))
}
