//! Wavefront OBJ: objects/groups become nodes, faces are counted as triangles after fan
//! triangulation. Free-form curves and surfaces are reported, not read.

use crate::{Dependency, Error, Format, IDENTITY, Limits, MeshInfo, Node, Scene3d};

#[derive(Default)]
struct Group {
    name: String,
    used: bool,
    triangles: u64,
    min: [f64; 3],
    max: [f64; 3],
    seen: bool,
    verts: std::collections::BTreeSet<usize>,
}

pub(crate) fn parse(bytes: &[u8], limits: &Limits) -> Result<Scene3d, Error> {
    let text = String::from_utf8_lossy(bytes);
    let mut scene = Scene3d::new(Format::Obj);
    let mut positions: Vec<[f64; 3]> = Vec::new();
    let mut groups: Vec<Group> = vec![Group { name: "default".into(), ..Group::default() }];
    let mut materials = std::collections::BTreeSet::new();
    for line in text.lines() {
        let line = line.trim();
        let mut it = line.split_whitespace();
        let Some(tag) = it.next() else { continue };
        match tag {
            "v" => {
                if positions.len() >= limits.max_items.saturating_mul(100) {
                    return Err(Error::TooLarge { what: "vertex count", limit: (limits.max_items as u64).saturating_mul(100) });
                }
                let c: Vec<f64> = it.take(3).filter_map(|t| t.parse::<f64>().ok()).filter(|x| x.is_finite()).collect();
                if c.len() < 3 {
                    return Err(crate::invalid(Format::Obj, "vertex line needs three finite numbers"));
                }
                positions.push([c[0], c[1], c[2]]);
            }
            "o" | "g" => {
                if groups.len() >= limits.max_items {
                    return Err(Error::TooLarge { what: "object count", limit: limits.max_items as u64 });
                }
                let name = line.get(tag.len()..).unwrap_or("").trim();
                groups.push(Group { name: if name.is_empty() { format!("{tag} {}", groups.len()) } else { name.to_string() }, ..Group::default() });
            }
            "f" => {
                let n = positions.len() as i64;
                let mut face: Vec<usize> = Vec::new();
                for t in it {
                    let raw = t.split('/').next().unwrap_or("");
                    let v: i64 = raw.parse().map_err(|_| crate::invalid(Format::Obj, "face index is not a number"))?;
                    let i = if v < 0 { n + v } else { v - 1 };
                    if i < 0 || i >= n {
                        return Err(crate::invalid(Format::Obj, "face index out of range"));
                    }
                    face.push(i as usize);
                }
                if face.len() < 3 {
                    return Err(crate::invalid(Format::Obj, "face with fewer than three vertices"));
                }
                if let Some(g) = groups.last_mut() {
                    g.used = true;
                    g.triangles = g.triangles.saturating_add(face.len() as u64 - 2);
                    for &i in &face {
                        if g.verts.insert(i)
                            && let Some(p) = positions.get(i)
                        {
                            if !g.seen {
                                g.min = *p;
                                g.max = *p;
                                g.seen = true;
                            }
                            for k in 0..3 {
                                g.min[k] = g.min[k].min(p[k]);
                                g.max[k] = g.max[k].max(p[k]);
                            }
                        }
                    }
                }
            }
            "mtllib" => {
                for name in line.get(tag.len()..).unwrap_or("").split_whitespace() {
                    if scene.dependencies.len() >= limits.max_items {
                        return Err(Error::TooLarge { what: "dependency count", limit: limits.max_items as u64 });
                    }
                    scene.dependencies.push(Dependency { uri: name.to_string(), sha256: None, missing: false });
                }
            }
            "usemtl" => {
                materials.insert(line.get(tag.len()..).unwrap_or("").trim().to_string());
            }
            "curv" | "curv2" | "surf" | "cstype" | "parm" | "trim" | "hole" | "scrv" | "sp" => {
                scene.unsupported("free-form", "free-form curves and surfaces are not interpreted");
            }
            "l" | "p" => scene.unsupported("points-lines", "points and lines are not interpreted"),
            _ => {}
        }
    }
    scene.materials = materials.len();
    for g in groups.into_iter().filter(|g| g.used) {
        let mesh = scene.meshes.len();
        scene.meshes.push(MeshInfo { name: g.name.clone(), vertices: g.verts.len() as u64, triangles: g.triangles, bounds: g.seen.then_some((g.min, g.max)) });
        scene.nodes.push(Node { name: g.name, parent: None, matrix: IDENTITY, mesh: Some(mesh), camera: None });
    }
    Ok(scene)
}
