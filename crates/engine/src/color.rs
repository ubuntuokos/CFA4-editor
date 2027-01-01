//! Colour commands: colour management (`sequence.colorSettings`, `clip.interpretFootage`,
//! `color.spaces`, `media.colorInfo`, `media.auroInfo`), the project LUT library (`lut.*`), Lumetri LUT slots and
//! section switches (`lumetri.*`).
//!
//! Color Grading commands address a clip by `clip` (default: the first selected video clip with
//! Color Grading, else the first selected video clip — Color Grading is added if missing).
//!
//! Color Grading Presets (Effects panel): `lumetri.presets` lists them, `lumetri.applyPreset` adds a
//! Color Grading configured as the preset to clips (one undo step), `lumetri.presetThumbnails`
//! renders a folder's thumbnail grid (our Color Grading on the procedural preview picture) to a PNG.

use cfa4_color::{ColorSpace, Lut, LutFormat, WorkingSpace};
use cfa4_project::{ClipId, ItemId, ItemKind, ParamValue, ProjectLut, TrackKind};
use cfa4_render::luts::{LutKind, LutMeta};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, clip_p, has_seq, item_p, str_p, time_p};
use crate::{Result, Session};

type Run = fn(&mut Session, &Value) -> Result<Value>;
type Enabled = fn(&Session) -> std::result::Result<(), String>;

fn spec(id: &'static str, label: &'static str, menu: &'static [&'static str], params: &'static str, enabled: Enabled, run: Run) -> CommandSpec {
    CommandSpec { id, label, menu, shortcut: None, params, enabled, run, journal: true }
}
fn query(id: &'static str, label: &'static str, params: &'static str, run: Run) -> CommandSpec {
    CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false }
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        spec(
            "sequence.colorSettings",
            "Color Management…",
            &["Sequence"],
            r#"{"workingSpace":"rec709"|"rec2100-pq"|"rec2100-hlg"?,"wideGamut":bool?,"autoToneMap":bool?}"#,
            has_seq,
            color_settings,
        ),
        spec(
            "clip.interpretFootage",
            "Interpret Footage…",
            &["Clip", "Modify"],
            r#"{"items":[id]?,"colorSpace":"auto"|"<color space id>"?,"pixelAspect":[num,den]|"file"?,"auroDecoding":bool?,"dnxConventions":"auto"|"smpte"|"ffmpeg"?}"#,
            has_footage,
            interpret,
        ),
        query("color.spaces", "List Colour Spaces", "{}", spaces),
        query("lumetri.presets", "List Color Grading Presets", r#"{"folder":str?}"#, list_presets),
        spec("lumetri.applyPreset", "Apply Color Grading Preset", &[], r#"{"name":str,"clips":[id]?}"#, has_seq, apply_preset),
        query(
            "lumetri.presetThumbnails",
            "Color Grading Preset Thumbnails",
            r#"{"folder":str?,"names":[str]?,"width":n=160,"columns":n=4,"path":str?}"#,
            preset_thumbnails,
        ),
        query("media.colorInfo", "Media Colour Info", r#"{"item":id}"#, color_info),
        query("media.auroInfo", "Media Auro-3D Info", r#"{"item":id}"#, auro_info),
        query("media.dnxInfo", "Media DNx Info", r#"{"item":id}"#, dnx_info),
        spec(
            "lut.import",
            "Import LUT…",
            &[],
            r#"{"path":str,"name":str?,"inputSpace":"<color space id>"?,"outputSpace":"<color space id>"?,"kind":"technical"|"creative"?}"#,
            always,
            import,
        ),
        query("lut.list", "List LUTs", "{}", list),
        spec("lut.remove", "Remove LUT", &[], r#"{"id":str}"#, always, remove),
        query(
            "lut.checkProfile",
            "Check CLF Broadcast Profile",
            r#"{"path":str.clf,"profile":"Live_Broadcast_LUT33"|"Live_Broadcast_LUT65"|"Live_Broadcast_Advanced"|null?}"#,
            check_profile,
        ),
        // writes a file: a writing command, so agents need approval (C7)
        spec("lut.export", "Export LUT", &[], r#"{"lut":"lib:<id>"|"builtin:<id>","path":str,"format":"cube"|"3dl"|"clf"?}"#, always, export),
        spec(
            "lumetri.setInputLut",
            "Set Input LUT",
            &[],
            r#"{"clip":id?,"lut":"lib:<id>"|"builtin:<id>"|""?,"path":str?,"inputSpace":str?,"outputSpace":str?,"kind":str?}"#,
            has_seq,
            |s, p| set_lut(s, p, "input_lut"),
        ),
        spec(
            "lumetri.setLook",
            "Set Creative Look",
            &[],
            r#"{"clip":id?,"lut":"lib:<id>"|"builtin:<id>"|""?,"path":str?,"inputSpace":str?,"outputSpace":str?,"kind":str?}"#,
            has_seq,
            |s, p| set_lut(s, p, "look_lut"),
        ),
        spec(
            "lumetri.applyMatch",
            "Apply Match",
            &[],
            r#"{"clip":id?,"referenceTime":ticks?|"referenceFrame":n?|"referenceTimecode":str?,"faceDetection":bool=true}"#,
            has_seq,
            apply_match,
        ),
        query("lumetri.exportCube", "Export .cube…", r#"{"clip":id?,"path":str,"size":n=33}"#, export_cube),
        spec(
            "lumetri.setSection",
            "Toggle Color Grading Section",
            &[],
            r#"{"clip":id?,"section":"basic"|"creative"|"curves"|"wheels"|"hsl"|"vignette","on":bool?}"#,
            has_seq,
            set_section,
        ),
    ]
}

/// The LUT metadata a command names (`inputSpace`, `outputSpace`, `kind`), validated.
fn lut_meta(p: &Value, cmd: &str) -> Result<LutMeta> {
    let space = |key: &str| -> Result<Option<ColorSpace>> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(v) => v.as_str().and_then(ColorSpace::parse).map(Some).ok_or_else(|| bad(cmd, format!("unknown colour space in `{key}`"))),
        }
    };
    let kind = match p.get("kind") {
        None | Some(Value::Null) => None,
        Some(v) => Some(v.as_str().and_then(LutKind::parse).ok_or_else(|| bad(cmd, "`kind` must be technical or creative"))?),
    };
    Ok(LutMeta { input: space("inputSpace")?, output: space("outputSpace")?, kind })
}

fn import_lut(s: &mut Session, path: &str, name: Option<&str>, meta: LutMeta) -> Result<(String, Value)> {
    let (input_space, output_space, kind) =
        (meta.input.map(|c| c.id().to_string()), meta.output.map(|c| c.id().to_string()), meta.kind.map(|k| k.id().to_string()));
    let hald = std::path::Path::new(path).extension().is_some_and(|e| e.eq_ignore_ascii_case("png"));
    let text = if hald {
        // a Hald CLUT picture is stored in the project as the cube it holds
        crate::grade_exchange::read_hald(path).map_err(|e| bad("lut.import", e))?.to_cube()
    } else {
        std::fs::read_to_string(path).map_err(|e| bad("lut.import", format!("{path}: {e}")))?
    };
    if text.len() > cfa4_project::MAX_LUT_TEXT_BYTES {
        return Err(bad("lut.import", format!("{path}: LUT source exceeds the {} byte limit", cfa4_project::MAX_LUT_TEXT_BYTES)));
    }
    let fmt = if hald { Some(LutFormat::Cube) } else { LutFormat::from_path(path) };
    let fmt = fmt.ok_or_else(|| bad("lut.import", "expected a .cube, .3dl, .clf or Hald CLUT .png file"))?;
    let lut = Lut::parse(&text, Some(fmt)).map_err(|e| bad("lut.import", format!("{path}: {e}")))?;
    let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "LUT".into());
    let name = name.map(str::to_string).unwrap_or(stem);
    // re-importing identical content reuses the entry
    if let Some(l) = s.project.luts.iter().find(|l| *l.text == *text) {
        let (id, name) = (l.id.clone(), l.name.clone());
        // metadata given again replaces what was stored; what is not given is kept
        let changes = input_space.as_ref().is_some_and(|v| l.input_space.as_ref() != Some(v))
            || output_space.as_ref().is_some_and(|v| l.output_space.as_ref() != Some(v))
            || kind.as_ref().is_some_and(|v| l.kind.as_ref() != Some(v));
        if changes {
            s.edit("LUT Information", |pr, _| {
                if let Some(l) = pr.luts.iter_mut().find(|l| l.id == id) {
                    l.input_space = input_space.clone().or(l.input_space.take());
                    l.output_space = output_space.clone().or(l.output_space.take());
                    l.kind = kind.clone().or(l.kind.take());
                }
                Ok(())
            })?;
        }
        return Ok((id.clone(), json!({"id": id, "ref": format!("lib:{id}"), "name": name, "reused": true})));
    }
    let info = json!({
        "size3d": lut.cube.as_ref().map(|c| c.size),
        "size1d": lut.shaper.as_ref().map(|c| c.size()),
        "title": lut.title,
    });
    let mut id = String::new();
    s.edit("Import LUT", |pr, _| {
        id = format!("lut{}", pr.alloc_id());
        pr.luts.push(ProjectLut {
            id: id.clone(),
            name: name.clone(),
            source_path: Some(path.to_string()),
            format: fmt.extension().into(),
            text: text.as_str().into(),
            input_space: input_space.clone(),
            output_space: output_space.clone(),
            kind: kind.clone(),
        });
        Ok(())
    })?;
    Ok((id.clone(), json!({"id": id, "ref": format!("lib:{id}"), "name": name, "lut": info})))
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    let path = str_p(p, "path").ok_or_else(|| bad("lut.import", "need `path`"))?.to_string();
    let meta = lut_meta(p, "lut.import")?;
    Ok(import_lut(s, &path, str_p(p, "name"), meta)?.1)
}

fn list(s: &mut Session, _: &Value) -> Result<Value> {
    let lib: Vec<Value> = s
        .project
        .luts
        .iter()
        .map(|l| {
            let mut j = json!({"id": l.id, "ref": format!("lib:{}", l.id), "name": l.name, "format": l.format, "source": l.source_path});
            add_meta(&mut j, cfa4_render::luts::meta(Some(&s.project), &format!("lib:{}", l.id)));
            j
        })
        .collect();
    let builtin: Vec<Value> = cfa4_render::luts::builtins()
        .iter()
        .map(|b| {
            let mut j = json!({"ref": format!("builtin:{}", b.id), "name": b.label, "input": cfa4_render::luts::input_builtins().any(|i| i.id == b.id)});
            add_meta(&mut j, b.meta());
            j
        })
        .collect();
    Ok(json!({"library": lib, "builtin": builtin}))
}

fn add_meta(j: &mut Value, m: LutMeta) {
    j["inputSpace"] = json!(m.input.map(|c| c.id()));
    j["outputSpace"] = json!(m.output.map(|c| c.id()));
    j["kind"] = json!(m.kind.map(|k| k.id()));
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    let id = str_p(p, "id").ok_or_else(|| bad("lut.remove", "need `id`"))?.trim_start_matches("lib:").to_string();
    if !s.project.luts.iter().any(|l| l.id == id) {
        return Err(bad("lut.remove", format!("no LUT `{id}`")));
    }
    s.edit("Remove LUT", |pr, _| {
        pr.luts.retain(|l| l.id != id);
        Ok(())
    })?;
    Ok(Value::Null)
}

/// `lut.checkProfile`: validates a CLF file against the ST 2136-10 broadcast profile it declares, or
/// against `profile` when given. Nothing in the project changes and nothing is imported.
fn check_profile(_s: &mut Session, p: &Value) -> Result<Value> {
    use cfa4_color::clf_broadcast::{Profile, Severity, check, check_as};
    let path = str_p(p, "path").ok_or_else(|| bad("lut.checkProfile", "need `path`"))?;
    if !path.to_ascii_lowercase().ends_with(".clf") {
        return Err(bad("lut.checkProfile", "expected a .clf file"));
    }
    let wanted = match p.get("profile") {
        None | Some(Value::Null) => None,
        Some(v) => {
            let name = v.as_str().ok_or_else(|| bad("lut.checkProfile", "`profile` must be a profile name"))?;
            Some(Profile::ALL.into_iter().find(|q| q.name() == name).ok_or_else(|| bad("lut.checkProfile", format!("unknown profile `{name}`")))?)
        }
    };
    let meta = std::fs::metadata(path).map_err(|e| bad("lut.checkProfile", format!("{path}: {e}")))?;
    if meta.len() > cfa4_project::MAX_LUT_TEXT_BYTES as u64 {
        return Err(bad("lut.checkProfile", format!("{path}: CLF source exceeds the {} byte limit", cfa4_project::MAX_LUT_TEXT_BYTES)));
    }
    let text = std::fs::read_to_string(path).map_err(|e| bad("lut.checkProfile", format!("{path}: {e}")))?;
    let report = match wanted {
        Some(q) => check_as(&text, q),
        None => check(&text),
    }
    .map_err(|e| bad("lut.checkProfile", e))?;
    let findings: Vec<Value> =
        report.findings.iter().map(|f| json!({"severity": if f.severity == Severity::Error { "error" } else { "warning" }, "message": f.message})).collect();
    Ok(json!({
        "path": path,
        "profile": wanted.or(report.profile).map(|q| q.name()),
        "conforms": report.conforms(),
        "findings": findings,
    }))
}

fn export(s: &mut Session, p: &Value) -> Result<Value> {
    let r = str_p(p, "lut").ok_or_else(|| bad("lut.export", "need `lut`"))?;
    let path = str_p(p, "path").ok_or_else(|| bad("lut.export", "need `path`"))?;
    let lut = cfa4_render::luts::resolve(Some(&s.project), r).ok_or_else(|| bad("lut.export", format!("unknown LUT `{r}`")))?;
    let fmt = match str_p(p, "format") {
        Some("3dl") => LutFormat::ThreeDl,
        Some("cube") => LutFormat::Cube,
        Some("clf") => LutFormat::Clf,
        Some(o) => return Err(bad("lut.export", format!("unknown format `{o}`"))),
        None => LutFormat::from_path(path).unwrap_or(LutFormat::Cube),
    };
    // An explicit `format` must agree with a known file extension (a `.clf` file holding cube text is a trap).
    if let Some(by_ext) = LutFormat::from_path(path)
        && by_ext != fmt
    {
        return Err(bad("lut.export", format!("`format` does not match the file extension of `{path}`")));
    }
    let text = match fmt {
        LutFormat::Cube => lut.to_cube(),
        LutFormat::ThreeDl => lut.to_3dl().map_err(|e| bad("lut.export", e))?,
        LutFormat::Clf => lut.to_clf().map_err(|e| bad("lut.export", e))?,
    };
    std::fs::write(path, &text).map_err(|e| bad("lut.export", format!("{path}: {e}")))?;
    Ok(json!({"path": path, "bytes": text.len()}))
}

/// `lumetri.exportCube`: the grade of a clip's Lumetri Color (also the result of `lumetri.applyMatch`)
/// as a 3D `.cube` LUT (upstream #4127): its per-pixel colour pipeline sampled on a `size³` lattice in the sequence's
/// output encoding, so the table applied to the ungraded frame gives the render. `clip` defaults to
/// the first selected clip that has Color Grading. The vignette, sharpen and the HSL Secondary denoise
/// and blur cannot live in a LUT: they are left out and named, with the other effects on the clip,
/// in `leftOut`. The grade is sampled at the playhead (inside the clip). Nothing in the project
/// changes.
fn export_cube(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "lumetri.exportCube";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path`"))?;
    let size = crate::commands::checked_u32_p(p, "size", CMD)?.unwrap_or(33) as usize;
    let q = s.active_sequence().ok_or_else(|| bad(CMD, "no active sequence"))?;
    let has_lumetri = |c: &ClipId| q.find_item(*c).is_some_and(|(_, it)| it.effects.iter().any(|e| e.enabled && e.effect == "lumetri"));
    let clip = match clip_p(p, "clip") {
        Some(c) => c,
        None if p.get("clip").is_some_and(|v| !v.is_null()) => return Err(bad(CMD, "`clip` must be a clip id")),
        None => s.state.selection.iter().copied().find(has_lumetri).ok_or_else(|| bad(CMD, "select a clip with Color Grading (or pass `clip`)"))?,
    };
    let (_, it) = q.find_item(clip).ok_or_else(|| bad(CMD, format!("no clip {}", clip.0)))?;
    if !has_lumetri(&clip) {
        return Err(bad(CMD, "the clip has no enabled Color Grading to export"));
    }
    let t = it.effect_time_at(s.playhead().clamp(it.start, (it.end() - cfa4_time::Tick(1)).max(it.start)));
    let lumetri: Vec<&cfa4_project::EffectInstance> = it.effects.iter().filter(|e| e.effect == "lumetri").collect();
    let title: String = it.name.chars().filter(|c| !c.is_control()).collect();
    let sample = cfa4_render::lumetri_cube::sample_lumetri(&lumetri, Some(&s.project), t, q.settings.frame_rate.as_f64(), &q.settings.color, size, &title)
        .map_err(|e| bad(CMD, e))?;
    let mut left_out: Vec<String> = sample.left_out.iter().map(|n| n.to_string()).collect();
    for e in it.effects.iter().filter(|e| e.enabled && e.effect != "lumetri") {
        if let Some(d) = e.def().filter(|d| !d.intrinsic) {
            left_out.push(d.name.to_string());
        }
    }
    let text = sample.lut.to_cube();
    s.services.write_file(path, text.as_bytes()).map_err(|e| bad(CMD, format!("{path}: {e}")))?;
    Ok(json!({"clip": clip.0, "path": path, "size": size, "bytes": text.len(), "leftOut": left_out}))
}

/// The target clip and the index of its Color Grading effect (applying Color Grading when missing).
pub(crate) fn lumetri_clip(s: &mut Session, p: &Value, cmd: &str) -> Result<(ClipId, usize)> {
    let seq = s.active_sequence().ok_or_else(|| bad(cmd, "no active sequence"))?;
    let video = |c: &ClipId| seq.find_item(*c).is_some_and(|(t, _)| seq.track(t).is_some_and(|t| t.kind == TrackKind::Video));
    let has = |c: &ClipId| seq.find_item(*c).is_some_and(|(_, it)| it.effects.iter().any(|e| e.effect == "lumetri"));
    let clip = match clip_p(p, "clip") {
        Some(c) if video(&c) => c,
        Some(_) => return Err(bad(cmd, "not a video clip")),
        None => {
            let sel: Vec<ClipId> = s.state.selection.iter().copied().filter(video).collect();
            sel.iter().copied().find(has).or(sel.first().copied()).ok_or_else(|| bad(cmd, "select a video clip"))?
        }
    };
    if !has(&clip) {
        s.execute("effects.apply", json!({"clips": [clip.0], "effect": "lumetri"}))?;
    }
    let seq = s.active_sequence().ok_or_else(|| bad(cmd, "no active sequence"))?;
    let idx = seq.find_item(clip).and_then(|(_, it)| it.effects.iter().position(|e| e.effect == "lumetri")).ok_or_else(|| bad(cmd, "no Color Grading"))?;
    Ok((clip, idx))
}

/// Set a Color Grading parameter (inserting it when an older project's instance lacks it).
pub(crate) fn set_lumetri_param(s: &mut Session, clip: ClipId, idx: usize, param: &str, v: ParamValue, label: &str) -> Result<()> {
    let param = param.to_string();
    s.edit_sequence(label, |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let e = it.effects.get_mut(idx).ok_or_else(|| bad("lumetri", "no Color Grading"))?;
        e.params.entry(param.clone()).or_insert_with(|| cfa4_project::Param::new(v.clone())).value = v.clone();
        Ok(())
    })?;
    Ok(())
}

fn set_lut(s: &mut Session, p: &Value, param: &str) -> Result<Value> {
    let cmd = if param == "input_lut" { "lumetri.setInputLut" } else { "lumetri.setLook" };
    let r = match (str_p(p, "path"), str_p(p, "lut")) {
        (Some(path), _) => {
            let path = path.to_string();
            let meta = lut_meta(p, cmd)?;
            format!("lib:{}", import_lut(s, &path, None, meta)?.0)
        }
        (None, Some(r)) => r.to_string(),
        (None, None) => String::new(),
    };
    if !r.is_empty() && cfa4_render::luts::resolve(Some(&s.project), &r).is_none() {
        return Err(bad(cmd, format!("unknown LUT `{r}`")));
    }
    let (clip, idx) = lumetri_clip(s, p, cmd)?;
    set_lumetri_param(s, clip, idx, param, ParamValue::Text(r.clone()), if param == "input_lut" { "Input LUT" } else { "Creative Look" })?;
    Ok(json!({"clip": clip.0, "lut": r, "name": cfa4_render::luts::label(Some(&s.project), &r)}))
}

fn set_section(s: &mut Session, p: &Value) -> Result<Value> {
    let sec = str_p(p, "section").ok_or_else(|| bad("lumetri.setSection", "need `section`"))?;
    let param = match sec.to_ascii_lowercase().as_str() {
        "basic" | "basic correction" => "basic_on",
        "creative" => "creative_on",
        "curves" => "curves_on",
        "wheels" | "color wheels" | "color wheels & match" => "wheels_on",
        "hsl" | "hsl secondary" => "hsl_on",
        "vignette" => "vignette_on",
        o => return Err(bad("lumetri.setSection", format!("unknown section `{o}`"))),
    };
    let (clip, idx) = lumetri_clip(s, p, "lumetri.setSection")?;
    let cur = s
        .active_sequence()
        .and_then(|q| q.find_item(clip))
        .and_then(|(_, it)| it.effects.get(idx).and_then(|e| e.param(param)).and_then(|v| v.value.as_bool()))
        .unwrap_or(param != "hsl_on");
    let v = bool_p(p, "on").unwrap_or(!cur);
    set_lumetri_param(s, clip, idx, param, ParamValue::Bool(v), "Color Grading Section")?;
    Ok(json!({"clip": clip.0, "param": param, "on": v}))
}

fn color_settings(s: &mut Session, p: &Value) -> Result<Value> {
    let id = s.state.active_sequence.ok_or_else(|| bad("sequence.colorSettings", "no active sequence"))?;
    let ws = match str_p(p, "workingSpace") {
        Some(w) => Some(WorkingSpace::parse(w).ok_or_else(|| bad("sequence.colorSettings", format!("unknown working space `{w}`")))?),
        None => None,
    };
    let (wide, tone) = (bool_p(p, "wideGamut"), bool_p(p, "autoToneMap"));
    let cur = s.project.sequence(id).map(|q| q.settings.color).unwrap_or_default();
    let changed = ws.is_some_and(|w| w != cur.working) || wide.is_some_and(|v| v != cur.wide_gamut) || tone.is_some_and(|v| v != cur.auto_tone_map);
    if changed {
        s.edit("Sequence Color Settings", |pr, _| {
            let q = pr.sequence_mut(id).ok_or_else(|| bad("sequence.colorSettings", "no sequence"))?;
            let c = &mut q.settings.color;
            if let Some(w) = ws {
                c.working = w;
            }
            if let Some(v) = wide {
                c.wide_gamut = v;
            }
            if let Some(v) = tone {
                c.auto_tone_map = v;
            }
            q.settings.working_space = c.working.label().into();
            Ok(())
        })?;
    }
    let c = s.project.sequence(id).map(|q| q.settings.color).unwrap_or_default();
    Ok(json!({"workingSpace": c.working.id(), "label": c.working.label(), "wideGamut": c.wide_gamut, "autoToneMap": c.auto_tone_map}))
}

fn has_footage(s: &Session) -> std::result::Result<(), String> {
    if footage_targets(s, &Value::Null).is_empty() { Err("select footage in the Project panel or clips in the timeline".into()) } else { Ok(()) }
}

/// Media items addressed by `items`, else the Project panel selection, else the media of the
/// selected timeline clips.
pub(crate) fn footage_targets(s: &Session, p: &Value) -> Vec<ItemId> {
    let media = |i: &ItemId| s.project.item(*i).is_some_and(|it| matches!(it.kind, ItemKind::Media(_)));
    if let Some(a) = p.get("items").and_then(Value::as_array) {
        return a.iter().filter_map(Value::as_u64).map(ItemId).filter(media).collect();
    }
    let mut v: Vec<ItemId> = s.state.project_selection.iter().copied().filter(media).collect();
    if v.is_empty()
        && let Some(q) = s.active_sequence()
    {
        for c in &s.state.selection {
            if let Some((_, it)) = q.find_item(*c)
                && media(&it.item)
                && !v.contains(&it.item)
            {
                v.push(it.item);
            }
        }
    }
    v
}

/// `clip.interpretFootage`: the colour space (`colorSpace`) and / or the pixel aspect ratio
/// (`pixelAspect`) the footage is interpreted with. `"auto"` / `"file"` go back to the file's
/// metadata; a parameter left out keeps its current interpretation.
fn interpret(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "clip.interpretFootage";
    let items = footage_targets(s, p);
    if items.is_empty() {
        return Err(bad(CMD, "no footage selected"));
    }
    let cs = match str_p(p, "colorSpace") {
        None => None,
        Some("auto") | Some("") => Some(None),
        Some(c) => Some(Some(ColorSpace::parse(c).ok_or_else(|| bad(CMD, format!("unknown colour space `{c}`")))?)),
    };
    let par = match p.get("pixelAspect") {
        None | Some(Value::Null) => None,
        Some(Value::String(f)) if f == "file" || f == "auto" => Some(None),
        Some(v) => Some(Some(
            pixel_aspect_p(v)
                .ok_or_else(|| bad(CMD, format!("pixelAspect must be [num, den] between 1:{0} and {0}:1, or \"file\"", cfa4_project::MAX_PIXEL_ASPECT)))?,
        )),
    };
    // Auro-3D on / off (#323): the audio the item then plays, from the file opened afresh
    let auro = bool_p(p, "auroDecoding");
    // DNx by SMPTE ST 2019-1 or as FFmpeg reads it (CFA4-DNX-SPEC-001 R5, D2); `auto` = as detected
    let dnx = match str_p(p, "dnxConventions") {
        None => None,
        Some("auto") => Some(None),
        Some(c) => {
            Some(Some(cfa4_project::DnxConventions::parse(c).ok_or_else(|| bad(CMD, format!("dnxConventions must be auto, smpte or ffmpeg, not `{c}`")))?))
        }
    };
    if cs.is_none() && par.is_none() && auro.is_none() && dnx.is_none() {
        return Err(bad(CMD, "need `colorSpace` (auto or a colour space id), `pixelAspect`, `auroDecoding` or `dnxConventions`"));
    }
    let mut audio: Vec<(ItemId, Vec<cfa4_media::AudioStreamInfo>)> = Vec::new();
    if let Some(on) = auro {
        for i in &items {
            let Some(m) = s.project.item(*i).and_then(|it| it.as_media()) else { continue };
            let cfa4_project::MediaRef::File { path } = &m.media else { continue };
            if m.offline || m.interpret.auro_as_carrier == !on {
                continue;
            }
            // the item's audio changes only if the file opens: an error names the item rather
            // than leaving the setting unchanged without a word
            let name = s.project.item(*i).map_or_else(String::new, |it| it.name.clone());
            let file = s.media.follow(path).map_err(|e| bad(CMD, format!("{name}: {e}")))?;
            let src = s.media.open_file(&file, &*s.services).map_err(|e| bad(CMD, format!("{name}: {e}")))?;
            // only a carrier changes: other footage keeps its audio and its setting
            if src.carrier().is_none() {
                continue;
            }
            let mut m = m.clone();
            m.interpret.auro_as_carrier = !on;
            audio.push((*i, crate::media_pool::interpreted(&m, src).info().audio_streams.clone()));
        }
    }
    // only the Auro-3D setting, and no selected item is a carrier it changes: no undo step
    let dnx_changes =
        dnx.is_some_and(|c| items.iter().any(|i| s.project.item(*i).and_then(|it| it.as_media()).is_some_and(|m| m.interpret.dnx_conventions != c)));
    let unchanged = cs.is_none() && par.is_none() && audio.is_empty() && !dnx_changes;
    if !unchanged {
        s.edit("Interpret Footage", |pr, _| {
            for i in &items {
                if let Some(ItemKind::Media(m)) = pr.item_mut(*i).map(|it| &mut it.kind) {
                    if let Some(cs) = cs {
                        m.interpret.color_space = cs;
                    }
                    if let Some(par) = par {
                        m.interpret.par = par;
                    }
                    if let Some(c) = dnx {
                        m.interpret.dnx_conventions = c;
                    }
                    if let Some((_, streams)) = audio.iter().find(|(id, _)| id == i) {
                        m.interpret.auro_as_carrier = auro == Some(false);
                        // a channel map made for the other layout would name channels it lacks
                        let channels = streams.first().map_or(0, |a| a.channels);
                        if m.interpret.audio_channels.as_ref().is_some_and(|c| c.clips.iter().flatten().any(|&k| u32::from(k) >= channels)) {
                            m.interpret.audio_channels = None;
                        }
                        m.info.audio_streams = streams.clone();
                    }
                }
            }
            // timeline clips of a toggled item (or of its subclips) that pick a channel the new
            // layout lacks would play channel 0 in its place: they go back to the default pair
            for (id, streams) in &audio {
                let of_item: Vec<ItemId> = pr
                    .items
                    .values()
                    .filter(|it| it.id == *id || matches!(it.kind, ItemKind::Subclip { parent, .. } if parent == *id))
                    .map(|it| it.id)
                    .collect();
                for it in pr.items.values_mut() {
                    let ItemKind::Sequence(q) = &mut it.kind else { continue };
                    let needs = q.audio_tracks.iter().flat_map(|t| &t.items).any(|c| out_of_range(c, &of_item, streams));
                    if !needs {
                        continue;
                    }
                    for c in std::sync::Arc::make_mut(q).audio_tracks.iter_mut().flat_map(|t| &mut t.items) {
                        if out_of_range(c, &of_item, streams) {
                            c.source_channels.clear();
                        }
                    }
                }
            }
            Ok(())
        })?;
    }
    let first = items.first().and_then(|i| s.project.item(*i)).and_then(|i| i.as_media());
    Ok(json!({
        "items": items.iter().map(|i| i.0).collect::<Vec<_>>(),
        "colorSpace": first.and_then(|m| m.interpret.color_space).map(|c| c.id()).unwrap_or("auto"),
        "pixelAspect": first.map(|m| m.pixel_aspect()),
        "auroDecoding": first.map(|m| !m.interpret.auro_as_carrier),
        "dnxConventions": first.map(|m| m.interpret.dnx_conventions.map_or("auto", |c| c.id())),
    }))
}

/// Whether timeline clip `c` plays one of `items` and picks a channel its audio stream (in
/// `streams`, the item's new layout) lacks: an Auro-3D carrier can be any of a file's streams.
pub(crate) fn out_of_range(c: &cfa4_project::TrackItem, items: &[ItemId], streams: &[cfa4_media::AudioStreamInfo]) -> bool {
    let channels = streams.get(c.audio_stream).map_or(0, |a| a.channels);
    items.contains(&c.item) && c.source_channels.iter().any(|&k| u32::from(k) >= channels)
}

/// `[num, den]` as a pixel aspect ratio CFA4 can use ([`cfa4_project::checked_par`]).
fn pixel_aspect_p(v: &Value) -> Option<(u32, u32)> {
    let [n, d] = v.as_array()?.as_slice() else { return None };
    let (n, d) = (u32::try_from(n.as_u64()?).ok()?, u32::try_from(d.as_u64()?).ok()?);
    cfa4_project::checked_par((n, d))
}

fn spaces(_: &mut Session, _: &Value) -> Result<Value> {
    let cs: Vec<Value> = ColorSpace::ALL
        .iter()
        .map(|c| json!({"id": c.id(), "label": c.label(), "hdr": c.is_hdr(), "log": c.is_log(), "gamut": format!("{:?}", c.gamut())}))
        .collect();
    let ws: Vec<Value> = WorkingSpace::ALL.iter().map(|w| json!({"id": w.id(), "label": w.label(), "hdr": w.is_hdr()})).collect();
    Ok(json!({"colorSpaces": cs, "workingSpaces": ws}))
}

/// `media.auroInfo`: whether the item's audio is an Auro-3D carrier (#299), and whether it plays
/// decoded (the restored layout) or as the carrier's own channels (Interpret Footage, #323).
fn auro_info(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "media.auroInfo";
    let id = item_p(p, "item").ok_or_else(|| bad(CMD, "need `item`"))?;
    let Some(ItemKind::Media(m)) = s.project.item(id).map(|i| &i.kind) else { return Err(bad(CMD, "not a media item")) };
    let decoding = !m.interpret.auro_as_carrier;
    // as carrier the item's source is the plain file: only the setting says it is one
    let carrier = !decoding || s.media.full_res_source(&s.project, id, &*s.services).and_then(|src| src.carrier()).is_some();
    Ok(json!({"carrier": carrier, "decoding": decoding, "audio": m.info.audio().map(|a| a.codec.clone())}))
}

/// `media.dnxInfo`: whether the item's video is DNx (VC-3), the conventions Interpret Footage
/// chose (`auto` = as detected), the ones detected from the container, and the ones it decodes
/// with (CFA4-DNX-SPEC-001 R5).
fn dnx_info(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "media.dnxInfo";
    let id = item_p(p, "item").ok_or_else(|| bad(CMD, "need `item`"))?;
    let Some(ItemKind::Media(m)) = s.project.item(id).map(|i| &i.kind) else { return Err(bad(CMD, "not a media item")) };
    let setting = m.interpret.dnx_conventions;
    let detected = s.media.full_res_source(&s.project, id, &*s.services).and_then(|src| src.dnx_ffmpeg_detected());
    let id_of = |ffmpeg: bool| if ffmpeg { "ffmpeg" } else { "smpte" };
    Ok(json!({
        "dnx": detected.is_some(),
        "setting": setting.map_or("auto", |c| c.id()),
        "detected": detected.map(id_of),
        "effective": detected.map(|d| setting.map_or(id_of(d), |c| c.id())),
    }))
}

fn color_info(s: &mut Session, p: &Value) -> Result<Value> {
    let id = item_p(p, "item").ok_or_else(|| bad("media.colorInfo", "need `item`"))?;
    let Some(ItemKind::Media(m)) = s.project.item(id).map(|i| &i.kind) else { return Err(bad("media.colorInfo", "not a media item")) };
    let detected = m.info.video.as_ref().map(|v| ColorSpace::from_info(&v.color));
    let effective = detected.map(|d| cfa4_render::colorman::effective_space(m, d)).or(m.interpret.color_space);
    let suggestion = detected.and_then(|d| camera_suggestion(s, m, d));
    Ok(json!({
        // what the camera recorded about itself, offered for Interpret Footage; never applied here
        "suggestion": suggestion,
        "detected": detected.map(|c| c.id()),
        "detectedLabel": detected.map(|c| c.label()),
        "metadata": m.info.video.as_ref().map(|v| json!({"transfer": format!("{:?}", v.color.transfer), "primaries": format!("{:?}", v.color.primaries), "matrix": format!("{:?}", v.color.matrix), "range": format!("{:?}", v.color.range)})),
        "override": m.interpret.color_space.map(|c| c.id()),
        "effective": effective.map(|c| c.id()),
        "effectiveLabel": effective.map(|c| c.label()),
        "hdr": effective.is_some_and(|c| c.is_hdr()),
        // mastering display / content light level and the peak tone mapping uses
        "hdrMetadata": m.info.video.as_ref().and_then(|v| v.hdr),
        "toneMapPeakNits": m.info.video.as_ref().and_then(|v| v.hdr.and_then(|h| h.peak_nits())),
    }))
}

/// The colour space the camera's recording metadata names (CFA4-PROFESSIONAL-COLOR-SUITE-001 C3),
/// when it says more than the stream's own codes do. None for offline media, and when the stream
/// is signalled as PQ, HLG or linear: the two would contradict each other.
fn camera_suggestion(s: &Session, m: &cfa4_project::MediaClip, detected: ColorSpace) -> Option<Value> {
    use cfa4_color::Transfer;
    let cfa4_project::MediaRef::File { path } = &m.media else { return None };
    if m.offline || matches!(m.info.video.as_ref()?.color.transfer, Transfer::Pq | Transfer::Hlg | Transfer::Linear) {
        return None;
    }
    let file = s.media.follow(path).ok()?;
    let meta = cfa4_media::camera_meta::read_cached(std::path::Path::new(&file))?;
    let cs = meta.color_space().filter(|cs| *cs != detected)?;
    Some(json!({
        "colorSpace": cs.id(),
        "label": cs.label(),
        "source": cfa4_media::camera_meta::SONY_SOURCE,
        "gamma": meta.gamma,
        "primaries": meta.primaries,
    }))
}

fn presets_of(p: &Value) -> Vec<cfa4_render::lumetri_presets::LumetriPreset> {
    let all = cfa4_render::lumetri_presets::presets();
    let names: Option<Vec<String>> = p.get("names").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_lowercase)).collect());
    let folder = str_p(p, "folder");
    all.into_iter()
        .filter(|x| folder.is_none_or(|f| x.folder.eq_ignore_ascii_case(f)))
        .filter(|x| names.as_ref().is_none_or(|n| n.contains(&x.name.to_lowercase())))
        .collect()
}

fn list_presets(_: &mut Session, p: &Value) -> Result<Value> {
    let v: Vec<Value> = presets_of(p).iter().map(|x| json!({"folder": x.folder, "name": x.name, "description": x.description})).collect();
    Ok(json!({"folders": cfa4_render::lumetri_presets::FOLDERS, "presets": v}))
}

/// Lumetri Presets ▸ apply: a new Lumetri Color configured as the preset on each video clip
/// (added at the end of the clip's effects, like `effects.apply`).
fn apply_preset(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "lumetri.applyPreset";
    let name = str_p(p, "name").ok_or_else(|| bad(cmd, "need `name`"))?;
    let preset = cfa4_render::lumetri_presets::find(name).ok_or_else(|| bad(cmd, format!("no Color Grading preset `{name}`")))?;
    let clips = crate::commands::clips_p(s, p);
    if clips.is_empty() {
        return Err(bad(cmd, "select clips first"));
    }
    let inst = preset.instance();
    let n = s.edit_sequence(&format!("Apply {}", preset.name), |q, _, _| {
        let mut n = 0;
        for t in q.video_tracks.iter_mut() {
            for it in t.items.iter_mut().filter(|i| clips.contains(&i.id)) {
                it.effects.push(inst.clone());
                n += 1;
            }
        }
        Ok(n)
    })?;
    if n == 0 {
        return Err(bad(cmd, "no video clips among the clips"));
    }
    Ok(json!({"preset": preset.name, "clips": n}))
}

fn preset_thumbnails(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "lumetri.presetThumbnails";
    let presets = presets_of(p);
    if presets.is_empty() {
        return Err(bad(cmd, "no presets match"));
    }
    let w = p.get("width").and_then(Value::as_u64).unwrap_or(160).clamp(16, 1920) as usize;
    let h = (w * 9 / 16).max(9);
    // No wider than the presets shown: extra columns are empty cells, and 32 of them at the
    // largest width made a grid of over a gigabyte for ten thumbnails.
    let cols = (p.get("columns").and_then(Value::as_u64).unwrap_or(4).clamp(1, 32) as usize).min(presets.len());
    let img = cfa4_render::lumetri_presets::grid(&presets, cols, w, h);
    let mut out = json!({"presets": presets.iter().map(|x| x.name).collect::<Vec<_>>(), "width": img.w, "height": img.h, "cell": [w, h], "columns": cols});
    if let Some(path) = str_p(p, "path") {
        let png = cfa4_export::encode_png(img.over_black_rgba8(), img.w as u32, img.h as u32).map_err(|e| bad(cmd, e.to_string()))?;
        // Through the host, like every other export (#379): `std::fs` traps on the web.
        s.services.write_file(path, &png).map_err(|e| bad(cmd, format!("{path}: {e}")))?;
        out["path"] = json!(path);
    }
    Ok(out)
}

/// Color Grading ▸ Color Wheels & Match ▸ Apply Match (see `cfa4_render::color_match`): match the
/// clip at the playhead to the sequence frame at the reference time. Sets the three wheels, their
/// lightness and Basic saturation in one undo step.
fn apply_match(s: &mut Session, p: &Value) -> Result<Value> {
    let (clip, idx) = lumetri_clip(s, p, "lumetri.applyMatch")?;
    let seq_id = s.state.active_sequence.ok_or_else(|| bad("lumetri.applyMatch", "no active sequence"))?;
    let reference_t = time_p(s, p, "reference").ok_or_else(|| bad("lumetri.applyMatch", "need `referenceTime`, `referenceFrame` or `referenceTimecode`"))?;
    let skin = bool_p(p, "faceDetection").unwrap_or(true);
    let q = s.active_sequence().ok_or_else(|| bad("lumetri.applyMatch", "no active sequence"))?;
    let (_, it) = q.find_item(clip).ok_or_else(|| bad("lumetri.applyMatch", "no such clip"))?;
    let t = s.playhead().clamp(it.start, it.end() - cfa4_time::Tick(1));
    if it.range().contains(reference_t) {
        return Err(bad("lumetri.applyMatch", "the reference frame is inside the clip being matched; pick a frame from another shot"));
    }
    let base = it.effects[idx].clone();
    // the current shot as Color Grading sees it: the clip with its Color Grading switched off
    let mut probe = (*s.project).clone();
    if let Some((_, pi)) = probe.sequence_mut(seq_id).and_then(|q| q.find_item_mut(clip)) {
        pi.effects[idx].enabled = false;
    }
    let provider = s.media.provider(s.project.clone(), s.services.clone());
    let opts = cfa4_render::RenderOptions { scale: 0.25, working_output: true, ..Default::default() };
    let current = cfa4_render::render_clip(&probe, seq_id, clip, t, opts, &provider).ok_or_else(|| bad("lumetri.applyMatch", "the clip has no picture"))?;
    let reference = cfa4_render::render_sequence(&s.project, seq_id, reference_t, opts, &provider);
    let m = cfa4_render::color_match::solve(&current, &reference, &base, skin);
    let v2 = |a: [f32; 2]| ParamValue::Vec2(cfa4_geom::Vec2::new(a[0] as f64, a[1] as f64));
    let values = [
        ("wheel_shadows", v2(m.shadows)),
        ("wheel_midtones", v2(m.midtones)),
        ("wheel_highlights", v2(m.highlights)),
        ("wheel_shadows_l", ParamValue::Float(m.lightness[0] as f64)),
        ("wheel_midtones_l", ParamValue::Float(m.lightness[1] as f64)),
        ("wheel_highlights_l", ParamValue::Float(m.lightness[2] as f64)),
        ("saturation", ParamValue::Float(m.saturation as f64)),
        ("wheels_on", ParamValue::Bool(true)),
    ];
    s.edit_sequence("Apply Match", |q, _, _| {
        let (_, it) = q.find_item_mut(clip).ok_or(cfa4_edit::EditError::NoItem(clip))?;
        let e = it.effects.get_mut(idx).ok_or_else(|| bad("lumetri.applyMatch", "no Color Grading"))?;
        for (k, v) in &values {
            let prm = e.params.entry(k.to_string()).or_insert_with(|| cfa4_project::Param::new(v.clone()));
            prm.keyframes.clear();
            prm.value = v.clone();
        }
        e.enabled = true;
        Ok(())
    })?;
    Ok(json!({
        "clip": clip.0,
        "shadows": m.shadows, "midtones": m.midtones, "highlights": m.highlights,
        "lightness": m.lightness, "saturation": m.saturation,
        "distanceBefore": m.before, "distanceAfter": m.after,
    }))
}
