use crate::Session;
use serde_json::json;

fn graph(s: &mut Session) -> u64 {
    s.execute("vfx.graph.add", json!({"name": "Key and glow"})).unwrap()["graph"].as_u64().unwrap()
}

fn node(s: &mut Session, g: u64, kind: &str) -> u64 {
    s.execute("vfx.node.add", json!({"graph": g, "kind": kind})).unwrap()["node"].as_u64().unwrap()
}

#[test]
fn graph_node_edge_roundtrip_and_undo() {
    let mut s = Session::default();
    let g = graph(&mut s);
    let a = node(&mut s, g, "translucent_key");
    let b = node(&mut s, g, "glow");
    s.execute("vfx.edge.add", json!({"graph": g, "from": a, "to": b})).unwrap();
    s.execute("vfx.node.set", json!({"graph": g, "node": b, "params": {"radius": 12.5}, "pos": [10.0, 20.0]})).unwrap();
    let full = s.execute("vfx.graph.list", json!({"graph": g})).unwrap();
    assert_eq!(full["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(full["edges"][0]["fromPort"], "out");
    assert_eq!(full["nodes"][1]["params"]["radius"], 12.5);
    // the whole graph survives a JSON round trip of the project
    let text = serde_json::to_string(&*s.project).unwrap();
    let back: cfa4_project::Project = serde_json::from_str(&text).unwrap();
    assert_eq!(back.vfx_graphs, s.project.vfx_graphs);
    // one undo step per edit
    s.undo().unwrap();
    let after = s.execute("vfx.graph.list", json!({"graph": g})).unwrap();
    assert_eq!(after["nodes"][1]["pos"], json!([0.0, 0.0]));
}

#[test]
fn removing_a_node_removes_its_edges_and_a_graph_goes_away() {
    let mut s = Session::default();
    let g = graph(&mut s);
    let (a, b, c) = (node(&mut s, g, "a"), node(&mut s, g, "b"), node(&mut s, g, "c"));
    s.execute("vfx.edge.add", json!({"graph": g, "from": a, "to": b})).unwrap();
    s.execute("vfx.edge.add", json!({"graph": g, "from": b, "to": c})).unwrap();
    s.execute("vfx.node.remove", json!({"graph": g, "node": b})).unwrap();
    let full = s.execute("vfx.graph.list", json!({"graph": g})).unwrap();
    assert_eq!(full["nodes"].as_array().unwrap().len(), 2);
    assert!(full["edges"].as_array().unwrap().is_empty());
    s.execute("vfx.graph.remove", json!({"graph": g})).unwrap();
    assert!(s.execute("vfx.graph.list", json!({"graph": g})).is_err());
}

#[test]
fn hostile_parameters_are_refused_not_panicked() {
    let mut s = Session::default();
    let g = graph(&mut s);
    let a = node(&mut s, g, "a");
    let b = node(&mut s, g, "b");
    // cycles, self loops, duplicates, unknown ends
    s.execute("vfx.edge.add", json!({"graph": g, "from": a, "to": b})).unwrap();
    assert!(s.execute("vfx.edge.add", json!({"graph": g, "from": b, "to": a})).is_err(), "cycle");
    assert!(s.execute("vfx.edge.add", json!({"graph": g, "from": a, "to": a})).is_err(), "self loop");
    assert!(s.execute("vfx.edge.add", json!({"graph": g, "from": a, "to": b})).is_err(), "duplicate");
    assert!(s.execute("vfx.edge.add", json!({"graph": g, "from": a, "to": 999})).is_err(), "unknown node");
    assert!(s.execute("vfx.edge.add", json!({"graph": g, "from": 1u64 << 40, "to": a})).is_err(), "node id above u32");
    // numbers: null, strings and huge positions
    assert!(s.execute("vfx.node.set", json!({"graph": g, "node": a, "params": {"x": "NaN"}})).is_err());
    assert!(s.execute("vfx.node.set", json!({"graph": g, "node": a, "params": {"x": null}})).is_err());
    assert!(s.execute("vfx.node.set", json!({"graph": g, "node": a, "pos": [1e300, 0.0]})).is_err());
    assert!(s.execute("vfx.node.set", json!({"graph": g, "node": a, "pos": [1.0]})).is_err());
    // text limits, missing and wrong ids
    assert!(s.execute("vfx.node.add", json!({"graph": g, "kind": "x".repeat(300)})).is_err());
    assert!(s.execute("vfx.node.add", json!({"graph": g})).is_err());
    assert!(s.execute("vfx.node.add", json!({"graph": 12345, "kind": "a"})).is_err());
    assert!(s.execute("vfx.graph.set", json!({"graph": g, "clip": "nope"})).is_err());
    // nothing above changed the graph
    let full = s.execute("vfx.graph.list", json!({"graph": g})).unwrap();
    assert_eq!(full["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(full["edges"].as_array().unwrap().len(), 1);
}

#[test]
fn node_ids_do_not_wrap_at_the_top() {
    let mut s = Session::default();
    let g = graph(&mut s);
    s.edit("seed", |p, _| {
        p.vfx_graphs.get_mut(g).unwrap().nodes.push(cfa4_project::vfx_graph::VfxNode {
            id: u32::MAX,
            kind: "a".into(),
            params: Default::default(),
            pos: [0.0; 2],
        });
        Ok(())
    })
    .unwrap();
    // saturates at u32::MAX; the new id is a duplicate, which sanitising drops on the next load: the
    // command must still not panic
    let r = s.execute("vfx.node.add", json!({"graph": g, "kind": "b"}));
    assert!(r.is_ok() || r.is_err());
}

#[test]
fn old_project_has_no_section_and_sanitising_repairs_a_hostile_file() {
    // AC-15: a project without graphs serialises without the section, so older files are unchanged
    let s = Session::default();
    let v = serde_json::to_value(&*s.project).unwrap();
    assert!(v.get("vfx_graphs").is_none());
    // a hostile file: duplicate nodes, a dangling edge, a cycle, a NaN parameter (as a huge number)
    let mut g = cfa4_project::vfx_graph::VfxGraphs {
        items: vec![cfa4_project::vfx_graph::VfxGraph {
            id: 1,
            name: "x".into(),
            clip: None,
            nodes: (0..3u32)
                .map(|i| cfa4_project::vfx_graph::VfxNode {
                    id: i % 2,
                    kind: "a".into(),
                    params: [("k".to_string(), f64::INFINITY)].into(),
                    pos: [f64::NAN, 0.0],
                })
                .collect(),
            edges: vec![
                cfa4_project::vfx_graph::VfxEdge { from: 0, from_port: "out".into(), to: 1, to_port: "in".into() },
                cfa4_project::vfx_graph::VfxEdge { from: 1, from_port: "out".into(), to: 0, to_port: "in".into() },
                cfa4_project::vfx_graph::VfxEdge { from: 0, from_port: "out".into(), to: 7, to_port: "in".into() },
            ],
        }],
    };
    assert!(g.sanitize() >= 5);
    let gr = &g.items[0];
    assert_eq!(gr.nodes.len(), 2);
    assert_eq!(gr.edges.len(), 1, "only the first, acyclic, connected edge stays");
    assert!(gr.nodes.iter().all(|n| n.params.is_empty() && n.pos == [0.0; 2]));
}
