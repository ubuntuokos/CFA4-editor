//! `scene3d.*` (CFA4-OPENUSD-3D-001, U1): 3D assets as references in the project.
//!
//! The project keeps a path and SHA-256 of the file and of every dependency, the import report
//! (what was not carried over) and node-level overrides; the geometry stays in the file. Importing
//! never runs a backend: route A (external EXR exchange) is the default, B (native) is a choice
//! per asset and switching loses nothing (P-A3).

use cfa4_model3d::{Format, Limits, Scene3d as Model};
use cfa4_project::scene3d::{AssetDependency, AssetSummary, MAX_ASSETS, MAX_ENTRIES, NodeOverride, Route, Scene3dAsset, UnsupportedItem};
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
    ]
    .into_iter()
    .chain(crate::scene3d_core::commands())
    .chain(crate::scene3d_prefab::commands())
    .chain(crate::scene3d_validate::commands())
    .chain(crate::scene3d_registry::commands())
    .chain(crate::scene3d_scenes::commands())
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
        "version": a.record.earlier.len() + 1, "earlier": a.record.earlier,
        "origin": a.record.origin, "licence": a.record.licence,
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
            record: Default::default(),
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
        scene.all_nodes().filter(|n| n.asset_uuid.as_ref().is_some_and(|u| !scene.assets.iter().any(|a| &a.uuid == u))).map(|n| n.uuid.as_str()).collect();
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
                a.record.replaced(&a.sha256);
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
