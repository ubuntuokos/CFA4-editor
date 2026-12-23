//! `vfx.*` (CFA4-VFX-001, VFX-2): the project's VFX node graphs as editing data.
//!
//! | Command | |
//! |---|---|
//! | `vfx.graph.list` | the graphs (id, name, clip, node and edge counts) or one graph in full |
//! | `vfx.graph.add` / `vfx.graph.set` / `vfx.graph.remove` | create a graph, rename it or bind it to a clip, delete it |
//! | `vfx.node.add` / `vfx.node.set` / `vfx.node.remove` | add a node of an effect kind, change its parameters or position, delete it with its edges |
//! | `vfx.edge.add` / `vfx.edge.remove` | connect or disconnect two ports; an edge that would close a cycle is refused |
//!
//! A graph is editing data only (X-1): nothing here evaluates it. Every edit is one undo step; every
//! number from the caller is checked (finite, within the limits of [`cfa4_project::vfx_graph`]).

use cfa4_project::vfx_graph::{MAX_EDGES, MAX_GRAPHS, MAX_NODES, MAX_PARAMS, MAX_TEXT, VfxEdge, VfxGraph, VfxNode};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::{Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal };
    vec![
        c("vfx.graph.list", "List VFX Graphs", r#"{"graph":n?}"#, list, false),
        c("vfx.graph.add", "Add VFX Graph", r#"{"name":str?,"clip":n?}"#, graph_add, true),
        c("vfx.graph.set", "Set VFX Graph", r#"{"graph":n,"name":str?,"clip":n|null?}"#, graph_set, true),
        c("vfx.graph.remove", "Remove VFX Graph", r#"{"graph":n}"#, graph_remove, true),
        c("vfx.node.add", "Add VFX Node", r#"{"graph":n,"kind":str,"params":{name:n}?,"pos":[n,n]?}"#, node_add, true),
        c("vfx.node.set", "Set VFX Node", r#"{"graph":n,"node":n,"params":{name:n}?,"pos":[n,n]?}"#, node_set, true),
        c("vfx.node.remove", "Remove VFX Node", r#"{"graph":n,"node":n}"#, node_remove, true),
        c("vfx.edge.add", "Add VFX Edge", r#"{"graph":n,"from":n,"fromPort":str?,"to":n,"toPort":str?}"#, edge_add, true),
        c("vfx.edge.remove", "Remove VFX Edge", r#"{"graph":n,"from":n,"fromPort":str?,"to":n,"toPort":str?}"#, edge_remove, true),
    ]
}

fn graph<'a>(s: &'a Session, cmd: &str, p: &Value) -> Result<&'a VfxGraph> {
    let id = u64_p(p, "graph").ok_or_else(|| bad(cmd, "need `graph`"))?;
    s.project.vfx_graphs.get(id).ok_or_else(|| bad(cmd, format!("no graph {id}")))
}

fn node_id(cmd: &str, p: &Value, key: &str) -> Result<u32> {
    u64_p(p, key).and_then(|v| u32::try_from(v).ok()).ok_or_else(|| bad(cmd, format!("need `{key}` as a node id")))
}

fn text(cmd: &str, key: &str, v: &str, allow_empty: bool) -> Result<String> {
    let t = v.trim();
    if (t.is_empty() && !allow_empty) || t.len() > MAX_TEXT {
        return Err(bad(cmd, format!("`{key}` must be 1 to {MAX_TEXT} bytes")));
    }
    Ok(t.to_string())
}

fn port(cmd: &str, p: &Value, key: &str, default: &str) -> Result<String> {
    match str_p(p, key) {
        Some(v) => text(cmd, key, v, false),
        None => Ok(default.to_string()),
    }
}

fn params_p(cmd: &str, p: &Value) -> Result<Option<Vec<(String, f64)>>> {
    let Some(v) = p.get("params") else { return Ok(None) };
    let obj = v.as_object().ok_or_else(|| bad(cmd, "`params` must be an object of numbers"))?;
    if obj.len() > MAX_PARAMS {
        return Err(bad(cmd, format!("at most {MAX_PARAMS} parameters")));
    }
    let mut out = Vec::with_capacity(obj.len());
    for (k, v) in obj {
        let x = v.as_f64().filter(|x| x.is_finite()).ok_or_else(|| bad(cmd, format!("parameter `{k}` must be a finite number")))?;
        out.push((text(cmd, "params name", k, false)?, x));
    }
    Ok(Some(out))
}

fn pos_p(cmd: &str, p: &Value) -> Result<Option<[f64; 2]>> {
    let Some(v) = p.get("pos") else { return Ok(None) };
    let a = v.as_array().filter(|a| a.len() == 2).ok_or_else(|| bad(cmd, "`pos` must be [x, y]"))?;
    let g = |i: usize| a.get(i).and_then(Value::as_f64).filter(|x| x.is_finite() && x.abs() <= 1.0e7);
    match (g(0), g(1)) {
        (Some(x), Some(y)) => Ok(Some([x, y])),
        _ => Err(bad(cmd, "`pos` must be two finite numbers")),
    }
}

fn graph_view(g: &VfxGraph) -> Value {
    json!({
        "id": g.id, "name": g.name, "clip": g.clip,
        "nodes": g.nodes.iter().map(|n| json!({"id": n.id, "kind": n.kind, "params": n.params, "pos": n.pos})).collect::<Vec<_>>(),
        "edges": g.edges.iter().map(|e| json!({"from": e.from, "fromPort": e.from_port, "to": e.to, "toPort": e.to_port})).collect::<Vec<_>>(),
    })
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    if p.get("graph").is_some() {
        return Ok(graph_view(graph(s, "vfx.graph.list", p)?));
    }
    let items: Vec<Value> = s
        .project
        .vfx_graphs
        .items
        .iter()
        .map(|g| json!({"id": g.id, "name": g.name, "clip": g.clip, "nodes": g.nodes.len(), "edges": g.edges.len()}))
        .collect();
    Ok(json!({"graphs": items}))
}

/// The clip a graph is bound to: any id, because the clip may sit in any sequence; `null` unbinds.
fn clip_p(cmd: &str, p: &Value) -> Result<Option<Option<u64>>> {
    match p.get("clip") {
        None => Ok(None),
        Some(Value::Null) => Ok(Some(None)),
        Some(v) => Ok(Some(Some(v.as_u64().ok_or_else(|| bad(cmd, "`clip` must be a clip id or null"))?))),
    }
}

fn graph_add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "vfx.graph.add";
    if s.project.vfx_graphs.items.len() >= MAX_GRAPHS {
        return Err(bad(C, format!("a project holds at most {MAX_GRAPHS} VFX graphs")));
    }
    let name = match str_p(p, "name") {
        Some(n) => text(C, "name", n, false)?,
        None => "VFX Graph".to_string(),
    };
    let clip = clip_p(C, p)?.flatten();
    let id = s.edit("Add VFX Graph", |proj, _| {
        let id = proj.alloc_id();
        proj.vfx_graphs.items.push(VfxGraph { id, name, clip, nodes: Vec::new(), edges: Vec::new() });
        Ok(id)
    })?;
    Ok(json!({"graph": id}))
}

fn graph_set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "vfx.graph.set";
    let id = graph(s, C, p)?.id;
    let name = str_p(p, "name").map(|n| text(C, "name", n, false)).transpose()?;
    let clip = clip_p(C, p)?;
    s.edit("Set VFX Graph", |proj, _| {
        if let Some(g) = proj.vfx_graphs.get_mut(id) {
            if let Some(n) = name {
                g.name = n;
            }
            if let Some(c) = clip {
                g.clip = c;
            }
        }
        Ok(())
    })?;
    Ok(json!({"graph": id}))
}

fn graph_remove(s: &mut Session, p: &Value) -> Result<Value> {
    let id = graph(s, "vfx.graph.remove", p)?.id;
    s.edit("Remove VFX Graph", |proj, _| {
        proj.vfx_graphs.items.retain(|g| g.id != id);
        Ok(())
    })?;
    Ok(json!({"graph": id}))
}

fn node_add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "vfx.node.add";
    let g = graph(s, C, p)?;
    if g.nodes.len() >= MAX_NODES {
        return Err(bad(C, format!("a graph holds at most {MAX_NODES} nodes")));
    }
    let gid = g.id;
    let kind = text(C, "kind", str_p(p, "kind").ok_or_else(|| bad(C, "need `kind`"))?, false)?;
    let params = params_p(C, p)?.unwrap_or_default();
    let pos = pos_p(C, p)?.unwrap_or([0.0; 2]);
    let id = s.edit("Add VFX Node", |proj, _| {
        let g = proj.vfx_graphs.get_mut(gid).ok_or_else(|| bad(C, "the graph is gone"))?;
        let id = g.next_node_id();
        g.nodes.push(VfxNode { id, kind, params: params.into_iter().collect(), pos });
        Ok(id)
    })?;
    Ok(json!({"graph": gid, "node": id}))
}

fn node_set(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "vfx.node.set";
    let g = graph(s, C, p)?;
    let (gid, nid) = (g.id, node_id(C, p, "node")?);
    if g.node(nid).is_none() {
        return Err(bad(C, format!("no node {nid}")));
    }
    let params = params_p(C, p)?;
    let pos = pos_p(C, p)?;
    s.edit("Set VFX Node", |proj, _| {
        if let Some(n) = proj.vfx_graphs.get_mut(gid).and_then(|g| g.nodes.iter_mut().find(|n| n.id == nid)) {
            if let Some(ps) = params {
                // the given names are set; the others stay
                for (k, v) in ps {
                    n.params.insert(k, v);
                }
                if n.params.len() > MAX_PARAMS {
                    return Err(bad(C, format!("at most {MAX_PARAMS} parameters")));
                }
            }
            if let Some(p) = pos {
                n.pos = p;
            }
        }
        Ok(())
    })?;
    Ok(json!({"graph": gid, "node": nid}))
}

fn node_remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "vfx.node.remove";
    let g = graph(s, C, p)?;
    let (gid, nid) = (g.id, node_id(C, p, "node")?);
    if g.node(nid).is_none() {
        return Err(bad(C, format!("no node {nid}")));
    }
    s.edit("Remove VFX Node", |proj, _| {
        if let Some(g) = proj.vfx_graphs.get_mut(gid) {
            g.nodes.retain(|n| n.id != nid);
            g.edges.retain(|e| e.from != nid && e.to != nid);
        }
        Ok(())
    })?;
    Ok(json!({"graph": gid, "node": nid}))
}

fn edge_of(cmd: &str, p: &Value) -> Result<VfxEdge> {
    Ok(VfxEdge {
        from: node_id(cmd, p, "from")?,
        from_port: port(cmd, p, "fromPort", "out")?,
        to: node_id(cmd, p, "to")?,
        to_port: port(cmd, p, "toPort", "in")?,
    })
}

fn edge_add(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "vfx.edge.add";
    let g = graph(s, C, p)?;
    let e = edge_of(C, p)?;
    if g.node(e.from).is_none() || g.node(e.to).is_none() {
        return Err(bad(C, "both ends must be nodes of the graph"));
    }
    if g.edges.len() >= MAX_EDGES {
        return Err(bad(C, format!("a graph holds at most {MAX_EDGES} edges")));
    }
    if g.edges.contains(&e) {
        return Err(bad(C, "that edge exists already"));
    }
    if g.would_cycle(e.from, e.to) {
        return Err(bad(C, "the edge would close a cycle"));
    }
    let gid = g.id;
    s.edit("Add VFX Edge", |proj, _| {
        if let Some(g) = proj.vfx_graphs.get_mut(gid) {
            g.edges.push(e);
        }
        Ok(())
    })?;
    Ok(json!({"graph": gid}))
}

fn edge_remove(s: &mut Session, p: &Value) -> Result<Value> {
    const C: &str = "vfx.edge.remove";
    let g = graph(s, C, p)?;
    let e = edge_of(C, p)?;
    if !g.edges.contains(&e) {
        return Err(bad(C, "no such edge"));
    }
    let gid = g.id;
    s.edit("Remove VFX Edge", |proj, _| {
        if let Some(g) = proj.vfx_graphs.get_mut(gid) {
            g.edges.retain(|x| *x != e);
        }
        Ok(())
    })?;
    Ok(json!({"graph": gid}))
}
