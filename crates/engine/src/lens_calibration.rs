// SPDX-License-Identifier: GPL-3.0-or-later
//! `lens.importCalibration`: read a lens calibration file (OpenCV-style JSON, see
//! [`cfa4_render::vfx::lens_calibration`]) and write it into a clip's Lens Distortion effect:
//! Model = Brown-Conrady, `k1`..`k3`, `p1`, `p2`, the focal length and the principal point
//! (CFA4-UNREAL-CAPABILITY-ADAPTATION-001, package N-1).
//!
//! The file is read here (size-capped, regular files only) and parsed in the render crate, which
//! also owns the model. The values go in through `effects.setParam`, so the whole import is one
//! undo step and the journal records plain parameter changes, not a path that may be gone on replay.
//! Everything is checked before the first parameter is written: a refused file changes nothing.

use std::io::Read;

use cfa4_render::vfx::lens_calibration::{self, Calibration, FOCAL_MAX};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, clip_p, has_seq, str_p};
use crate::{EngineError, Result, Session};

const CMD: &str = "lens.importCalibration";
/// The effect this command fills in.
const EFFECT: &str = "lens_distortion";
/// Undo-merge key of the parameter writes (one step for the whole import).
const MERGE: &str = "lensCalibration";

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Import Lens Calibration",
        menu: &[],
        shortcut: None,
        params: r#"{"clip":id,"effect":index? (a Lens Distortion effect of the clip; default: its first one),"path":str (an OpenCV-style calibration JSON: `camera_matrix` 3x3 and `dist_coeffs` k1,k2,p1,p2,k3; at most 256 KiB)}; switches the effect to Brown-Conrady and sets k1..k3, p1, p2, the focal length and the principal point from the file (scaled to the sequence width when the file names its image size); one undo step; returns {"effect","k1","k2","k3","p1","p2","focal","principalPoint","warnings":[…]}"#,
        enabled: has_seq,
        run: import,
        journal: false,
    }]
}

/// The text of the calibration file, size-capped.
fn read_file(path: &str) -> Result<String> {
    let file = std::fs::File::open(path).map_err(|e| bad(CMD, format!("cannot open `{path}`: {e}")))?;
    let meta = file.metadata().map_err(|e| bad(CMD, format!("cannot read `{path}`: {e}")))?;
    if !meta.is_file() {
        return Err(bad(CMD, format!("`{path}` is not a file")));
    }
    if meta.len() > lens_calibration::MAX_BYTES {
        return Err(bad(CMD, format!("`{path}` is larger than {} KiB", lens_calibration::MAX_BYTES / 1024)));
    }
    // the metadata can be stale (a growing file): the read is capped as well
    let mut text = String::new();
    file.take(lens_calibration::MAX_BYTES + 1).read_to_string(&mut text).map_err(|e| bad(CMD, format!("`{path}` is not readable text: {e}")))?;
    Ok(text)
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    let clip = clip_p(p, "clip").ok_or_else(|| bad(CMD, "need `clip`"))?;
    let path = str_p(p, "path").filter(|x| !x.is_empty()).ok_or_else(|| bad(CMD, "need `path`"))?;
    let want = match p.get("effect") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_u64().and_then(|i| usize::try_from(i).ok()).ok_or_else(|| bad(CMD, "`effect` is an index"))?),
    };
    let (width, height) = {
        let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
        (q.settings.width, q.settings.height)
    };
    let index = {
        let q = s.active_sequence().ok_or(EngineError::NoSequence)?;
        let (_, it) = q.find_item(clip).ok_or_else(|| bad(CMD, "no such clip in the active sequence"))?;
        match want {
            Some(i) => {
                let e = it.effects.get(i).ok_or_else(|| bad(CMD, "no such effect on the clip"))?;
                if e.effect != EFFECT {
                    return Err(bad(CMD, "that effect is not a Lens Distortion effect"));
                }
                i
            }
            None => it.effects.iter().position(|e| e.effect == EFFECT).ok_or_else(|| bad(CMD, "the clip has no Lens Distortion effect"))?,
        }
    };

    let cal: Calibration = lens_calibration::parse(&read_file(path)?).map_err(|m| bad(CMD, m))?;
    let at = cal.scaled_to(width);
    if !(1.0..=FOCAL_MAX).contains(&at.fx) {
        return Err(bad(CMD, format!("the focal length {:.1} px at the sequence width is outside 1..{FOCAL_MAX}", at.fx)));
    }
    let mut warnings: Vec<&str> = Vec::new();
    if cal.ignored_terms {
        warnings.push("distortion terms beyond k3 (rational, thin-prism, tilt) are not part of the model and were ignored");
    }
    if cal.anisotropic() {
        warnings.push("fx and fy differ by more than 1%: the effect has one focal length, fx was used");
    }
    if cal.aspect_differs(width, height) {
        warnings.push("the calibration image has another aspect ratio than the sequence: the values were scaled by width only");
    }
    if cal.image_size.is_none() {
        warnings.push("the file names no image size: focal length and principal point were taken as sequence pixels");
    }

    let set = |param: &str, value: Value, begin: bool| json!({"clip": clip.0, "effect": index, "param": param, "value": value, "merge": MERGE, "begin": begin});
    let rows: [(&str, Value); 8] = [
        ("model", json!(1)),
        ("k1", json!(cal.k1)),
        ("k2", json!(cal.k2)),
        ("k3", json!(cal.k3)),
        ("p1", json!(cal.p1)),
        ("p2", json!(cal.p2)),
        ("focal", json!(at.fx)),
        ("principal_point", json!([at.cx, at.cy])),
    ];
    for (i, (param, value)) in rows.into_iter().enumerate() {
        s.execute("effects.setParam", set(param, value, i == 0))?;
    }
    Ok(json!({
        "effect": index, "k1": cal.k1, "k2": cal.k2, "k3": cal.k3, "p1": cal.p1, "p2": cal.p2,
        "focal": at.fx, "principalPoint": [at.cx, at.cy], "warnings": warnings,
    }))
}
