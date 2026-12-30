//! What the 3D preview draws (CFA4-THREEJS-PLAN-001 G3): the world-space triangles of the
//! project's assets at one time. glTF and GLB are posed by [`PoseAsset`] (the same pose as the
//! anatomical check, CFA4-ANATOMICAL-INTELLIGENCE-001 AN-X2), with the asset's active animation
//! and node overrides; OBJ and STL are drawn as imported. An asset placed by scene nodes is drawn
//! once per visible node, otherwise once where its file puts it. Nothing here changes the project.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use cfa4_model3d::{Limits, MeshGeometry, PoseAsset, SceneGeometry, read_geometry_file};
use cfa4_project::scene3d::{EvaluatedScene, Scene3dAsset, SceneNode};
use cfa4_time::Tick;

use crate::Session;

/// Most vertices of one frame.
const MAX_VERTICES: usize = 4_000_000;
/// Most instances and the deepest node chain that are followed.
const MAX_INSTANCES: usize = 1024;

enum Loaded {
    Posed(PoseAsset),
    Static(SceneGeometry),
}

type Key = (PathBuf, Option<SystemTime>, u64);

/// Assets read once and kept while their files do not change.
#[derive(Default)]
pub struct GeometryCache(HashMap<Key, Rc<Loaded>>);

#[derive(Debug, Default, PartialEq)]
pub struct Drawn {
    pub meshes: Vec<MeshGeometry>,
    /// The meshes of the selected scene nodes (and of the nodes under them), drawn highlighted.
    pub selected: Vec<MeshGeometry>,
    /// Asset id and what was left out: `unreadable`, `no-geometry`, `static-pose`,
    /// `no-animation`, `too-large`.
    pub warnings: Vec<(u64, &'static str)>,
}

/// The triangles of every asset of the project at `time`. `scene` is the evaluated scene of the
/// same time.
pub fn scene_meshes(session: &Session, scene: &EvaluatedScene, time: Tick, cache: &mut GeometryCache, selection: &[String]) -> Drawn {
    let mut out = Drawn::default();
    let mut used = HashMap::new();
    let mut vertices = 0usize;
    let document = session.path.as_deref().map(Path::new);
    for asset in &session.project.scene3d.assets {
        let Some((key, loaded)) = load(asset, document, cache) else {
            out.warnings.push((asset.id, if asset.format == "usd" { "no-geometry" } else { "unreadable" }));
            continue;
        };
        used.insert(key, loaded.clone());
        let meshes = match posed(asset, &loaded, time, &mut out.warnings) {
            Some(m) => m,
            None => continue,
        };
        for (placement, selected) in placements(asset, &scene.nodes, selection) {
            let count: usize = meshes.iter().map(|m| m.positions.len()).sum();
            vertices = vertices.saturating_add(count);
            if vertices > MAX_VERTICES {
                out.warnings.push((asset.id, "too-large"));
                break;
            }
            let list = if selected { &mut out.selected } else { &mut out.meshes };
            list.extend(meshes.iter().map(|m| placed(m, placement.as_ref())));
        }
    }
    cache.0 = used;
    out
}

/// Where the move gizmo of the node `uuid` stands: its world position and the world direction of
/// one unit of each of its translation coordinates. `None` when there is no such visible node.
pub fn gizmo_frame(nodes: &[SceneNode], uuid: &str) -> Option<([f64; 3], [[f64; 3]; 3])> {
    let find = |u: &str| nodes.iter().find(|n| n.uuid == u);
    let node = find(uuid)?;
    let parent = |n: &&SceneNode| n.parent.as_deref().and_then(find);
    let mut matrix: Option<[f64; 16]> = None;
    for (i, n) in std::iter::successors(Some(node), parent).take(MAX_INSTANCES).enumerate() {
        if !n.visible {
            return None;
        }
        if i > 0 {
            let local = trs(n);
            matrix = Some(matrix.map_or(local, |m| mul(&local, &m)));
        }
    }
    let [a, b, c, _, d, e, f, _, g, h, i, _, x, y, z, _] = matrix.unwrap_or([1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]);
    let [tx, ty, tz] = node.transform.translation;
    let origin = [a * tx + d * ty + g * tz + x, b * tx + e * ty + h * tz + y, c * tx + f * ty + i * tz + z];
    Some((origin, [[a, b, c], [d, e, f], [g, h, i]]))
}

fn load(asset: &Scene3dAsset, document: Option<&Path>, cache: &GeometryCache) -> Option<(Key, Rc<Loaded>)> {
    let path = PathBuf::from(crate::doc_path::resolve(&asset.path, document).ok()?);
    let meta = std::fs::metadata(&path).ok().filter(std::fs::Metadata::is_file)?;
    let key = (path, meta.modified().ok(), meta.len());
    if let Some(found) = cache.0.get(&key) {
        return Some((key, found.clone()));
    }
    let limits = Limits::default();
    let path = key.0.as_path();
    let loaded = match PoseAsset::load(path, &limits) {
        Ok(p) => Loaded::Posed(p),
        // OBJ, STL, or a glTF the strict pose reader refuses: draw it as imported
        Err(_) => Loaded::Static(read_geometry_file(path, &limits).ok()?.0),
    };
    Some((key, Rc::new(loaded)))
}

/// The asset's meshes in its own world coordinates.
fn posed(asset: &Scene3dAsset, loaded: &Loaded, time: Tick, warnings: &mut Vec<(u64, &'static str)>) -> Option<Vec<MeshGeometry>> {
    let hidden_node = |n: usize| asset.overrides.iter().any(|o| o.visible == Some(false) && usize::try_from(o.node) == Ok(n));
    let replaced: Vec<(usize, [f64; 16])> = asset.overrides.iter().filter_map(|o| Some((usize::try_from(o.node).ok()?, o.matrix?))).collect();
    match loaded {
        Loaded::Posed(p) => {
            let mut animation = asset.active_animation.and_then(|a| usize::try_from(a).ok());
            if animation.is_some_and(|a| a >= p.animation_count()) {
                warnings.push((asset.id, "no-animation"));
                animation = None;
            }
            let Ok(pose) = p.evaluate_overridden(animation, time, &replaced) else {
                warnings.push((asset.id, "unreadable"));
                return None;
            };
            // a hidden node hides everything under it
            let hidden = |node: usize| std::iter::successors(Some(node), |&n| p.parent(n)).any(hidden_node);
            Some(pose.meshes.into_iter().filter(|m| !hidden(m.node)).map(|m| MeshGeometry { positions: m.positions, indices: m.indices }).collect())
        }
        Loaded::Static(g) => {
            if asset.format == "gltf" || asset.format == "glb" {
                warnings.push((asset.id, "static-pose"));
            }
            let nodes = &g.scene.nodes;
            let parent = |n: usize| nodes.get(n).and_then(|n| n.parent);
            Some(
                nodes
                    .iter()
                    .enumerate()
                    .filter(|&(i, _)| !std::iter::successors(Some(i), |&n| parent(n)).take(nodes.len()).any(hidden_node))
                    .filter_map(|(i, n)| {
                        let m = g.meshes.get(n.mesh?)?;
                        Some(placed(m, Some(&g.scene.world_matrix(i))))
                    })
                    .collect(),
            )
        }
    }
}

/// Where the asset is drawn: one matrix per visible scene node that places it, or a single
/// unmoved copy when no node names it. The flag says whether the node or one above it is selected.
fn placements(asset: &Scene3dAsset, nodes: &[SceneNode], selection: &[String]) -> Vec<(Option<[f64; 16]>, bool)> {
    let mine: Vec<&SceneNode> = nodes.iter().filter(|n| !asset.uuid.is_empty() && n.asset_uuid.as_deref() == Some(asset.uuid.as_str())).collect();
    if mine.is_empty() {
        return vec![(None, false)];
    }
    let parent = |n: &&SceneNode| n.parent.as_ref().and_then(|u| nodes.iter().find(|p| &p.uuid == u));
    mine.into_iter()
        .take(MAX_INSTANCES)
        .filter_map(|node| {
            let mut matrix = None;
            let mut selected = false;
            for n in std::iter::successors(Some(node), &parent).take(MAX_INSTANCES) {
                if !n.visible {
                    return None;
                }
                selected |= selection.contains(&n.uuid);
                let local = trs(n);
                matrix = Some(matrix.map_or(local, |m| mul(&local, &m)));
            }
            Some((matrix, selected))
        })
        .collect()
}

fn trs(n: &SceneNode) -> [f64; 16] {
    let t = &n.transform;
    let [x, y, z, w] = t.normalized_rotation().unwrap_or([0.0, 0.0, 0.0, 1.0]);
    let ([sx, sy, sz], [tx, ty, tz]) = (t.scale, t.translation);
    [
        (1.0 - 2.0 * (y * y + z * z)) * sx,
        2.0 * (x * y + z * w) * sx,
        2.0 * (x * z - y * w) * sx,
        0.0,
        2.0 * (x * y - z * w) * sy,
        (1.0 - 2.0 * (x * x + z * z)) * sy,
        2.0 * (y * z + x * w) * sy,
        0.0,
        2.0 * (x * z + y * w) * sz,
        2.0 * (y * z - x * w) * sz,
        (1.0 - 2.0 * (x * x + y * y)) * sz,
        0.0,
        tx,
        ty,
        tz,
        1.0,
    ]
}

/// Column-major `a × b`.
fn mul(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        let (column, row) = (i / 4, i % 4);
        *slot = (0..4).map(|k| a.get(k * 4 + row).copied().unwrap_or(0.0) * b.get(column * 4 + k).copied().unwrap_or(0.0)).sum();
    }
    out
}

fn placed(m: &MeshGeometry, matrix: Option<&[f64; 16]>) -> MeshGeometry {
    let Some(&[a, b, c, _, d, e, f, _, g, h, i, _, x, y, z, _]) = matrix else { return m.clone() };
    let positions = m
        .positions
        .iter()
        .map(|p| {
            let [px, py, pz] = p.map(f64::from);
            [a * px + d * py + g * pz + x, b * px + e * py + h * pz + y, c * px + f * py + i * pz + z].map(|v| v as f32)
        })
        .collect();
    MeshGeometry { positions, indices: m.indices.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// One triangle under a parent node, as a GLB with an animation that moves the parent by +2 X.
    fn glb() -> Vec<u8> {
        let mut bin = Vec::new();
        for v in [0.0f32, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0] {
            bin.extend(v.to_le_bytes());
        }
        let view = |o: usize, l: usize| json!({"buffer": 0, "byteOffset": o, "byteLength": l});
        let mut text = json!({
            "asset": {"version": "2.0"}, "scene": 0, "scenes": [{"nodes": [0]}],
            "nodes": [{"name": "root", "children": [1]}, {"name": "tri", "mesh": 0}],
            "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
            "animations": [{"samplers": [{"input": 1, "output": 2}], "channels": [{"sampler": 0, "target": {"node": 0, "path": "translation"}}]}],
            "accessors": [
                {"bufferView": 0, "componentType": 5126, "count": 3, "type": "VEC3", "min": [0, 0, 0], "max": [1, 1, 0]},
                {"bufferView": 1, "componentType": 5126, "count": 2, "type": "SCALAR"},
                {"bufferView": 2, "componentType": 5126, "count": 2, "type": "VEC3"}
            ],
            "bufferViews": [view(0, 36), view(36, 8), view(44, 24)],
            "buffers": [{"byteLength": bin.len()}]
        })
        .to_string()
        .into_bytes();
        while !text.len().is_multiple_of(4) {
            text.push(b' ');
        }
        let mut out = b"glTF".to_vec();
        for word in [2, 28 + text.len() as u32 + bin.len() as u32, text.len() as u32, 0x4E4F_534A] {
            out.extend(word.to_le_bytes());
        }
        out.extend(text);
        for word in [bin.len() as u32, 0x004E_4942] {
            out.extend(word.to_le_bytes());
        }
        out.extend(bin);
        out
    }

    fn draw(s: &Session, time: Tick, cache: &mut GeometryCache) -> Drawn {
        scene_meshes(s, &s.project.scene3d.evaluate(time), time, cache, &[])
    }

    #[test]
    fn draws_the_pose_the_overrides_and_each_placement() {
        let dir = std::env::temp_dir().join(format!("cfa4-viewport3d-geometry-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.glb");
        std::fs::write(&file, glb()).unwrap();
        let mut s = Session::default();
        let mut cache = GeometryCache::default();
        assert_eq!(draw(&s, Tick::ZERO, &mut cache), Drawn::default());
        let id = s.execute("scene3d.import", json!({"path": file.to_string_lossy()})).unwrap()["id"].as_u64().unwrap();
        let rest = draw(&s, Tick::ZERO, &mut cache);
        assert_eq!(rest.warnings, []);
        assert_eq!(rest.meshes, [MeshGeometry { positions: vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], indices: vec![0, 1, 2] }]);

        std::sync::Arc::make_mut(&mut s.project).scene3d.assets[0].active_animation = Some(0);
        let end = Tick::from_seconds_f64(1.0);
        assert_eq!(draw(&s, end, &mut cache).meshes[0].positions[0], [2.0, 0.0, 0.0]);
        std::sync::Arc::make_mut(&mut s.project).scene3d.assets[0].active_animation = Some(7);
        assert_eq!(draw(&s, end, &mut cache).warnings, [(id, "no-animation")]);
        std::sync::Arc::make_mut(&mut s.project).scene3d.assets[0].active_animation = None;

        s.execute("scene3d.setOverride", json!({"id": id, "node": 0, "visible": false})).unwrap();
        assert!(draw(&s, Tick::ZERO, &mut cache).meshes.is_empty());
        s.execute("edit.undo", json!({})).unwrap();

        let uuid = s.project.scene3d.assets[0].uuid.clone();
        for (name, x) in [("left", -5.0), ("right", 5.0)] {
            s.execute("scene3d.addNode", json!({"name": name, "assetUuid": uuid})).unwrap();
            std::sync::Arc::make_mut(&mut s.project).scene3d.nodes.last_mut().unwrap().transform.translation = [x, 0.0, 0.0];
        }
        let two = draw(&s, Tick::ZERO, &mut cache);
        assert_eq!(two.meshes.iter().map(|m| m.positions[0][0]).collect::<Vec<_>>(), [-5.0, 5.0]);

        let right = s.project.scene3d.nodes.last().unwrap().uuid.clone();
        let one = scene_meshes(&s, &s.project.scene3d.evaluate(Tick::ZERO), Tick::ZERO, &mut cache, &[right]);
        assert_eq!((one.meshes.len(), one.selected.len()), (1, 1));
        assert_eq!(one.selected[0].positions[0][0], 5.0);

        // the gizmo stands at the node, with the parent's rotation and scale on its axes
        let mut nodes = s.project.scene3d.nodes.clone();
        let (parent, child) = (nodes[nodes.len() - 2].uuid.clone(), nodes[nodes.len() - 1].uuid.clone());
        let n = nodes.len();
        nodes[n - 2].transform.translation = [1.0, 2.0, 3.0];
        nodes[n - 2].transform.scale = [2.0, 2.0, 2.0];
        nodes[n - 1].transform.translation = [1.0, 0.0, 0.0];
        nodes[n - 1].parent = Some(parent);
        let (origin, axes) = gizmo_frame(&nodes, &child).expect("gizmo");
        assert_eq!(origin, [3.0, 2.0, 3.0]);
        assert_eq!(axes, [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 2.0]]);
        nodes[n - 2].visible = false;
        assert_eq!(gizmo_frame(&nodes, &child), None);

        std::fs::write(&file, b"broken").unwrap();
        assert_eq!(draw(&s, Tick::ZERO, &mut cache).warnings, [(id, "unreadable")]);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
