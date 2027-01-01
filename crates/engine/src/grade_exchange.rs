//! Taking grades in and out (CFA4-PROFESSIONAL-COLOR-SUITE-001 C2): the user LUT folder
//! (`lut.folder`), Hald CLUT pictures (`lut.exportHald`; `lut.import` reads them), ASC CDL files
//! for the `asc_cdl` effect (`cdl.read`, `cdl.import`, `cdl.export`) and a clip's colour effects
//! baked into a LUT (`lut.bakeGrade`).

use std::io::Read as _;

use cfa4_color::cdl::{Cdl, CdlFormat, MAX_CDL_BYTES};
use cfa4_color::{Lut, LutFormat, hald};
use cfa4_project::{ClipId, EffectInstance, Param, ParamKind, ParamValue, TrackKind};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, clip_p, has_seq, str_p, time_p};
use crate::{Result, Session};

type Run = fn(&mut Session, &Value) -> Result<Value>;

/// Largest Hald CLUT file read (a level-16 16-bit picture is about 100 MB uncompressed).
const MAX_HALD_BYTES: u64 = 128 << 20;

const CDL_PARAMS: [[&str; 3]; 3] = [["r_slope", "g_slope", "b_slope"], ["r_offset", "g_offset", "b_offset"], ["r_power", "g_power", "b_power"]];

pub(crate) fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, enabled: fn(&Session) -> std::result::Result<(), String>, run: Run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled,
        run,
        journal: true,
        named: crate::commands::NamedKeys::NONE,
    };
    let query = |id, label, params, run: Run| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        query("lut.folder", "List the User LUT Folder", r#"{"refresh":bool?,"wait":bool?}"#, folder),
        // the exports write files: writing commands, so agents need approval (C7)
        spec("lut.exportHald", "Export Identity Hald CLUT", r#"{"path":str.png,"level":2..16=8,"bitDepth":8|16=16}"#, always, export_hald),
        spec("lut.bakeGrade", "Save Grade as LUT", r#"{"clip":id?,"path":str.cube|str.clf,"size":33|65=33,"time":ticks?}"#, always, bake),
        query("cdl.read", "Read ASC CDL File", r#"{"path":str.cc|str.ccc|str.cdl}"#, read),
        spec("cdl.import", "Import ASC CDL", r#"{"clip":id?,"path":str.cc|str.ccc|str.cdl,"id":str?,"index":n?}"#, has_seq, import),
        spec("cdl.export", "Export ASC CDL", r#"{"clip":id?,"path":str.cc|str.ccc|str.cdl,"time":ticks?}"#, always, export),
    ]
}

/// The picture of a Hald CLUT file as a LUT.
pub(crate) fn read_hald(path: &str) -> std::result::Result<Lut, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
    if !meta.is_file() || meta.len() > MAX_HALD_BYTES {
        return Err(format!("{path}: not a file of at most {MAX_HALD_BYTES} bytes"));
    }
    let mut reader = image::ImageReader::open(path).map_err(|e| format!("{path}: {e}"))?;
    reader.set_format(image::ImageFormat::Png);
    // check the size before anything is decoded
    let (w, h) = reader.into_dimensions().map_err(|e| format!("{path}: {e}"))?;
    hald::level_of(w, h).map_err(|e| format!("{path}: {e}"))?;
    let mut reader = image::ImageReader::open(path).map_err(|e| format!("{path}: {e}"))?;
    reader.set_format(image::ImageFormat::Png);
    let img = reader.decode().map_err(|e| format!("{path}: {e}"))?.into_rgb16();
    let pixels = img.pixels().map(|p| p.0.map(|v| f32::from(v) / 65535.0)).collect();
    hald::to_lut(w, h, pixels).map_err(|e| format!("{path}: {e}"))
}

fn has_ext(path: &str, ext: &str) -> bool {
    std::path::Path::new(path).extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn export_hald(_s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "lut.exportHald";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?;
    if !has_ext(path, "png") {
        return Err(bad(CMD, "expected a .png file"));
    }
    let number = |key: &str, default: u64| match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(v) => v.as_u64().ok_or_else(|| bad(CMD, format!("`{key}` must be a whole number"))),
    };
    let level = usize::try_from(number("level", 8)?).unwrap_or(usize::MAX);
    let depth = number("bitDepth", 16)?;
    let (side, pixels) = hald::identity(level).map_err(|e| bad(CMD, e))?;
    let side32 = u32::try_from(side).map_err(|_| bad(CMD, "image too large"))?;
    let values = pixels.iter().flat_map(|p| p.iter().copied());
    let (bytes, kind): (Vec<u8>, _) = match depth {
        8 => (values.map(|v| (v * 255.0).round() as u8).collect(), image::ExtendedColorType::Rgb8),
        // the PNG encoder takes 16-bit samples in native byte order
        16 => (values.flat_map(|v| ((v * 65535.0).round() as u16).to_ne_bytes()).collect(), image::ExtendedColorType::Rgb16),
        _ => return Err(bad(CMD, "`bitDepth` must be 8 or 16")),
    };
    let mut out = Vec::new();
    image::ImageEncoder::write_image(image::codecs::png::PngEncoder::new(&mut out), &bytes, side32, side32, kind).map_err(|e| bad(CMD, e.to_string()))?;
    std::fs::write(path, out).map_err(|e| bad(CMD, format!("{path}: {e}")))?;
    Ok(json!({"path": path, "level": level, "width": side, "height": side, "bitDepth": depth}))
}

fn folder(s: &mut Session, p: &Value) -> Result<Value> {
    let dir = s.prefs.color.lut_folder.clone();
    let (luts, scanning) = crate::user_luts::list(&dir, bool_p(p, "refresh").unwrap_or(false), bool_p(p, "wait").unwrap_or(false));
    let luts: Vec<Value> = luts.iter().map(|l| json!({"path": l.path, "name": l.name, "format": l.format})).collect();
    Ok(json!({"folder": dir, "scanning": scanning, "luts": luts}))
}

/// The user LUT folder's last listing as (path, name), and whether it is being read.
pub fn user_luts(s: &Session) -> (Vec<(String, String)>, bool) {
    let (luts, scanning) = crate::user_luts::list(&s.prefs.color.lut_folder, false, false);
    (luts.into_iter().map(|l| (l.path, l.name)).collect(), scanning)
}

/// The video clip a grade command works on: `clip`, else the first selected video clip.
fn video_clip(s: &Session, p: &Value, cmd: &str) -> Result<ClipId> {
    let seq = s.active_sequence().ok_or_else(|| bad(cmd, "no active sequence"))?;
    let video = |c: &ClipId| seq.find_item(*c).is_some_and(|(t, _)| seq.track(t).is_some_and(|t| t.kind == TrackKind::Video));
    match clip_p(p, "clip") {
        Some(c) if video(&c) => Ok(c),
        Some(_) => Err(bad(cmd, "not a video clip")),
        None => s.state.selection.iter().copied().find(video).ok_or_else(|| bad(cmd, "select a video clip")),
    }
}

/// The clip, and its media time at `time` (or the playhead) kept inside the clip.
fn clip_at(s: &Session, p: &Value, cmd: &str) -> Result<(cfa4_project::Sequence, cfa4_project::TrackItem, cfa4_time::Tick)> {
    let clip = video_clip(s, p, cmd)?;
    let t = time_p(s, p, "").unwrap_or_else(|| s.playhead());
    let seq = s.active_sequence().ok_or_else(|| bad(cmd, "no active sequence"))?;
    let (_, it) = seq.find_item(clip).ok_or_else(|| bad(cmd, "no such clip"))?;
    let last = cfa4_time::Tick(it.end().0.saturating_sub(1)).max(it.start);
    let mt = it.effect_time_at(t.clamp(it.start, last));
    Ok((seq.clone(), it.clone(), mt))
}

fn bake(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "lut.bakeGrade";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?;
    let format = match LutFormat::from_path(path) {
        Some(f @ (LutFormat::Cube | LutFormat::Clf)) => f,
        _ => return Err(bad(CMD, "expected a .cube or .clf file")),
    };
    let size = match p.get("size") {
        None | Some(Value::Null) => 33,
        Some(v) => v.as_u64().filter(|n| matches!(n, 33 | 65)).ok_or_else(|| bad(CMD, "`size` must be 33 or 65"))? as usize,
    };
    let (seq, clip, t) = clip_at(s, p, CMD)?;
    let mut baked = cfa4_render::bake::bake_grade(&s.project, &seq, &clip, t, size).ok_or_else(|| bad(CMD, "the clip has no colour effect to save"))?;
    baked.lut.title = format!("CFA4 {}", clip.name);
    let lut = Lut::from_cube(baked.lut);
    let text = match format {
        LutFormat::Clf => lut.to_clf().map_err(|e| bad(CMD, e))?,
        _ => lut.to_cube(),
    };
    std::fs::write(path, &text).map_err(|e| bad(CMD, format!("{path}: {e}")))?;
    let skipped: Vec<Value> = baked.skipped.iter().map(|k| json!({"effect": k.effect, "reason": k.reason})).collect();
    Ok(json!({"path": path, "size": size, "bytes": text.len(), "baked": baked.baked, "skipped": skipped}))
}

fn read_cdl(path: &str, cmd: &str) -> Result<Vec<Cdl>> {
    let fail = |e: String| bad(cmd, format!("{path}: {e}"));
    if CdlFormat::from_path(path).is_none() {
        return Err(bad(cmd, "expected a .cc, .ccc or .cdl file"));
    }
    if !std::fs::metadata(path).map_err(|e| fail(e.to_string()))?.is_file() {
        return Err(fail("not a file".into()));
    }
    let mut text = String::new();
    let file = std::fs::File::open(path).map_err(|e| fail(e.to_string()))?;
    file.take(MAX_CDL_BYTES as u64 + 1).read_to_string(&mut text).map_err(|e| fail(e.to_string()))?;
    cfa4_color::cdl::parse(&text).map_err(fail)
}

fn cdl_json(c: &Cdl) -> Value {
    json!({"id": c.id, "slope": c.slope, "offset": c.offset, "power": c.power, "saturation": c.saturation})
}

fn read(_s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "cdl.read";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?;
    let list = read_cdl(path, CMD)?;
    Ok(json!({"corrections": list.iter().map(cdl_json).collect::<Vec<_>>()}))
}

/// Set `inst`'s parameters to the correction; values outside the effect's ranges are an error.
fn apply_cdl(inst: &mut EffectInstance, c: &Cdl, cmd: &str) -> Result<()> {
    let def = inst.def().ok_or_else(|| bad(cmd, "unknown effect"))?;
    let values = CDL_PARAMS
        .iter()
        .zip([c.slope, c.offset, c.power])
        .flat_map(|(ids, v)| ids.iter().copied().zip(v))
        .chain(std::iter::once(("saturation", c.saturation)));
    for (id, v) in values {
        let v = f64::from(v);
        if let Some(ParamKind::Float { min, max, .. }) = def.param(id).map(|d| &d.kind)
            && !(*min..=*max).contains(&v)
        {
            return Err(bad(cmd, format!("{id} = {v} is outside {min}…{max}")));
        }
        inst.params.insert(id.to_string(), Param::new(ParamValue::Float(v)));
    }
    Ok(())
}

/// `cdl.import`: the correction `id` (default: the first) into the clip's ASC CDL effect, which is
/// added when the clip has none. One undo step.
fn import(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "cdl.import";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?;
    let list = read_cdl(path, CMD)?;
    let cdl = match (str_p(p, "id"), p.get("index").and_then(Value::as_u64)) {
        (Some(id), _) => list.iter().find(|c| c.id == id).ok_or_else(|| bad(CMD, format!("no correction `{id}` in the file")))?,
        (None, index) => usize::try_from(index.unwrap_or(0)).ok().and_then(|n| list.get(n)).ok_or_else(|| bad(CMD, "no correction at that `index`"))?,
    };
    let clip = video_clip(s, p, CMD)?;
    let mut fresh = cfa4_project::find_effect("asc_cdl").ok_or_else(|| bad(CMD, "no ASC CDL effect"))?.instance();
    apply_cdl(&mut fresh, cdl, CMD)?;
    s.edit_sequence("Import ASC CDL", |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        match it.effects.iter_mut().find(|e| e.effect == "asc_cdl") {
            Some(e) => {
                e.enabled = true;
                apply_cdl(e, cdl, CMD)?;
            }
            None => {
                let at = it.effects.iter().position(|e| e.def().is_some_and(|d| d.intrinsic)).unwrap_or(it.effects.len());
                it.effects.insert(at, fresh.clone());
            }
        }
        Ok(())
    })?;
    Ok(json!({"clip": clip.0, "correction": cdl_json(cdl), "corrections": list.len()}))
}

fn export(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "cdl.export";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?;
    let format = CdlFormat::from_path(path).ok_or_else(|| bad(CMD, "expected a .cc, .ccc or .cdl file"))?;
    let (_, clip, t) = clip_at(s, p, CMD)?;
    let e = clip.effects.iter().find(|e| e.effect == "asc_cdl" && e.enabled).ok_or_else(|| bad(CMD, "the clip has no ASC CDL effect"))?;
    let v = |id: &str| e.f64_at(id, t) as f32;
    let [slope, offset, power] = CDL_PARAMS.map(|ids| ids.map(v));
    let cdl = Cdl { id: clip.name.clone(), slope, offset, power, saturation: v("saturation") };
    if cdl.power.iter().any(|v| *v <= 0.0) {
        return Err(bad(CMD, "a power of zero cannot be written to an ASC CDL file"));
    }
    let text = cfa4_color::cdl::to_xml(std::slice::from_ref(&cdl), format).map_err(|e| bad(CMD, e))?;
    std::fs::write(path, &text).map_err(|e| bad(CMD, format!("{path}: {e}")))?;
    Ok(json!({"path": path, "correction": cdl_json(&cdl)}))
}

#[cfg(test)]
#[path = "grade_exchange_tests.rs"]
mod tests;
