//! Render graph (F3-1 of CFA4-RENDER-INTEGRATION-PLAN-001): the timeline compiled into a validated
//! DAG with a content hash on every node.
//!
//! The graph describes *what feeds what* for the video of one sequence: sources → clips →
//! tracks (bottom to top) → the sequence, with nested sequences as sub-graphs shared by id. Every
//! node carries a [`GraphHash`] over its own pixel-relevant parameters and the hashes of its inputs,
//! so an edit changes exactly the nodes that depend on it ([`RenderGraph::changed_since`]). The
//! hash is the render graph hash of architecture rule A10; the F3 cache and resume checkpoints
//! are keyed on it.
//!
//! This module is not connected to the renderer yet: the existing CPU reference
//! ([`crate::render_sequence`], [`crate::plan`]) stays the only render path, so nothing here can
//! change a rendered frame. Audio tracks are out of scope for F3-1 (they get their own graph in
//! the audio slice, F3-4).
//!
//! Safety rule for the hashes: a hash may change when nothing visible changed (the cache then
//! misses and re-renders), but must never stay the same when a pixel changes. So the hash covers
//! everything of a node except a short list of keys known not to reach the picture; a field added
//! to the project model later is covered automatically.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use cfa4_project::{ClipId, ItemId, ItemKind, Project, Sequence, TrackItem};
use cfa4_time::{Tick, TimeRange};
use serde_json::Value;

/// Upper bound on the nodes of one graph (hostile or corrupt projects must not exhaust memory).
pub const MAX_NODES: usize = 65_536;
/// Upper bound on how deep nested sequences and subclips may follow each other.
pub const MAX_DEPTH: usize = 32;

/// Index of a node inside its [`RenderGraph`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct NodeId(pub u32);

/// A 256-bit content hash (BLAKE3).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct GraphHash(pub [u8; 32]);

impl GraphHash {
    /// The hash of arbitrary bytes under a domain label, for the settings hash of a checkpoint.
    pub fn of_bytes(domain: &[u8], bytes: &[u8]) -> GraphHash {
        let mut h = blake3::Hasher::new();
        h.update(domain);
        h.update(bytes);
        GraphHash(*h.finalize().as_bytes())
    }

    pub fn to_hex(&self) -> String {
        self.0.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The inverse of [`to_hex`](Self::to_hex): exactly 64 lower-case hex digits.
    pub fn from_hex(s: &str) -> Option<GraphHash> {
        let b = s.as_bytes();
        if b.len() != 64 {
            return None;
        }
        let digit = |c: u8| match c {
            b'0'..=b'9' => Some(c - b'0'),
            b'a'..=b'f' => Some(c - b'a' + 10),
            _ => None,
        };
        let mut out = [0u8; 32];
        for (i, pair) in b.chunks_exact(2).enumerate() {
            let hi = digit(*pair.first()?)?;
            let lo = digit(*pair.get(1)?)?;
            *out.get_mut(i)? = hi << 4 | lo;
        }
        Some(GraphHash(out))
    }
}

impl serde::Serialize for GraphHash {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_hex())
    }
}

impl<'de> serde::Deserialize<'de> for GraphHash {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        GraphHash::from_hex(&s).ok_or_else(|| serde::de::Error::custom("a graph hash is 64 lower-case hex digits"))
    }
}

impl fmt::Debug for GraphHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "GraphHash({})", self.to_hex())
    }
}

/// What a node stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NodeKind {
    /// A project item that produces pixels by itself (media, generator, adjustment layer, graphic)
    /// or a subclip of another source (its parent is the input).
    Source(ItemId),
    /// A clip on a video track: its source, effects, motion, opacity and blend.
    Clip { sequence: ItemId, track: usize, clip: ClipId },
    /// A video track of a sequence: its clips and transitions.
    Track { sequence: ItemId, track: usize },
    /// A sequence: its tracks bottom to top and its settings.
    Sequence(ItemId),
}

/// One node of the graph.
#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    /// The nodes this one reads, in compositing order (bottom first for a sequence).
    pub inputs: Vec<NodeId>,
    pub hash: GraphHash,
    /// Timeline span of a clip (`None` for every other kind).
    pub span: Option<TimeRange>,
    /// Whether the clip or track is switched on (always `true` for the other kinds).
    pub visible: bool,
}

/// Why a graph could not be built. Every case is a project problem the caller reports; none
/// panics.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphError {
    /// The sequence or item (or a nested one) does not exist.
    MissingItem(ItemId),
    /// A sequence or subclip reaches itself again.
    Cycle(ItemId),
    /// More than [`MAX_NODES`] nodes.
    TooLarge,
    /// Nesting deeper than [`MAX_DEPTH`].
    TooDeep,
    /// A node could not be turned into its hashable form.
    Serialize(String),
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GraphError::MissingItem(id) => write!(f, "item {} does not exist", id.0),
            GraphError::Cycle(id) => write!(f, "item {} contains itself", id.0),
            GraphError::TooLarge => write!(f, "render graph has more than {MAX_NODES} nodes"),
            GraphError::TooDeep => write!(f, "nesting is deeper than {MAX_DEPTH}"),
            GraphError::Serialize(e) => write!(f, "cannot hash a node: {e}"),
        }
    }
}

impl std::error::Error for GraphError {}

/// The compiled graph of one sequence. Nodes are stored inputs-first, so the order of
/// [`nodes`](Self::nodes) is a valid evaluation order and the root is last.
#[derive(Clone, Debug)]
pub struct RenderGraph {
    nodes: Vec<Node>,
    root: NodeId,
}

impl RenderGraph {
    /// Compile the video of sequence `seq_id`.
    pub fn build(project: &Project, seq_id: ItemId) -> Result<RenderGraph, GraphError> {
        Self::build_limited(project, seq_id, MAX_NODES, MAX_DEPTH)
    }

    /// [`build`](Self::build) with explicit bounds (the tests use small ones).
    pub fn build_limited(project: &Project, seq_id: ItemId, max_nodes: usize, max_depth: usize) -> Result<RenderGraph, GraphError> {
        let mut b = Builder { project, nodes: Vec::new(), sources: HashMap::new(), sequences: HashMap::new(), stack: Vec::new(), max_nodes, max_depth };
        let root = b.sequence(seq_id)?;
        Ok(RenderGraph { nodes: b.nodes, root })
    }

    pub fn nodes(&self) -> &[Node] {
        &self.nodes
    }

    pub fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.0 as usize)
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    /// The render graph hash: the hash of the root (the sequence).
    pub fn root_hash(&self) -> GraphHash {
        self.node(self.root).map_or(GraphHash([0; 32]), |n| n.hash)
    }

    /// The clip nodes of the root sequence that are enabled and visible at `t`, bottom track first
    /// (the temporal dependency of a frame: only these feed it).
    pub fn active_clips_at(&self, t: Tick) -> Vec<NodeId> {
        let Some(root) = self.node(self.root) else { return Vec::new() };
        let mut out = Vec::new();
        for &track in &root.inputs {
            let Some(tn) = self.node(track).filter(|n| n.visible) else { continue };
            for &clip in &tn.inputs {
                if self.node(clip).is_some_and(|n| n.visible && n.span.is_some_and(|s| s.contains(t))) {
                    out.push(clip);
                }
            }
        }
        out
    }

    /// The nodes of `self` whose hash does not occur in `old`: what has to be rendered again after
    /// the project changed from `old` to `self`. A node is listed when it or anything it reads
    /// changed; the root is listed whenever anything did.
    pub fn changed_since(&self, old: &RenderGraph) -> Vec<NodeId> {
        let known: HashSet<GraphHash> = old.nodes.iter().map(|n| n.hash).collect();
        self.nodes.iter().enumerate().filter(|(_, n)| !known.contains(&n.hash)).map(|(i, _)| NodeId(i as u32)).collect()
    }
}

struct Builder<'a> {
    project: &'a Project,
    nodes: Vec<Node>,
    sources: HashMap<ItemId, NodeId>,
    sequences: HashMap<ItemId, NodeId>,
    /// The sequences and subclips being built, to catch a cycle.
    stack: Vec<ItemId>,
    max_nodes: usize,
    max_depth: usize,
}

impl Builder<'_> {
    fn push(&mut self, kind: NodeKind, inputs: Vec<NodeId>, own: Value, span: Option<TimeRange>, visible: bool) -> Result<NodeId, GraphError> {
        if self.nodes.len() >= self.max_nodes {
            return Err(GraphError::TooLarge);
        }
        let mut h = blake3::Hasher::new();
        h.update(b"cfa4-render-graph-v1");
        h.update(&[tag(&kind)]);
        h.update(&canonical(&own)?);
        for i in &inputs {
            let Some(n) = self.nodes.get(i.0 as usize) else { return Err(GraphError::TooLarge) };
            h.update(&n.hash.0);
        }
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Node { kind, inputs, hash: GraphHash(*h.finalize().as_bytes()), span, visible });
        Ok(id)
    }

    fn enter(&mut self, id: ItemId) -> Result<(), GraphError> {
        if self.stack.contains(&id) {
            return Err(GraphError::Cycle(id));
        }
        if self.stack.len() >= self.max_depth {
            return Err(GraphError::TooDeep);
        }
        self.stack.push(id);
        Ok(())
    }

    fn sequence(&mut self, id: ItemId) -> Result<NodeId, GraphError> {
        if let Some(n) = self.sequences.get(&id) {
            // Shared nested sequence. A sequence still being built is not in the map yet, so a
            // cycle is caught below by `enter`.
            return Ok(*n);
        }
        let seq = self.project.sequence(id).ok_or(GraphError::MissingItem(id))?;
        self.enter(id)?;
        let mut tracks = Vec::new();
        for (ti, track) in seq.video_tracks.iter().enumerate() {
            let mut clips = Vec::new();
            let mut items: Vec<&TrackItem> = track.items.iter().map(|s| &**s).collect();
            items.sort_by_key(|i| (i.start, i.id.0));
            for item in items {
                clips.push(self.clip(id, ti, item)?);
            }
            let own = serde_json::json!({ "enabled": track.enabled, "transitions": to_value(&track.transitions)? });
            tracks.push(self.push(NodeKind::Track { sequence: id, track: ti }, clips, own, None, track.enabled)?);
        }
        let node = self.push(NodeKind::Sequence(id), tracks, sequence_own(seq)?, None, true)?;
        self.stack.pop();
        self.sequences.insert(id, node);
        Ok(node)
    }

    fn clip(&mut self, sequence: ItemId, track: usize, item: &TrackItem) -> Result<NodeId, GraphError> {
        let src = self.source(item.item)?;
        let mut own = to_value(item)?;
        if let Value::Object(m) = &mut own {
            // Keys that never reach the picture. The clip id stays out of the hash so the same
            // content under another id keeps its cache; it stays in the node kind.
            for k in ["id", "name", "label", "markers", "link", "group"] {
                m.remove(k);
            }
        }
        let span = Some(TimeRange::new(item.start, item.duration));
        self.push(NodeKind::Clip { sequence, track, clip: item.id }, vec![src], own, span, item.enabled)
    }

    fn source(&mut self, id: ItemId) -> Result<NodeId, GraphError> {
        if let Some(n) = self.sources.get(&id) {
            return Ok(*n);
        }
        let item = self.project.item(id).ok_or(GraphError::MissingItem(id))?;
        let node = match &item.kind {
            // A nested sequence is a sub-graph, shared by id.
            ItemKind::Sequence(_) => {
                let seq = self.sequence(id)?;
                return Ok(seq);
            }
            ItemKind::Subclip { parent, range, restrict_trims } => {
                self.enter(id)?;
                let parent = self.source(*parent)?;
                self.stack.pop();
                let own = serde_json::json!({ "range": to_value(range)?, "restrict_trims": restrict_trims });
                self.push(NodeKind::Source(id), vec![parent], own, None, true)?
            }
            kind => self.push(NodeKind::Source(id), Vec::new(), to_value(kind)?, None, true)?,
        };
        self.sources.insert(id, node);
        Ok(node)
    }
}

/// The hashable form of a sequence node: everything but the tracks (they are inputs) and the
/// audio-only and editing-only fields.
fn sequence_own(seq: &Sequence) -> Result<Value, GraphError> {
    let mut v = to_value(seq)?;
    if let Value::Object(m) = &mut v {
        for k in [
            "video_tracks",
            "audio_tracks",
            "submix_tracks",
            "markers",
            "mark_in",
            "mark_out",
            "work_area",
            "master_volume_db",
            "master_effects",
            "master_mixer",
            "vca_groups",
        ] {
            m.remove(k);
        }
    }
    Ok(v)
}

fn to_value<T: serde::Serialize>(v: &T) -> Result<Value, GraphError> {
    serde_json::to_value(v).map_err(|e| GraphError::Serialize(e.to_string()))
}

fn tag(kind: &NodeKind) -> u8 {
    match kind {
        NodeKind::Source(_) => 1,
        NodeKind::Clip { .. } => 2,
        NodeKind::Track { .. } => 3,
        NodeKind::Sequence(_) => 4,
    }
}

/// Deterministic bytes of a JSON value: object keys sorted, so the hash does not depend on the
/// order a map happens to iterate in.
fn canonical(v: &Value) -> Result<Vec<u8>, GraphError> {
    fn sorted(v: &Value) -> Value {
        match v {
            Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), sorted(v))).collect::<BTreeMap<_, _>>().into_iter().collect()),
            Value::Array(a) => Value::Array(a.iter().map(sorted).collect()),
            other => other.clone(),
        }
    }
    serde_json::to_vec(&sorted(v)).map_err(|e| GraphError::Serialize(e.to_string()))
}

#[cfg(test)]
#[path = "graph_tests.rs"]
mod tests;
