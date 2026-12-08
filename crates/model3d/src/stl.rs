//! STL, binary and ASCII: one mesh, one node.

use crate::{Error, Format, IDENTITY, Limits, MeshGeometry, MeshInfo, Node, Scene3d, invalid};

struct Acc {
    min: [f64; 3],
    max: [f64; 3],
    seen: bool,
}

impl Acc {
    fn add(&mut self, p: [f64; 3], out: Option<&mut Vec<[f32; 3]>>) {
        if let Some(o) = out {
            o.push([p[0] as f32, p[1] as f32, p[2] as f32]);
        }
        if !self.seen {
            self.min = p;
            self.max = p;
            self.seen = true;
        }
        for k in 0..3 {
            self.min[k] = self.min[k].min(p[k]);
            self.max[k] = self.max[k].max(p[k]);
        }
    }
}

fn f32_at(b: &[u8], at: usize) -> Option<f64> {
    let s = b.get(at..at.checked_add(4)?)?;
    let v = f32::from_le_bytes([*s.first()?, *s.get(1)?, *s.get(2)?, *s.get(3)?]);
    v.is_finite().then_some(f64::from(v))
}

pub(crate) fn parse(bytes: &[u8], _limits: &Limits, want: bool) -> Result<(Scene3d, Vec<MeshGeometry>), Error> {
    let mut pos: Vec<[f32; 3]> = Vec::new();
    let mut acc = Acc { min: [0.0; 3], max: [0.0; 3], seen: false };
    let mut triangles = 0u64;
    // A binary file declares its triangle count and its size must match exactly; anything else that
    // starts with "solid" is ASCII.
    let declared = bytes.get(80..84).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as u64);
    let binary = declared.is_some_and(|n| 84u64.saturating_add(n.saturating_mul(50)) == bytes.len() as u64);
    if binary {
        let n = declared.unwrap_or(0) as usize;
        for t in 0..n {
            let base = 84 + t * 50 + 12;
            for v in 0..3 {
                let o = base + v * 12;
                let p = [f32_at(bytes, o), f32_at(bytes, o + 4), f32_at(bytes, o + 8)];
                match p {
                    [Some(x), Some(y), Some(z)] => acc.add([x, y, z], want.then_some(&mut pos)),
                    _ => return Err(invalid(Format::Stl, "non-finite vertex coordinate")),
                }
            }
            triangles += 1;
        }
    } else {
        let text = std::str::from_utf8(bytes).map_err(|_| invalid(Format::Stl, "neither a valid binary STL (size mismatch) nor ASCII text"))?;
        if !text.trim_start().to_ascii_lowercase().starts_with("solid") {
            return Err(invalid(Format::Stl, "ASCII STL must start with \"solid\""));
        }
        let mut in_facet = 0u32;
        for line in text.lines() {
            let mut it = line.split_whitespace();
            match it.next() {
                Some("vertex") => {
                    let c: Vec<f64> = it.filter_map(|t| t.parse::<f64>().ok()).filter(|x| x.is_finite()).collect();
                    if c.len() != 3 {
                        return Err(invalid(Format::Stl, "vertex line needs three finite numbers"));
                    }
                    acc.add([c[0], c[1], c[2]], want.then_some(&mut pos));
                    in_facet += 1;
                }
                Some("endfacet") => {
                    if in_facet != 3 {
                        return Err(invalid(Format::Stl, "facet without exactly three vertices"));
                    }
                    triangles += 1;
                    in_facet = 0;
                }
                _ => {}
            }
        }
    }
    if triangles == 0 {
        return Err(invalid(Format::Stl, "no triangles"));
    }
    let mut scene = Scene3d::new(Format::Stl);
    scene.meshes.push(MeshInfo { name: "STL".into(), vertices: triangles.saturating_mul(3), triangles, bounds: acc.seen.then_some((acc.min, acc.max)) });
    scene.nodes.push(Node { name: "STL".into(), parent: None, matrix: IDENTITY, mesh: Some(0), camera: None });
    let geo = if want { vec![MeshGeometry { indices: (0..pos.len() as u32).collect(), positions: pos }] } else { Vec::new() };
    Ok((scene, geo))
}
