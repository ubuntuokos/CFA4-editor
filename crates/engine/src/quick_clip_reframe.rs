//! Quick Clip F2 (CFA4-CFA3-CREATIVE-001 0.4 §3 and §5a): face-framed Auto Reframe (YuNet) and the
//! split-screen podcast / interview layout.
//!
//! | Command | What it does |
//! |---|---|
//! | `face.model` | the YuNet face model's record (source, licence, size) and whether it is downloaded |
//! | `face.downloadModel` | downloads it (confined `cfa4-fetch`, pinned URL and SHA-256) after the user accepted the licence; writes the licence sidecar |
//! | `quickClip.reframeSubject` | the quick clip's Auto Reframe follows faces or the saliency centroid (one undo step) |
//! | `quickClip.splitScreen` | two speakers in the two halves of the frame: one two-shot clip (left and right face) or two clips (one undo step) |
//!
//! The face model is never bundled: without it (or in a build without the `yunet` feature) the
//! Face subject keeps the saliency centroid, so a reframe still works, only less well. The model
//! runs on the CPU (tract, pure Rust): no GPU vendor is needed (R5.3).

#[cfg(feature = "yunet")]
use std::sync::Arc;

use cfa4_project::{ClipId, ItemId, Param, ParamValue, TrackKind};
#[cfg(feature = "yunet")]
use cfa4_render::image::Image;
use cfa4_time::TimeRange;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, bool_p, str_p};
use crate::{EngineError, Result, Session};

/// The licence sidecar written next to the downloaded model (plan 0.4 §3: „licenc-sidecar”).
pub const SIDECAR: &str = "yunet.attribution";

/// The face finder Auto Reframe uses: YuNet on an sRGB copy of the analysis frame.
#[cfg(feature = "yunet")]
struct YuNetFinder(cfa4_face::YuNet);

#[cfg(feature = "yunet")]
impl cfa4_render::vfx::FaceFinder for YuNetFinder {
    fn faces(&self, img: &Image) -> Vec<cfa4_face::Face> {
        let rgb: Vec<u8> = img
            .px
            .chunks_exact(4)
            .flat_map(|p| [p[0], p[1], p[2]].map(|v| (cfa4_color::linear_to_srgb(if v.is_finite() { v.clamp(0.0, 1.0) } else { 0.0 }) * 255.0).round() as u8))
            .collect();
        // a frame the model cannot read counts as one without a face (the centroid takes over)
        self.0.detect(&rgb, img.w, img.h).unwrap_or_default()
    }
}

/// Install the face finder when the model is downloaded (and this build can run it). Called at
/// startup and after a download; returns whether faces are followed now.
pub fn install_finder() -> bool {
    #[cfg(feature = "yunet")]
    {
        if cfa4_render::vfx::face_finder_installed() {
            return true;
        }
        let Some(dir) = crate::transcript::models_dir() else { return false };
        match cfa4_face::YuNet::load(&dir) {
            Ok(net) => {
                cfa4_render::vfx::set_face_finder(Some(Arc::new(YuNetFinder(net))));
                true
            }
            Err(_) => false,
        }
    }
    #[cfg(not(feature = "yunet"))]
    {
        false
    }
}

fn model_installed() -> bool {
    crate::transcript::models_dir().is_some_and(|d| cfa4_face::installed(&d))
}

/// `face.model`: the YuNet model's record and its state. Hosts show this, ask for the one-time
/// licence acceptance, then run `face.downloadModel`. Nothing is downloaded by any other command.
fn model(_: &mut Session, _: &Value) -> Result<Value> {
    let m = &cfa4_face::MODEL;
    let dir = crate::transcript::models_dir();
    Ok(json!({
        "id": m.id, "name": m.name, "description": m.description, "author": m.author,
        "license": m.license, "licenseUrl": m.license_url, "source": m.source, "size": m.size(),
        "dir": dir.as_ref().map(|d| cfa4_face::model_dir(d).to_string_lossy().to_string()),
        "installed": model_installed(),
        "detectorAvailable": cfg!(feature = "yunet"),
        "downloadAvailable": cfg!(feature = "speech-download"),
        "following": cfa4_render::vfx::face_finder_installed(),
    }))
}

/// The licence sidecar's text: what was downloaded, from where, under which licence.
pub fn sidecar_text() -> String {
    let m = &cfa4_face::MODEL;
    let mut t = format!(
        "# {}\n# Downloaded by CFA4 after the user accepted the licence; not part of CFA4.\nlicense: {}\nlicense-url: {}\nauthor: {}\nsource: {}\n",
        m.name, m.license, m.license_url, m.author, m.source
    );
    for f in m.files {
        t.push_str(&format!("file: {} sha256={} size={} url={}\n", f.name, f.sha256, f.size, f.url));
    }
    t
}

/// `face.downloadModel {licenseAccepted: true}`: download YuNet into the model store and start
/// following faces. Refused unless the caller says the user has seen the licence and accepted it.
fn download_model(_: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "face.downloadModel";
    if bool_p(p, "licenseAccepted") != Some(true) {
        return Err(bad(
            CMD,
            "the model's licence must be shown and accepted first: pass `licenseAccepted: true` after the user accepted it (see `face.model`)",
        ));
    }
    let dir = crate::transcript::models_dir().ok_or_else(|| EngineError::Other("no data directory for models".into()))?;
    let target = cfa4_face::model_dir(&dir);
    #[cfg(feature = "speech-download")]
    {
        let files = cfa4_face::MODEL.files.iter().map(|f| (f.name.to_string(), f.url.to_string(), f.sha256.to_string(), f.size));
        crate::security::download(&target, files, &mut |_, _, _| true).map_err(|e| EngineError::Other(format!("downloading the YuNet face model: {e}")))?;
        std::fs::write(target.join(SIDECAR), sidecar_text()).map_err(|e| EngineError::Other(format!("writing the model's licence note: {e}")))?;
        let following = install_finder();
        Ok(json!({"model": cfa4_face::MODEL.id, "dir": target.to_string_lossy(), "following": following}))
    }
    #[cfg(not(feature = "speech-download"))]
    {
        let _ = target;
        Err(EngineError::Other("model downloads are not available in this build (built without the `speech-download` feature)".into()))
    }
}

/// The quick clip (the marked sequence, else the active one).
fn quick_seq(s: &Session) -> Result<ItemId> {
    crate::quick_clip::marked(s).or(s.state.active_sequence).filter(|q| s.project.sequence(*q).is_some()).ok_or(EngineError::NoSequence)
}

fn set(fx: &mut cfa4_project::EffectInstance, id: &str, v: ParamValue) {
    fx.params.insert(id.to_string(), Param::new(v));
}

fn subject_p(p: &Value, cmd: &str) -> Result<bool> {
    match str_p(p, "subject") {
        Some("face") => Ok(true),
        Some("saliency") => Ok(false),
        Some(o) => Err(bad(cmd, format!("unknown subject `{o}`; use face or saliency"))),
        None => Err(bad(cmd, "need `subject`: face or saliency")),
    }
}

/// Set the subject of every Auto Reframe of sequence `seq` (one undo step); returns how many.
pub fn set_reframe_subject(s: &mut Session, seq: ItemId, face: bool, label: &str) -> Result<usize> {
    s.edit(label, |p, _| {
        let q = p.sequence_mut(seq).ok_or(EngineError::NoSequence)?;
        let mut n = 0;
        for t in q.video_tracks.iter_mut() {
            for it in &mut t.items {
                if !it.effects.iter().any(|e| e.effect == "auto_reframe") {
                    continue;
                }
                for fx in it.effects.iter_mut().filter(|e| e.effect == "auto_reframe") {
                    set(fx, "subject", ParamValue::Choice(u32::from(face)));
                    n += 1;
                }
            }
        }
        Ok(n)
    })
}

/// What the sequence's Auto Reframe follows (`face` when any instance follows faces, `saliency`
/// when they all follow the centroid, null without Auto Reframe), for `quickClip.state`.
pub fn subject_of(q: &cfa4_project::Sequence) -> Value {
    let mut any = false;
    for fx in q.video_tracks.iter().flat_map(|t| t.items.iter()).flat_map(|i| i.effects.iter()).filter(|e| e.effect == "auto_reframe") {
        any = true;
        if matches!(fx.param("subject").map(|p| &p.value), Some(ParamValue::Choice(1))) {
            return json!("face");
        }
    }
    if any { json!("saliency") } else { Value::Null }
}

fn reframe_subject(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "quickClip.reframeSubject";
    let face = subject_p(p, CMD)?;
    let seq = quick_seq(s)?;
    if face {
        install_finder();
    }
    let n = set_reframe_subject(s, seq, face, "Quick Clip Reframe Subject")?;
    Ok(json!({
        "sequence": seq.0, "subject": if face { "face" } else { "saliency" }, "clips": n,
        "faceModelInstalled": model_installed(), "following": face && cfa4_render::vfx::face_finder_installed(),
    }))
}

/// The two halves of a `w × h` frame: (centre x, centre y, width, height) of the top/left and the
/// bottom/right one.
pub fn halves(w: f64, h: f64, stacked: bool) -> [(f64, f64, f64, f64); 2] {
    if stacked {
        [(w / 2.0, h / 4.0, w, h / 2.0), (w / 2.0, h * 3.0 / 4.0, w, h / 2.0)]
    } else {
        [(w / 4.0, h / 2.0, w / 2.0, h), (w * 3.0 / 4.0, h / 2.0, w / 2.0, h)]
    }
}

/// What a clip needs to fill one half: Motion scale (%, covering the half), the Auto Reframe
/// custom aspect (in source pixels) and the crop (% of each side) that leaves exactly the half.
pub fn half_fit(src_w: f64, src_h: f64, par: f64, half_w: f64, half_h: f64) -> Option<(f64, f64, f64, f64)> {
    let dw = src_w * par;
    if !(dw > 0.0 && src_h > 0.0 && half_w > 0.0 && half_h > 0.0 && par > 0.0) || ![dw, src_h, half_w, half_h].iter().all(|v| v.is_finite()) {
        return None;
    }
    let scale = (half_w / dw).max(half_h / src_h);
    // the visible window in source pixels
    let (vw, vh) = (half_w / scale / par, half_h / scale);
    let crop_x = ((1.0 - vw / src_w) / 2.0 * 100.0).clamp(0.0, 50.0);
    let crop_y = ((1.0 - vh / src_h) / 2.0 * 100.0).clamp(0.0, 50.0);
    Some((scale * 100.0, (vw / vh).clamp(0.1, 10.0), crop_x, crop_y))
}

/// Lay a clip out in one half: Auto Reframe (Face, `pick`, custom aspect) then Crop, Motion moved
/// and scaled to the half; Scale to Frame Size off so the scale is the one set here.
fn lay_out(it: &mut cfa4_project::TrackItem, fit: (f64, f64, f64, f64), centre: (f64, f64), pick: u32) -> Result<()> {
    let (scale, aspect, crop_x, crop_y) = fit;
    let reframe_def = cfa4_project::find_effect("auto_reframe").ok_or_else(|| EngineError::Other("Auto Reframe is not available".into()))?;
    let crop_def = cfa4_project::find_effect("crop").ok_or_else(|| EngineError::Other("Crop is not available".into()))?;
    // earlier layouts (and their crops) are replaced, not stacked
    it.effects.retain(|e| e.effect != "auto_reframe" && !(e.effect == "crop" && e.def().is_some_and(|d| !d.intrinsic)));
    let mut rf = reframe_def.instance();
    set(&mut rf, "aspect", ParamValue::Choice(5));
    set(&mut rf, "custom_aspect", ParamValue::Float(aspect));
    set(&mut rf, "subject", ParamValue::Choice(1));
    set(&mut rf, "face", ParamValue::Choice(pick));
    let mut crop = crop_def.instance();
    for (k, v) in [("left", crop_x), ("right", crop_x), ("top", crop_y), ("bottom", crop_y)] {
        set(&mut crop, k, ParamValue::Float(v));
    }
    let pos = it.effects.iter().position(|e| e.def().is_some_and(|d| d.intrinsic)).unwrap_or(it.effects.len());
    it.effects.insert(pos, crop);
    it.effects.insert(pos, rf);
    it.scale_to_frame = false;
    let m = it.effect_mut("motion").ok_or_else(|| EngineError::Other("the clip has no Motion".into()))?;
    m.enabled = true;
    set(m, "position", ParamValue::Vec2(cfa4_geom::Vec2::new(centre.0, centre.1)));
    for k in ["scale", "scale_width"] {
        set(m, k, ParamValue::Float(scale));
    }
    Ok(())
}

fn clip_ids(p: &Value, cmd: &str) -> Result<Option<Vec<ClipId>>> {
    match p.get("clips") {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Array(a)) => {
            let ids: Vec<ClipId> = a.iter().map(|v| v.as_u64().map(ClipId).ok_or_else(|| bad(cmd, "`clips` must be clip ids"))).collect::<Result<_>>()?;
            if ids.is_empty() || ids.len() > 2 {
                return Err(bad(cmd, "`clips` takes one clip (a two-shot) or two clips (one per speaker)"));
            }
            Ok(Some(ids))
        }
        Some(_) => Err(bad(cmd, "`clips` must be a list of clip ids")),
    }
}

/// `quickClip.splitScreen {clips?, layout?}`: two speakers in the two halves of the quick clip's
/// frame (stacked: top and bottom, the usual vertical podcast; sideBySide: left and right). One
/// clip is a two-shot: it is copied to a free video track above, the top/left copy follows the
/// leftmost face and the other one the rightmost. Two clips each follow their largest face. Without
/// `clips`, the V1 clip under the playhead is the two-shot. One undo step.
fn split_screen(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "quickClip.splitScreen";
    let stacked = match str_p(p, "layout") {
        None | Some("stacked") => true,
        Some("sideBySide") => false,
        Some(o) => return Err(bad(CMD, format!("unknown layout `{o}`; use stacked or sideBySide"))),
    };
    let seq = quick_seq(s)?;
    let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
    let clips = match clip_ids(p, CMD)? {
        Some(c) => c,
        None => {
            let at = s.playhead();
            let c = q
                .video_tracks
                .first()
                .and_then(|t| t.items.iter().find(|i| i.start <= at && at < i.start + i.duration))
                .map(|i| i.id)
                .ok_or_else(|| bad(CMD, "no clip under the playhead on V1: move the playhead over the two-shot, or pass `clips`"))?;
            vec![c]
        }
    };
    let mut found = Vec::new();
    for c in &clips {
        let (tid, it) = q.find_item(*c).ok_or_else(|| bad(CMD, format!("clip {} is not in the quick clip", c.0)))?;
        let track = q.track(tid).ok_or_else(|| bad(CMD, "no such track"))?;
        if track.kind != TrackKind::Video {
            return Err(bad(CMD, format!("clip {} is not a video clip", c.0)));
        }
        if track.locked {
            return Err(bad(CMD, format!("clip {} is on a locked track", c.0)));
        }
        let (sw, sh) = cfa4_render::source_size(&s.project, it.item).ok_or_else(|| bad(CMD, format!("clip {} has no picture", c.0)))?;
        let par = cfa4_render::source_par(&s.project, it.item).map_or(1.0, |sp| cfa4_project::par_ratio(cfa4_project::sane_par(sp)));
        found.push((*c, tid, TimeRange::new(it.start, it.duration), (sw as f64, sh as f64, par)));
    }
    if let [(a, ..), (b, ..)] = found.as_slice()
        && a == b
    {
        return Err(bad(CMD, "give two different clips, or one two-shot"));
    }
    let (fw, fh) = (crate::social::display_width(q) as f64, q.settings.height as f64);
    let halves = halves(fw, fh, stacked);
    let two_shot = found.len() == 1;
    install_finder();
    let (top, bottom) = s.edit_group("Quick Clip Split Screen", |s| {
        // a two-shot needs a free video track above it over the clip's range for its copy
        let copy_track = match found.first() {
            Some((_, tid, range, _)) if two_shot => {
                let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
                let from = q.video_tracks.iter().position(|t| t.id == *tid).unwrap_or(0);
                let free = q
                    .video_tracks
                    .iter()
                    .skip(from + 1)
                    .find(|t| !t.locked && t.items.iter().all(|i| i.start + i.duration <= range.start || range.start + range.duration <= i.start))
                    .map(|t| t.id);
                match free {
                    Some(t) => Some(t),
                    None => {
                        let before: Vec<_> = q.video_tracks.iter().map(|t| t.id).collect();
                        s.execute("sequence.open", json!({"item": seq.0}))?;
                        s.execute("sequence.addTracks", json!({"video": 1, "audio": 0}))?;
                        let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
                        Some(
                            q.video_tracks
                                .iter()
                                .map(|t| t.id)
                                .find(|id| !before.contains(id))
                                .ok_or_else(|| EngineError::Other("could not add a video track".into()))?,
                        )
                    }
                }
            }
            _ => None,
        };
        s.edit("Quick Clip Split Screen", |pr, st| {
            let copy_id = copy_track.map(|_| ClipId(pr.alloc_id()));
            let q = pr.sequence_mut(seq).ok_or(EngineError::NoSequence)?;
            let mut placed = Vec::new();
            for (n, (c, _, _, (sw, sh, par))) in found.iter().enumerate() {
                let (cx, cy, hw, hh) = halves[n];
                let fit = half_fit(*sw, *sh, *par, hw, hh).ok_or_else(|| bad(CMD, format!("clip {} has no usable picture size", c.0)))?;
                let (tid, _) = q.find_item(*c).ok_or_else(|| bad(CMD, "the clip went away"))?;
                let t = q.track_mut(tid).ok_or_else(|| bad(CMD, "no such track"))?;
                let it = t.items.iter_mut().find(|i| i.id == *c).ok_or_else(|| bad(CMD, "the clip went away"))?;
                // a two-shot's original shows the left face, its copy the right one
                lay_out(it, fit, (cx, cy), if two_shot { 1 } else { 0 })?;
                placed.push(*c);
                if let (Some(track), Some(id)) = (copy_track, copy_id) {
                    let (cx, cy, hw, hh) = halves[1];
                    let fit = half_fit(*sw, *sh, *par, hw, hh).ok_or_else(|| bad(CMD, "no usable picture size"))?;
                    let mut copy: cfa4_project::TrackItem = (**it).clone();
                    copy.id = id;
                    // the copy is picture only: the two-shot's sound plays once
                    copy.link = None;
                    copy.group = None;
                    lay_out(&mut copy, fit, (cx, cy), 2)?;
                    let start = copy.start;
                    let t = q.track_mut(track).ok_or_else(|| bad(CMD, "the new track went away"))?;
                    let pos = t.items.partition_point(|x| x.start <= start);
                    t.items.insert(pos, copy.into());
                    placed.push(id);
                }
            }
            q.check().map_err(EngineError::Other)?;
            st.selection = placed.clone();
            match placed.as_slice() {
                [a, b] => Ok((*a, *b)),
                _ => Err(bad(CMD, "the layout needs two pictures")),
            }
        })
    })?;
    Ok(json!({
        "sequence": seq.0, "layout": if stacked { "stacked" } else { "sideBySide" },
        "top": top.0, "bottom": bottom.0, "twoShot": two_shot,
        "faceModelInstalled": model_installed(), "following": cfa4_render::vfx::face_finder_installed(),
    }))
}

fn has_quick_seq(s: &Session) -> std::result::Result<(), String> {
    quick_seq(s).map(|_| ()).map_err(|_| "no sequence is open".into())
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "face.model",
            label: "Face Model Info",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: model,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "face.downloadModel",
            label: "Download Face Model",
            menu: &[],
            shortcut: None,
            params: r#"{"licenseAccepted":bool}"#,
            enabled: |_| {
                if cfg!(feature = "speech-download") {
                    Ok(())
                } else {
                    Err("model downloads are not available in this build (built without the `speech-download` feature)".into())
                }
            },
            run: download_model,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "quickClip.reframeSubject",
            label: "Quick Clip Reframe Subject",
            menu: &[],
            shortcut: None,
            params: r#"{"subject":"face"|"saliency"}"#,
            enabled: has_quick_seq,
            run: reframe_subject,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "quickClip.splitScreen",
            label: "Quick Clip Split Screen",
            menu: &[],
            shortcut: None,
            params: r#"{"clips":[id]?,"layout":"stacked"|"sideBySide"="stacked"}"#,
            enabled: has_quick_seq,
            run: split_screen,
            journal: true,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}
