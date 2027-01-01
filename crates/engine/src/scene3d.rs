//! `scene3d.*` (CFA4-OPENUSD-3D-001, U1): 3D assets as references in the project.
//!
//! The project keeps a path and SHA-256 of the file and of every dependency, the import report
//! (what was not carried over) and node-level overrides; the geometry stays in the file. Importing
//! never runs a backend: route A (external EXR exchange) is the default, B (native) is a choice
//! per asset and switching loses nothing (P-A3).

use cfa4_model3d::{Format, Limits, Scene3d as Model};
use cfa4_project::scene3d::{
    AssetDependency, AssetSummary, MAX_ASSETS, MAX_CLIPS, MAX_ENTRIES, MAX_SPEED_TERM, MAX_TEXT, NodeOverride, Route, Scene3dAsset, Scene3dClip,
    UnsupportedItem,
};
use cfa4_time::Tick;
use serde_json::{Value, json};
use std::path::Path;

use crate::commands::{CommandSpec, always, bad, bool_p, str_p, u64_p};
use crate::{Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal };
    vec![
        c("scene3d.import", "Import 3D Asset", r#"{"path":str,"name":str?}"#, import, true),
        c("scene3d.list", "List 3D Assets", "{}", list, false),
        c("scene3d.check", "Check 3D Assets", r#"{"id":n?}"#, check, false),
        c("scene3d.setRoute", "Set 3D Route", r#"{"id":n,"route":"A"|"B"}"#, set_route, true),
        c("scene3d.relink", "Relink 3D Asset", r#"{"id":n,"path":str,"accept":bool?}"#, relink, true),
        c("scene3d.setOverride", "Set 3D Node Override", r#"{"id":n,"node":n,"visible":bool|null?,"matrix":[16 numbers]|null?}"#, set_override, true),
        c("scene3d.setActive", "Set 3D Camera and Animation", r#"{"id":n,"camera":n|null?,"animation":n|null?}"#, set_active, true),
        c(
            "scene3d.export",
            "Export 3D Asset",
            r#"{"id":n,"format":"glb"|"gltf"|"obj"|"stl","dir":str,"name":str?,"overwrite":bool?,"accept":bool?}"#,
            export,
            true,
        ),
        c("scene3d.remove", "Remove 3D Asset", r#"{"id":n}"#, remove, true),
        c(
            "scene3d.clipAdd",
            "Add 3D Clip",
            r#"{"asset":n,"duration":n,"name":str?,"camera":n|null?,"animation":n|null?,"animStart":n?,"speedNum":n?,"speedDen":n?,"loop":bool?}"#,
            clip_add,
            true,
        ),
        c(
            "scene3d.clipSet",
            "Edit 3D Clip",
            r#"{"id":n,"name":str?,"camera":n|null?,"animation":n|null?,"duration":n?,"animStart":n?,"speedNum":n?,"speedDen":n?,"loop":bool?}"#,
            clip_set,
            true,
        ),
        c("scene3d.clipRemove", "Remove 3D Clip", r#"{"id":n}"#, clip_remove, true),
        c("scene3d.clipList", "List 3D Clips", "{}", clip_list, false),
        c("scene3d.clipPlace", "Place 3D Clip on the Timeline", r#"{"id":n,"time":n?,"frame":n?,"seconds":n?,"track":n?}"#, clip_place, true),
        c("scene3d.itemPreview", "Preview Request of a Timeline 3D Clip", r#"{"clip":n,"time":n?,"frame":n?,"seconds":n?}"#, item_preview, false),
        c("scene3d.clipPreview", "Preview Request of a 3D Clip", r#"{"id":n,"at":n}"#, clip_preview, false),
        c("scene3d.clipRender", "Render 3D Clip Preview", r#"{"id":n,"at":n,"width":n?,"height":n?,"out":str?}"#, clip_render, false),
        c(
            "scene3d.itemRender",
            "Render Timeline 3D Clip Preview",
            r#"{"clip":n,"time":n?,"frame":n?,"seconds":n?,"width":n?,"height":n?,"out":str?}"#,
            item_render,
            false,
        ),
    ]
    .into_iter()
    .chain(crate::scene3d_core::commands())
    .chain(crate::scene3d_validate::commands())
    .collect()
}

/// Reject a stale scene revision when the caller sent one. Missing `revision` keeps the old
/// commands working for clients that do not track it yet.
pub(crate) fn check_revision(s: &Session, cmd: &str, p: &Value) -> Result<()> {
    let Some(want) = p.get("revision").and_then(Value::as_u64) else { return Ok(()) };
    if want != s.project.scene3d.revision {
        return Err(bad(cmd, format!("stale scene revision {want}; current is {}", s.project.scene3d.revision)));
    }
    Ok(())
}

pub(crate) fn bump_scene(proj: &mut cfa4_project::Project) {
    proj.scene3d.bump_revision();
}

fn format_name(f: Format) -> &'static str {
    match f {
        Format::Gltf => "gltf",
        Format::Glb => "glb",
        Format::Obj => "obj",
        Format::Stl => "stl",
        Format::Usd => "usd",
    }
}

fn summary(m: &Model) -> AssetSummary {
    AssetSummary {
        nodes: m.nodes.len() as u64,
        meshes: m.meshes.len() as u64,
        triangles: m.triangle_count(),
        cameras: m.cameras.len() as u64,
        animations: m.animations.len() as u64,
        materials: m.materials as u64,
    }
}

/// Reads any supported asset: the in-process readers, or the separate USD worker for `.usd*` (U2).
fn read_asset(path: &Path) -> std::result::Result<(Model, String), String> {
    let limits = Limits::default();
    if path.extension().and_then(|e| e.to_str()).and_then(Format::from_extension) == Some(Format::Usd) {
        let worker = cfa4_usd_import::discover().map_err(|e| e.to_string())?;
        return cfa4_usd_import::import_file(&worker, path, &limits).map_err(|e| e.to_string());
    }
    cfa4_model3d::read_file(path, &limits).map_err(|e| e.to_string())
}

fn read(cmd: &str, path: &str) -> Result<(Model, String)> {
    read_asset(Path::new(path)).map_err(|e| bad(cmd, e))
}

fn deps_of(m: &Model) -> Vec<AssetDependency> {
    m.dependencies.iter().map(|d| AssetDependency { uri: d.uri.clone(), sha256: d.sha256.clone(), missing: d.missing }).collect()
}

fn unsupported_of(m: &Model) -> Vec<UnsupportedItem> {
    m.unsupported.iter().map(|u| UnsupportedItem { code: u.code.clone(), detail: u.detail.clone() }).collect()
}

fn id_p(cmd: &str, p: &Value) -> Result<u64> {
    u64_p(p, "id").ok_or_else(|| bad(cmd, "need `id`"))
}

fn view(a: &Scene3dAsset) -> Value {
    json!({
        "id": a.id, "uuid": a.uuid, "name": a.name, "path": a.path, "sha256": a.sha256, "format": a.format,
        "importerVersion": a.importer_version, "route": if a.route == Route::A { "A" } else { "B" },
        "summary": {"nodes": a.summary.nodes, "meshes": a.summary.meshes, "triangles": a.summary.triangles,
            "cameras": a.summary.cameras, "animations": a.summary.animations, "materials": a.summary.materials},
        "dependencies": a.dependencies.iter().map(|d| json!({"uri": d.uri, "sha256": d.sha256, "missing": d.missing})).collect::<Vec<_>>(),
        "unsupported": a.unsupported.iter().map(|u| json!({"code": u.code, "detail": u.detail})).collect::<Vec<_>>(),
        "activeCamera": a.active_camera, "activeAnimation": a.active_animation,
        "overrides": a.overrides.len(),
    })
}

fn import(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.import";
    let path = str_p(p, "path").ok_or_else(|| bad(C, "need `path`"))?;
    let (model, hash) = read(C, path)?;
    // the same content (file and dependencies) is one asset; place it again with scene nodes
    let deps: Vec<AssetDependency> = deps_of(&model).into_iter().take(MAX_ENTRIES).collect();
    if let Some(a) = s.project.scene3d.assets.iter().find(|a| a.sha256 == hash && a.format == format_name(model.format) && a.dependencies == deps) {
        return Ok(json!({"id": a.id, "meshes": model.meshes.len(), "asset": view(a), "existing": true}));
    }
    if s.project.scene3d.assets.len() >= MAX_ASSETS {
        return Err(bad(C, format!("a project holds at most {MAX_ASSETS} 3D assets")));
    }
    let abs = std::path::absolute(path).map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string());
    let name = str_p(p, "name")
        .map(str::to_string)
        .or_else(|| Path::new(path).file_stem().and_then(|f| f.to_str()).map(str::to_string))
        .unwrap_or_else(|| "3D asset".into());
    let report = unsupported_of(&model);
    let (summary_v, nmeshes) = (summary(&model), model.meshes.len());
    let id = s.edit("Import 3D Asset", |proj, _| {
        let id = proj.alloc_id();
        proj.scene3d.assets.push(Scene3dAsset {
            id,
            uuid: uuid::Uuid::now_v7().to_string(),
            name,
            path: abs,
            sha256: hash,
            format: format_name(model.format).to_string(),
            importer_version: cfa4_model3d::IMPORTER_VERSION,
            route: Route::A,
            dependencies: deps,
            unsupported: report,
            summary: summary_v,
            active_camera: None,
            active_animation: None,
            overrides: Vec::new(),
            humanoid: None,
            extra: Default::default(),
        });
        bump_scene(proj);
        Ok(id)
    })?;
    let a = s.project.scene3d.get(id).map(view).unwrap_or(Value::Null);
    Ok(json!({"id": id, "meshes": nmeshes, "asset": a}))
}

fn list(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({"assets": s.project.scene3d.assets.iter().map(view).collect::<Vec<_>>()}))
}

/// Re-read one asset from disk and compare with what the project recorded (U1-A4).
fn check_one(doc: Option<&Path>, a: &Scene3dAsset) -> Value {
    let Ok(path) = crate::doc_path::resolve(&a.path, doc) else {
        return json!({"id": a.id, "status": "refused", "changed": [], "missing": [a.path]});
    };
    if !Path::new(&path).is_file() {
        return json!({"id": a.id, "status": "missing", "changed": [], "missing": [a.path]});
    }
    let Ok((model, hash)) = read_asset(Path::new(&path)) else {
        return json!({"id": a.id, "status": "unreadable", "changed": [], "missing": []});
    };
    let mut changed = Vec::new();
    let mut missing = Vec::new();
    if hash != a.sha256 {
        changed.push(a.path.clone());
    }
    for d in &model.dependencies {
        if d.missing {
            missing.push(d.uri.clone());
        } else if a.dependencies.iter().find(|x| x.uri == d.uri).is_some_and(|x| x.sha256 != d.sha256) {
            changed.push(d.uri.clone());
        }
    }
    let status = if !missing.is_empty() {
        "missing-dependency"
    } else if !changed.is_empty() {
        "changed"
    } else {
        "ok"
    };
    json!({"id": a.id, "status": status, "changed": changed, "missing": missing})
}

fn check(s: &mut Session, p: &Value) -> Result<Value> {
    let doc = s.path.as_deref().map(Path::new);
    let only = u64_p(p, "id");
    let results: Vec<Value> = s.project.scene3d.assets.iter().filter(|a| only.is_none_or(|i| i == a.id)).map(|a| check_one(doc, a)).collect();
    if let Some(i) = only
        && results.is_empty()
    {
        return Err(bad("scene3d.check", format!("no 3D asset {i}")));
    }
    // scene nodes whose asset was removed
    let scene = &s.project.scene3d;
    let dangling: Vec<&str> =
        scene.nodes.iter().filter(|n| n.asset_uuid.as_ref().is_some_and(|u| !scene.assets.iter().any(|a| &a.uuid == u))).map(|n| n.uuid.as_str()).collect();
    Ok(json!({"results": results, "danglingNodes": dangling}))
}

fn set_route(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setRoute";
    let id = id_p(C, p)?;
    let route = str_p(p, "route").and_then(Route::from_name).ok_or_else(|| bad(C, "`route` is A or B"))?;
    s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?;
    check_revision(s, C, p)?;
    s.edit("Set 3D Route", |proj, _| {
        if let Some(a) = proj.scene3d.get_mut(id) {
            a.route = route;
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"id": id}))
}

fn relink(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.relink";
    let id = id_p(C, p)?;
    let path = str_p(p, "path").ok_or_else(|| bad(C, "need `path`"))?;
    let old = s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?.clone();
    let (model, hash) = read(C, path)?;
    if hash != old.sha256 && !bool_p(p, "accept").unwrap_or(false) {
        return Err(bad(C, "the file differs from the one imported (SHA-256); pass `accept: true` to relink to it anyway"));
    }
    let abs = std::path::absolute(path).map(|a| a.to_string_lossy().into_owned()).unwrap_or_else(|_| path.to_string());
    let same = hash == old.sha256;
    check_revision(s, C, p)?;
    s.edit("Relink 3D Asset", |proj, _| {
        if let Some(a) = proj.scene3d.get_mut(id) {
            a.path = abs;
            a.dependencies = deps_of(&model).into_iter().take(MAX_ENTRIES).collect();
            if !same {
                a.sha256 = hash;
                a.format = format_name(model.format).to_string();
                a.importer_version = cfa4_model3d::IMPORTER_VERSION;
                a.unsupported = unsupported_of(&model);
                a.summary = summary(&model);
                // node numbers of the old file mean nothing in a different one
                a.overrides.clear();
                if let Some(h) = &mut a.humanoid {
                    h.roles.clear();
                }
                a.active_camera = None;
                a.active_animation = None;
                // indices of the old file mean nothing in a different one
                for c in proj.scene3d.clips.iter_mut().filter(|c| c.asset == id) {
                    c.camera = None;
                    c.animation = None;
                }
            }
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"id": id, "sameFile": same}))
}

fn set_override(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setOverride";
    let id = id_p(C, p)?;
    let node = u64_p(p, "node").ok_or_else(|| bad(C, "need `node`"))?;
    let a = s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?;
    if node >= a.summary.nodes {
        return Err(bad(C, format!("node {node} is out of range (the asset has {} nodes)", a.summary.nodes)));
    }
    let existing = a.overrides.iter().find(|o| o.node == node).cloned().unwrap_or(NodeOverride { node, visible: None, matrix: None });
    let visible = match p.get("visible") {
        None => existing.visible,
        Some(Value::Null) => None,
        Some(v) => Some(v.as_bool().ok_or_else(|| bad(C, "`visible` is a boolean or null"))?),
    };
    let matrix = match p.get("matrix") {
        None => existing.matrix,
        Some(Value::Null) => None,
        Some(v) => {
            let arr = v.as_array().filter(|a| a.len() == 16).ok_or_else(|| bad(C, "`matrix` is 16 numbers or null"))?;
            let mut m = [0.0f64; 16];
            for (slot, x) in m.iter_mut().zip(arr) {
                *slot = x.as_f64().filter(|f| f.is_finite()).ok_or_else(|| bad(C, "`matrix` holds finite numbers"))?;
            }
            Some(m)
        }
    };
    if a.overrides.len() >= MAX_ENTRIES && !a.overrides.iter().any(|o| o.node == node) {
        return Err(bad(C, "too many overrides"));
    }
    check_revision(s, C, p)?;
    s.edit("Set 3D Node Override", |proj, _| {
        if let Some(a) = proj.scene3d.get_mut(id) {
            a.overrides.retain(|o| o.node != node);
            if visible.is_some() || matrix.is_some() {
                a.overrides.push(NodeOverride { node, visible, matrix });
                a.overrides.sort_by_key(|o| o.node);
            }
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"id": id, "node": node}))
}

fn set_active(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.setActive";
    let id = id_p(C, p)?;
    let a = s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?;
    let pick = |key: &str, limit: u64, current: Option<u64>| -> Result<Option<u64>> {
        match p.get(key) {
            None => Ok(current),
            Some(Value::Null) => Ok(None),
            Some(v) => {
                let i = v.as_u64().ok_or_else(|| bad(C, format!("`{key}` is an index or null")))?;
                if i >= limit { Err(bad(C, format!("`{key}` {i} is out of range ({limit})"))) } else { Ok(Some(i)) }
            }
        }
    };
    let camera = pick("camera", a.summary.cameras, a.active_camera)?;
    let animation = pick("animation", a.summary.animations, a.active_animation)?;
    check_revision(s, C, p)?;
    s.edit("Set 3D Camera and Animation", |proj, _| {
        if let Some(a) = proj.scene3d.get_mut(id) {
            a.active_camera = camera;
            a.active_animation = animation;
        }
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"id": id}))
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.remove";
    let id = id_p(C, p)?;
    s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?;
    check_revision(s, C, p)?;
    s.edit("Remove 3D Asset", |proj, _| {
        proj.scene3d.assets.retain(|a| a.id != id);
        // a clip cannot outlive its asset; one undo step brings both back
        proj.drop_scene3d_clips(|c| c.asset == id);
        bump_scene(proj);
        Ok(())
    })?;
    Ok(json!({"id": id}))
}

/// `scene3d.export` (CFA4-OPENUSD-3D-EXPORT-001, U3a). Without `accept` it only reports what the
/// target format cannot hold (A2: no report, no file); with `accept: true` it writes into `dir`.
/// The source file is read again and must still be the one the project recorded; it is never
/// overwritten.
fn export(s: &mut Session, p: &Value) -> Result<Value> {
    use cfa4_model3d::{ExportFormat, ExportOptions, plan_export, read_geometry_file, write_export};
    const C: &str = "scene3d.export";
    let id = id_p(C, p)?;
    let format = str_p(p, "format").and_then(ExportFormat::from_name).ok_or_else(|| bad(C, "`format` is glb, gltf, obj or stl"))?;
    let dir = str_p(p, "dir").ok_or_else(|| bad(C, "need `dir`, the output folder"))?;
    let a = s.project.scene3d.get(id).ok_or_else(|| bad(C, format!("no 3D asset {id}")))?.clone();
    let doc = s.path.as_deref().map(Path::new);
    let src = crate::doc_path::resolve(&a.path, doc).map_err(|e| bad(C, e.to_string()))?;
    let (geo, hash) = read_geometry_file(Path::new(&src), &Limits::default()).map_err(|e| bad(C, e.to_string()))?;
    if hash != a.sha256 {
        return Err(bad(C, "the file changed since it was imported; check it and relink first"));
    }
    let opts = ExportOptions { overrides: a.overrides.iter().map(|o| (o.node as usize, o.visible, o.matrix)).collect() };
    let plan = plan_export(&geo, format, &opts);
    let loss: Vec<Value> = plan.loss.iter().map(|l| json!({"code": l.code, "detail": l.detail})).collect();
    if !bool_p(p, "accept").unwrap_or(false) {
        return Ok(json!({"written": false, "loss": loss, "files": []}));
    }
    let stem = str_p(p, "name").map(str::to_string).unwrap_or_else(|| a.name.clone());
    let out_dir = Path::new(dir);
    let source = std::fs::canonicalize(&src).map_err(|e| bad(C, e.to_string()))?;
    if let Ok(real_dir) = std::fs::canonicalize(out_dir) {
        for ext in format.extensions() {
            if std::fs::canonicalize(real_dir.join(format!("{stem}.{ext}"))).is_ok_and(|t| t == source) {
                return Err(bad(C, "the output would overwrite the source file"));
            }
        }
    }
    let files = write_export(&plan, out_dir, &stem, bool_p(p, "overwrite").unwrap_or(false)).map_err(|e| bad(C, e.to_string()))?;
    Ok(json!({"written": true, "loss": loss, "files": files.iter().map(|f| f.to_string_lossy()).collect::<Vec<_>>()}))
}

/// An optional integer parameter that may be `null`: `Ok(None)` when absent, `Ok(Some(None))` for null.
fn opt_idx(cmd: &str, p: &Value, key: &str, limit: u64) -> Result<Option<Option<u64>>> {
    match p.get(key) {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => {
            let i = v.as_u64().ok_or_else(|| bad(cmd, format!("`{key}` is an index or null")))?;
            if i >= limit { Err(bad(cmd, format!("`{key}` {i} is out of range ({limit})"))) } else { Ok(Some(Some(i))) }
        }
    }
}

fn int_p(cmd: &str, p: &Value, key: &str, lo: i64, hi: i64) -> Result<Option<i64>> {
    match p.get(key) {
        None => Ok(None),
        Some(v) => {
            let n = v.as_i64().filter(|n| (lo..=hi).contains(n)).ok_or_else(|| bad(cmd, format!("`{key}` is a whole number from {lo} to {hi}")))?;
            Ok(Some(n))
        }
    }
}

fn clip_view(c: &Scene3dClip) -> Value {
    json!({
        "id": c.id, "name": c.name, "asset": c.asset, "camera": c.camera, "animation": c.animation,
        "animStart": c.anim_start.0, "duration": c.duration.0, "speedNum": c.speed_num, "speedDen": c.speed_den, "loop": c.looped,
    })
}

/// Applies the optional fields of `p` to `c` (shared by add and set); validates against `a`.
fn apply_clip(cmd: &str, p: &Value, a: &Scene3dAsset, c: &mut Scene3dClip) -> Result<()> {
    if let Some(n) = str_p(p, "name") {
        if n.len() > MAX_TEXT {
            return Err(bad(cmd, "`name` is too long"));
        }
        c.name = n.to_string();
    }
    if let Some(v) = opt_idx(cmd, p, "camera", a.summary.cameras)? {
        c.camera = v;
    }
    if let Some(v) = opt_idx(cmd, p, "animation", a.summary.animations)? {
        c.animation = v;
    }
    if let Some(n) = int_p(cmd, p, "duration", 1, Tick::MAX.0)? {
        c.duration = Tick(n);
    }
    if let Some(n) = int_p(cmd, p, "animStart", 0, Tick::MAX.0)? {
        c.anim_start = Tick(n);
    }
    if let Some(n) = int_p(cmd, p, "speedNum", 1, MAX_SPEED_TERM)? {
        c.speed_num = n;
    }
    if let Some(n) = int_p(cmd, p, "speedDen", 1, MAX_SPEED_TERM)? {
        c.speed_den = n;
    }
    if let Some(b) = bool_p(p, "loop") {
        c.looped = b;
    }
    Ok(())
}

fn clip_add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.clipAdd";
    let asset = u64_p(p, "asset").ok_or_else(|| bad(C, "need `asset`"))?;
    if p.get("duration").is_none() {
        return Err(bad(C, "need `duration` (ticks)"));
    }
    let a = s.project.scene3d.get(asset).ok_or_else(|| bad(C, format!("no 3D asset {asset}")))?.clone();
    if s.project.scene3d.clips.len() >= MAX_CLIPS {
        return Err(bad(C, format!("a project holds at most {MAX_CLIPS} 3D clips")));
    }
    // default pick: what the asset has selected
    let mut clip = Scene3dClip {
        id: 0,
        name: format!("{} clip", a.name),
        asset,
        camera: a.active_camera,
        animation: a.active_animation,
        anim_start: Tick::ZERO,
        duration: Tick(1),
        speed_num: 1,
        speed_den: 1,
        looped: false,
    };
    apply_clip(C, p, &a, &mut clip)?;
    let id = s.edit("Add 3D Clip", |proj, _| {
        clip.id = proj.alloc_id();
        let id = clip.id;
        proj.scene3d.clips.push(clip);
        Ok(id)
    })?;
    Ok(json!({"id": id, "clip": s.project.scene3d.clip(id).map(clip_view)}))
}

fn clip_id(cmd: &str, s: &Session, p: &Value) -> Result<(u64, Scene3dClip)> {
    let id = id_p(cmd, p)?;
    let c = s.project.scene3d.clip(id).ok_or_else(|| bad(cmd, format!("no 3D clip {id}")))?.clone();
    Ok((id, c))
}

fn clip_set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.clipSet";
    let (id, mut clip) = clip_id(C, s, p)?;
    let a = s.project.scene3d.get(clip.asset).ok_or_else(|| bad(C, "the clip's asset is gone"))?.clone();
    apply_clip(C, p, &a, &mut clip)?;
    s.edit("Edit 3D Clip", |proj, _| {
        if let Some(c) = proj.scene3d.clips.iter_mut().find(|c| c.id == id) {
            *c = clip;
        }
        Ok(())
    })?;
    Ok(json!({"id": id, "clip": s.project.scene3d.clip(id).map(clip_view)}))
}

fn clip_remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.clipRemove";
    let (id, _) = clip_id(C, s, p)?;
    s.edit("Remove 3D Clip", |proj, _| {
        proj.drop_scene3d_clips(|c| c.id == id);
        Ok(())
    })?;
    Ok(json!({"id": id}))
}

fn clip_list(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({"clips": s.project.scene3d.clips.iter().map(clip_view).collect::<Vec<_>>()}))
}

/// The time-dependent preview of a clip as a *request*: which file, route, camera, animation and
/// animation time a picture must be drawn for at the clip-local tick `at`. This command only answers
/// the request (`rendered: false`); the picture itself is `scene3d.clipRender`, drawn by the built-in
/// software 3D preview (N-5) with no external engine.
fn clip_preview(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.clipPreview";
    let (id, clip) = clip_id(C, s, p)?;
    let at = int_p(C, p, "at", i64::MIN / 4, i64::MAX / 4)?.ok_or_else(|| bad(C, "need `at` (ticks from the clip start)"))?;
    preview_request(s, C, id, &clip, Tick(at))
}

fn preview_request(s: &Session, c: &str, id: u64, clip: &Scene3dClip, at: Tick) -> Result<Value> {
    let a = s.project.scene3d.get(clip.asset).ok_or_else(|| bad(c, "the clip's asset is gone"))?;
    // the animation's length comes from the file, so the pick must still match it
    let doc = s.path.as_deref().map(Path::new);
    let anim_len = match clip.animation {
        None => Tick::ZERO,
        Some(i) => {
            let path = crate::doc_path::resolve(&a.path, doc).map_err(|e| bad(c, e.to_string()))?;
            let (model, hash) = read_asset(Path::new(&path)).map_err(|e| bad(c, e))?;
            if hash != a.sha256 {
                return Err(bad(c, "the file changed since it was imported; check it and relink first"));
            }
            let secs = model.animations.get(i as usize).map(|x| x.duration_secs).ok_or_else(|| bad(c, "the animation no longer exists in the file"))?;
            if secs.is_finite() && secs > 0.0 { Tick::from_seconds_f64(secs.min(1.0e6)) } else { Tick::ZERO }
        }
    };
    let time = clip.animation_time(at, anim_len);
    Ok(json!({
        "id": id, "rendered": false, "inside": time.is_some(),
        "asset": a.id, "path": a.path, "sha256": a.sha256, "route": if a.route == Route::A { "A" } else { "B" },
        "camera": clip.camera, "animation": clip.animation,
        "animationTime": time.map(|t| t.0), "animationSeconds": time.map(Tick::seconds),
    }))
}

/// `scene3d.clipPlace`: the 3D clip as a real timeline clip (video track, at `time` or the
/// playhead, the clip's own length, one undo step). It is draggable and trimmable like any other
/// clip; its picture stays empty until a 3D backend renders it (VFX-8), so nothing is drawn.
fn clip_place(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.clipPlace";
    let (id, clip) = clip_id(C, s, p)?;
    s.project.scene3d.get(clip.asset).ok_or_else(|| bad(C, "the clip's asset is gone"))?;
    let (name, dur) = (clip.name.clone(), clip.duration);
    let existing = s.project.items.values().find(|i| matches!(&i.kind, cfa4_project::ItemKind::Scene3dClip(c) if *c == id)).map(|i| i.id);
    let item_name = name.clone();
    let ti = crate::graphics::place_video_clip(s, C, &name, p, "Place 3D Clip", Vec::new(), move |pr, _| {
        let item = existing.unwrap_or_else(|| pr.add_item(&item_name, cfa4_project::Label::Mango, cfa4_project::ItemKind::Scene3dClip(id), None));
        (item, dur)
    })?;
    Ok(json!({"id": id, "clip": ti.0}))
}

/// `scene3d.itemPreview`: the render request for a 3D clip on the timeline at sequence time `time`
/// (default the playhead): trims and the clip's own speed, loop and start are applied. No pixels.
fn item_preview(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.itemPreview";
    let cid = crate::commands::clip_p(p, "clip").ok_or_else(|| bad(C, "need `clip` (a timeline clip)"))?;
    let t = crate::commands::time_p(s, p, "").unwrap_or_else(|| s.playhead());
    let seq = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
    let ti = seq.all_tracks().find_map(|tr| tr.item(cid)).ok_or_else(|| bad(C, "no such timeline clip"))?;
    let id = match s.project.item(ti.item).map(|i| &i.kind) {
        Some(cfa4_project::ItemKind::Scene3dClip(c)) => *c,
        _ => return Err(bad(C, "the clip is not a 3D clip")),
    };
    let clip = s.project.scene3d.clip(id).ok_or_else(|| bad(C, "the 3D clip is gone"))?.clone();
    // the clip's local tick: how far into it the timeline clip is, plus what was trimmed off its head
    let local = (t - ti.start) + ti.source_in;
    let inside = t >= ti.start && t < ti.end();
    let mut v = preview_request(s, C, id, &clip, if inside { local } else { Tick(-1) })?;
    v["clip"] = json!(cid.0);
    Ok(v)
}

/// Largest side of a 3D preview picture asked of the engine.
const MAX_RENDER_SIDE: i64 = 4096;
const DEFAULT_RENDER: (i64, i64) = (640, 360);

/// `scene3d.clipRender`: one picture of a 3D clip at the clip-local tick `at`, from the clip's camera at its
/// animation time, drawn by the built-in software 3D preview ([`cfa4_render::raster3d`], N-5). The picture is
/// a preview (flat shading, no textures or shadows), premultiplied linear RGBA; with `out` it is written as a
/// PNG, without it the answer carries only what was drawn.
fn clip_render(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.clipRender";
    let (id, clip) = clip_id(C, s, p)?;
    let at = int_p(C, p, "at", i64::MIN / 4, i64::MAX / 4)?.ok_or_else(|| bad(C, "need `at` (ticks from the clip start)"))?;
    render_clip_at(s, C, p, id, &clip, Tick(at))
}

/// `scene3d.itemRender`: the same for a 3D clip on the timeline at sequence time `time` (default the playhead),
/// trims and the clip's own speed, loop and start applied.
fn item_render(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "scene3d.itemRender";
    let cid = crate::commands::clip_p(p, "clip").ok_or_else(|| bad(C, "need `clip` (a timeline clip)"))?;
    let t = crate::commands::time_p(s, p, "").unwrap_or_else(|| s.playhead());
    let seq = s.active_sequence().ok_or(crate::EngineError::NoSequence)?;
    let ti = seq.all_tracks().find_map(|tr| tr.item(cid)).ok_or_else(|| bad(C, "no such timeline clip"))?;
    let id = match s.project.item(ti.item).map(|i| &i.kind) {
        Some(cfa4_project::ItemKind::Scene3dClip(c)) => *c,
        _ => return Err(bad(C, "the clip is not a 3D clip")),
    };
    let clip = s.project.scene3d.clip(id).ok_or_else(|| bad(C, "the 3D clip is gone"))?.clone();
    let local = (t - ti.start) + ti.source_in;
    let inside = t >= ti.start && t < ti.end();
    let mut v = render_clip_at(s, C, p, id, &clip, if inside { local } else { Tick(-1) })?;
    v["clip"] = json!(cid.0);
    Ok(v)
}

fn render_clip_at(s: &mut Session, c: &str, p: &Value, id: u64, clip: &Scene3dClip, at: Tick) -> Result<Value> {
    let side = |key: &str, default: i64| int_p(c, p, key, 1, MAX_RENDER_SIDE).map(|v| v.unwrap_or(default));
    let (w, h) = (side("width", DEFAULT_RENDER.0)?, side("height", DEFAULT_RENDER.1)?);
    let out = str_p(p, "out").filter(|o| !o.is_empty());
    let geo = s.media.scene3d_geometry(&s.project, clip.asset).map_err(|e| bad(c, e))?;
    let picked = clip.animation.and_then(|i| usize::try_from(i).ok());
    let anim_len = match picked {
        None => Tick::ZERO,
        Some(i) => {
            let secs = geo.scene.animations.get(i).map(|x| x.duration_secs).ok_or_else(|| bad(c, "the animation no longer exists in the file"))?;
            if secs.is_finite() && secs > 0.0 { Tick::from_seconds_f64(secs.min(1.0e6)) } else { Tick::ZERO }
        }
    };
    let time = clip.animation_time(at, anim_len);
    let mut v = json!({
        "id": id, "engine": "builtin", "rendered": false, "inside": time.is_some(), "width": w, "height": h,
        "camera": clip.camera, "animation": clip.animation, "animationTime": time.map(|t| t.0), "animationSeconds": time.map(Tick::seconds),
        "note": "preview: flat shading, no textures or shadows",
    });
    let Some(time) = time else { return Ok(v) };
    let sel = picked.map(|i| (i, time.seconds()));
    let img = cfa4_render::raster3d::render_view(&geo, clip.camera, sel, w as usize, h as usize, &cfa4_render::raster3d::Raster3dLimits::default())
        .map_err(|e| bad(c, e.to_string()))?;
    let covered = img.px.chunks_exact(4).filter(|p| p[3] > 0.0).count();
    v["rendered"] = json!(true);
    v["coveredPixels"] = json!(covered);
    if let Some(out) = out {
        let png = cfa4_export::still::encode(&img, cfa4_export::still::StillFormat::Png, 8).map_err(|e| bad(c, e.to_string()))?;
        std::fs::write(out, &png).map_err(|e| bad(c, format!("cannot write {out}: {e}")))?;
        v["out"] = json!(out);
        v["bytes"] = json!(png.len());
    }
    Ok(v)
}
