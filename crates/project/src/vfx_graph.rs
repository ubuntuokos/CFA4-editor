//! VFX node graphs of a project (plan CFA4-VFX-001, VFX-2; schema v23).
//!
//! A `VfxGraph` is *editing data only* (X-1): nodes name an effect or catalogue entry and carry
//! numbers, edges connect ports. It has no evaluator; compiling and running a graph belongs to the
//! render plan's F3. A project with no graph has no `vfx_graphs` section at all: the field is
//! skipped when empty, so an older project opens, renders and saves unchanged (AC-15).
//!
//! Everything read from a project file is hostile: [`VfxGraphs::sanitize`] drops what exceeds the
//! limits or does not hold together (dangling or duplicate edges, cycles) instead of refusing the
//! project.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

/// Most graphs one project may hold.
pub const MAX_GRAPHS: usize = 1_000;
/// Most nodes in one graph.
pub const MAX_NODES: usize = 4_096;
/// Most edges in one graph.
pub const MAX_EDGES: usize = 16_384;
/// Longest name, kind, port or parameter name in bytes.
pub const MAX_TEXT: usize = 256;
/// Most parameter values on one node.
pub const MAX_PARAMS: usize = 256;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxNode {
    /// Unique inside its graph.
    pub id: u32,
    /// The effect or catalogue entry this node stands for (an effect id, such as `glow`).
    pub kind: String,
    /// Parameter name → value (finite numbers only).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f64>,
    /// Position in the node editor (pixels); never read by the renderer.
    #[serde(default)]
    pub pos: [f64; 2],
}

/// `from` node's output port → `to` node's input port.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct VfxEdge {
    pub from: u32,
    pub from_port: String,
    pub to: u32,
    pub to_port: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VfxGraph {
    pub id: u64,
    pub name: String,
    /// The clip this graph is bound to, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<u64>,
    #[serde(default)]
    pub nodes: Vec<VfxNode>,
    #[serde(default)]
    pub edges: Vec<VfxEdge>,
}

impl VfxGraph {
    pub fn node(&self, id: u32) -> Option<&VfxNode> {
        self.nodes.iter().find(|n| n.id == id)
    }

    /// The smallest node id above every id in use (saturating, so a hostile `u32::MAX` cannot wrap).
    pub fn next_node_id(&self) -> u32 {
        self.nodes.iter().map(|n| n.id).max().map_or(1, |m| m.saturating_add(1))
    }

    /// Whether `from` can reach `to` along the edges (bounded: every node is visited once).
    pub fn reaches(&self, from: u32, to: u32) -> bool {
        let mut seen = BTreeSet::new();
        let mut stack = vec![from];
        while let Some(n) = stack.pop() {
            if n == to {
                return true;
            }
            if !seen.insert(n) {
                continue;
            }
            stack.extend(self.edges.iter().filter(|e| e.from == n).map(|e| e.to));
        }
        false
    }

    /// Whether adding `from → to` would close a cycle (or connect a node to itself).
    pub fn would_cycle(&self, from: u32, to: u32) -> bool {
        from == to || self.reaches(to, from)
    }

    /// Drop what exceeds the limits or does not hold together. Returns how many things were dropped.
    pub fn sanitize(&mut self) -> usize {
        let mut dropped = 0;
        dropped += clip_text(&mut self.name);
        if self.nodes.len() > MAX_NODES {
            dropped += self.nodes.len() - MAX_NODES;
            self.nodes.truncate(MAX_NODES);
        }
        let mut ids = BTreeSet::new();
        let before = self.nodes.len();
        self.nodes.retain(|n| ids.insert(n.id));
        dropped += before - self.nodes.len();
        for n in &mut self.nodes {
            dropped += clip_text(&mut n.kind);
            let count = n.params.len();
            n.params.retain(|k, v| k.len() <= MAX_TEXT && v.is_finite());
            while n.params.len() > MAX_PARAMS {
                let last = n.params.keys().next_back().cloned();
                if let Some(k) = last {
                    n.params.remove(&k);
                }
            }
            dropped += count - n.params.len();
            if !n.pos.iter().all(|x| x.is_finite()) {
                n.pos = [0.0; 2];
                dropped += 1;
            }
        }
        // edges: known ends, bounded names, no duplicates, no cycle (kept in file order)
        let edges = std::mem::take(&mut self.edges);
        let total = edges.len();
        let mut seen = BTreeSet::new();
        for e in edges.into_iter().take(MAX_EDGES) {
            let ok = ids.contains(&e.from)
                && ids.contains(&e.to)
                && e.from_port.len() <= MAX_TEXT
                && e.to_port.len() <= MAX_TEXT
                && !self.would_cycle(e.from, e.to)
                && seen.insert(e.clone());
            if ok {
                self.edges.push(e);
            }
        }
        dropped += total - self.edges.len();
        dropped
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct VfxGraphs {
    #[serde(default)]
    pub items: Vec<VfxGraph>,
}

impl VfxGraphs {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, id: u64) -> Option<&VfxGraph> {
        self.items.iter().find(|g| g.id == id)
    }

    pub fn get_mut(&mut self, id: u64) -> Option<&mut VfxGraph> {
        self.items.iter_mut().find(|g| g.id == id)
    }

    /// Drop what exceeds the limits (called after a project is read). Returns how many things were dropped.
    pub fn sanitize(&mut self) -> usize {
        let mut dropped = 0;
        if self.items.len() > MAX_GRAPHS {
            dropped += self.items.len() - MAX_GRAPHS;
            self.items.truncate(MAX_GRAPHS);
        }
        let mut ids = BTreeSet::new();
        let before = self.items.len();
        self.items.retain(|g| ids.insert(g.id));
        dropped += before - self.items.len();
        self.items.iter_mut().for_each(|g| dropped += g.sanitize());
        dropped
    }
}

/// Cut a text to [`MAX_TEXT`] bytes on a character boundary; 1 when it was cut.
fn clip_text(s: &mut String) -> usize {
    if s.len() <= MAX_TEXT {
        return 0;
    }
    let mut end = MAX_TEXT;
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    1
}
