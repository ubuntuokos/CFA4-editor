// SPDX-License-Identifier: GPL-3.0-or-later
// Rust port of FA3 `src/fa3_creative_project_workflow.py` (ubuntuokos/Final-Architecture-v3.0,
// commit 2ea4839a35dd05259e86b5a51572e78f7c6e53b0, Apache-2.0, Copyright István Horváth).
//! Scoped revision: which parts of a creative project a change touches (dependency edges), which of
//! them need a human's approval, which documents a task may see (scope), and the shot order.
//!
//! It only plans: nothing here runs a model, writes a file or changes a timeline.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use serde::{Deserialize, Serialize};

use crate::error::{CreativeError, Result};
use crate::ids::{MAX_EDGES, MAX_OBJECTS, check_id};

/// Most scope entries of one document.
pub const MAX_SCOPE: usize = 10_000;
/// The scope entry that means the whole project.
pub const WHOLE_PROJECT: &str = "*";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum NodeKind {
    ProjectSpec,
    StoryDocument,
    Screenplay,
    Shot,
    StoryboardCard,
    Character,
    Environment,
    Asset,
    Audio,
    Caption,
    TimelineSegment,
    ReviewNote,
    Approval,
    Delivery,
}

/// The same names as the `edge_type` values of the `story.edge` table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum EdgeType {
    DependsOn,
    DerivedFrom,
    BindsMedia,
    ContinuesFrom,
    ProvidesContext,
    EditSource,
    RevisionImpacts,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Node {
    pub id: String,
    pub kind: NodeKind,
    /// Position among the shots.
    #[serde(default)]
    pub order: i64,
    #[serde(default)]
    pub locked: bool,
    #[serde(default)]
    pub human_approved: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Edge {
    pub from: String,
    pub to: String,
    pub edge_type: EdgeType,
    /// Whether a change of `from` makes `to` stale. No default: it is always said.
    pub invalidate_on_revision: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum DocumentOrigin {
    User,
    Ai,
    ImportedReference,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopedDocument {
    pub id: String,
    pub origin: DocumentOrigin,
    pub editable: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub provenance_ref: Option<String>,
    /// Node ids the document is about, or [`WHOLE_PROJECT`].
    #[serde(default)]
    pub scope: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectGraph {
    #[serde(default)]
    pub nodes: Vec<Node>,
    #[serde(default)]
    pub edges: Vec<Edge>,
    #[serde(default)]
    pub documents: Vec<ScopedDocument>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RevisionPlan {
    pub changed: BTreeSet<String>,
    /// The changed nodes and everything an invalidating edge reaches from them.
    pub affected: BTreeSet<String>,
    pub preserved: BTreeSet<String>,
    /// Affected assets, audio and captions.
    pub regenerate_candidates: BTreeSet<String>,
    /// Affected nodes that are locked or approved: a human decides before they change.
    pub approval_boundary: BTreeSet<String>,
}

impl RevisionPlan {
    pub fn approval_required(&self) -> bool {
        !self.approval_boundary.is_empty()
    }
}

fn bad(code: &'static str, message: impl Into<String>) -> CreativeError {
    CreativeError::new(code, message)
}

impl ProjectGraph {
    /// Unique ids, known edge ends and scopes, and the origin rules of documents.
    pub fn validate(&self) -> Result<()> {
        self.index().map(|_| ())
    }

    fn index(&self) -> Result<BTreeMap<&str, &Node>> {
        if self.nodes.len() > MAX_OBJECTS || self.documents.len() > MAX_OBJECTS || self.edges.len() > MAX_EDGES {
            return Err(bad("CREATIVE_LIMIT", "the project graph is too large"));
        }
        let mut nodes = BTreeMap::new();
        for node in &self.nodes {
            check_id(&node.id)?;
            if nodes.insert(node.id.as_str(), node).is_some() {
                return Err(bad("CREATIVE_DUPLICATE", format!("duplicate node id: {}", node.id)));
            }
        }
        if self.edges.iter().any(|e| !nodes.contains_key(e.from.as_str()) || !nodes.contains_key(e.to.as_str())) {
            return Err(bad("CREATIVE_NODE", "an edge references an unknown node"));
        }
        for doc in &self.documents {
            check_id(&doc.id)?;
            if doc.origin == DocumentOrigin::Ai && doc.provenance_ref.as_deref().is_none_or(str::is_empty) {
                return Err(bad("CREATIVE_PROVENANCE", "an AI document needs a provenance reference"));
            }
            if doc.origin == DocumentOrigin::ImportedReference && doc.editable {
                return Err(bad("CREATIVE_READ_ONLY", "imported references are read-only"));
            }
            if doc.scope.len() > MAX_SCOPE {
                return Err(bad("CREATIVE_LIMIT", "a document scope is too large"));
            }
            if doc.scope.iter().any(|s| s != WHOLE_PROJECT && !nodes.contains_key(s.as_str())) {
                return Err(bad("CREATIVE_NODE", format!("the scope of {} references an unknown node", doc.id)));
            }
        }
        Ok(nodes)
    }

    /// What changing the nodes in `changed` affects.
    pub fn plan_revision(&self, changed: &[&str]) -> Result<RevisionPlan> {
        let nodes = self.index()?;
        if changed.is_empty() || changed.iter().any(|id| !nodes.contains_key(id)) {
            return Err(bad("CREATIVE_NODE", "the changed nodes must be known nodes"));
        }
        let mut next: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for edge in self.edges.iter().filter(|e| e.invalidate_on_revision) {
            next.entry(&edge.from).or_default().push(&edge.to);
        }
        let changed: BTreeSet<String> = changed.iter().map(|&id| id.to_owned()).collect();
        let mut affected = changed.clone();
        let mut queue: VecDeque<String> = changed.iter().cloned().collect();
        // every node enters the queue once, so cycles end
        while let Some(id) = queue.pop_front() {
            for &child in next.get(id.as_str()).map(Vec::as_slice).unwrap_or_default() {
                if affected.insert(child.to_owned()) {
                    queue.push_back(child.to_owned());
                }
            }
        }
        let mut preserved = BTreeSet::new();
        let mut regenerate_candidates = BTreeSet::new();
        let mut approval_boundary = BTreeSet::new();
        for (&id, node) in &nodes {
            if !affected.contains(id) {
                preserved.insert(id.to_owned());
                continue;
            }
            if node.locked || node.human_approved {
                approval_boundary.insert(id.to_owned());
            }
            if matches!(node.kind, NodeKind::Asset | NodeKind::Audio | NodeKind::Caption) {
                regenerate_candidates.insert(id.to_owned());
            }
        }
        Ok(RevisionPlan { changed, affected, preserved, regenerate_candidates, approval_boundary })
    }

    /// The documents a task on `plan` may see: those about the whole project or an affected node.
    pub fn context_slice<'a>(&'a self, plan: &RevisionPlan) -> Result<Vec<&'a ScopedDocument>> {
        self.validate()?;
        let about = |s: &String| s == WHOLE_PROJECT || plan.affected.contains(s);
        Ok(self.documents.iter().filter(|d| d.scope.iter().any(about)).collect())
    }

    /// Shot ids in timeline order (`order`, then id).
    pub fn ordered_shots(&self) -> Result<Vec<&str>> {
        let nodes = self.index()?;
        let mut shots: Vec<(i64, &str)> = nodes.values().filter(|n| n.kind == NodeKind::Shot).map(|n| (n.order, n.id.as_str())).collect();
        shots.sort_unstable();
        Ok(shots.into_iter().map(|(_, id)| id).collect())
    }
}
