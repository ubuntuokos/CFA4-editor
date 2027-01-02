//! Intelligent Creative Canvas object graph, impact preview, versioned save and undo (§3.4, AC-06, AC-07, AC-11).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::error::{CreativeError, Result};
use crate::hash::hash_text;
use crate::ids::{MAX_EDGES, MAX_OBJECTS, MAX_VERSIONS, check_id, check_text};
use crate::revision::{Edge, EdgeType, Node, NodeKind, ProjectGraph};

/// The thirteen canvas object kinds (§3.4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum CanvasObjectKind {
    Project,
    Script,
    Scene,
    Shot,
    StoryboardFrame,
    Character,
    Location,
    VisualReference,
    GeneratedImage,
    GeneratedVideo,
    AudioAsset,
    Skill,
    GenerationJob,
}

impl CanvasObjectKind {
    pub fn name(self) -> &'static str {
        match self {
            CanvasObjectKind::Project => "PROJECT",
            CanvasObjectKind::Script => "SCRIPT",
            CanvasObjectKind::Scene => "SCENE",
            CanvasObjectKind::Shot => "SHOT",
            CanvasObjectKind::StoryboardFrame => "STORYBOARD_FRAME",
            CanvasObjectKind::Character => "CHARACTER",
            CanvasObjectKind::Location => "LOCATION",
            CanvasObjectKind::VisualReference => "VISUAL_REFERENCE",
            CanvasObjectKind::GeneratedImage => "GENERATED_IMAGE",
            CanvasObjectKind::GeneratedVideo => "GENERATED_VIDEO",
            CanvasObjectKind::AudioAsset => "AUDIO_ASSET",
            CanvasObjectKind::Skill => "SKILL",
            CanvasObjectKind::GenerationJob => "GENERATION_JOB",
        }
    }
}

/// One stored version of an object. Earlier versions stay intact (non-destructive).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObjectVersion {
    pub version: u32,
    pub payload: String,
    pub content_hash: String,
}

/// A canvas object with its version history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasObject {
    pub id: String,
    pub kind: CanvasObjectKind,
    pub current: u32,
    pub versions: Vec<ObjectVersion>,
}

impl CanvasObject {
    pub fn current_version(&self) -> Result<&ObjectVersion> {
        self.versions.iter().find(|v| v.version == self.current).ok_or_else(|| CreativeError::new("CREATIVE_CANVAS_VERSION", "current version is missing"))
    }
}

/// Directed edge: `from` is used by `to` (a change to `from` may affect `to`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasEdge {
    pub from: String,
    pub to: String,
}

/// Durable canvas snapshot: objects, edges and the undo stack. Versions stay intact.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasSnapshot {
    pub objects: Vec<CanvasObject>,
    pub edges: Vec<CanvasEdge>,
    pub undo: Vec<CanvasUndo>,
}

/// One undo record: restore `object_id` to `previous_version`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CanvasUndo {
    pub object_id: String,
    pub previous_version: u32,
}

/// Preview of a targeted change. The rest of the project is not rewritten (AC-07).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactPreview {
    pub target_id: String,
    pub affected: Vec<String>,
    pub plan: String,
}

#[derive(Clone, Debug)]
struct UndoEntry {
    object_id: String,
    previous_version: u32,
}

/// Project object graph with targeted edits, impact analysis, versioning and undo.
#[derive(Clone, Debug, Default)]
pub struct Canvas {
    objects: BTreeMap<String, CanvasObject>,
    edges: Vec<CanvasEdge>,
    undo: Vec<UndoEntry>,
}

impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn objects(&self) -> impl Iterator<Item = &CanvasObject> {
        self.objects.values()
    }

    pub fn edges(&self) -> &[CanvasEdge] {
        &self.edges
    }

    /// Serialises the graph for persistence and the Qt canvas panel.
    pub fn snapshot(&self) -> CanvasSnapshot {
        CanvasSnapshot {
            objects: self.objects.values().cloned().collect(),
            edges: self.edges.clone(),
            undo: self.undo.iter().map(|e| CanvasUndo { object_id: e.object_id.clone(), previous_version: e.previous_version }).collect(),
        }
    }

    /// Rebuilds a canvas from a snapshot. Hostile input is rejected (R2.4).
    pub fn restore(snapshot: CanvasSnapshot) -> Result<Self> {
        if snapshot.objects.len() > MAX_OBJECTS {
            return Err(CreativeError::new("CREATIVE_CANVAS_LIMIT", "too many objects"));
        }
        if snapshot.edges.len() > MAX_EDGES {
            return Err(CreativeError::new("CREATIVE_CANVAS_LIMIT", "too many edges"));
        }
        let mut canvas = Self::new();
        for obj in snapshot.objects {
            check_id(&obj.id)?;
            if obj.versions.is_empty() || obj.versions.len() > MAX_VERSIONS {
                return Err(CreativeError::new("CREATIVE_CANVAS_VERSION", "object version list is empty or too long"));
            }
            if !obj.versions.iter().any(|v| v.version == obj.current) {
                return Err(CreativeError::new("CREATIVE_CANVAS_VERSION", "current version is missing"));
            }
            if canvas.objects.contains_key(&obj.id) {
                return Err(CreativeError::new("CREATIVE_CANVAS_DUP", format!("object '{}' already exists", obj.id)));
            }
            canvas.objects.insert(obj.id.clone(), obj);
        }
        for edge in snapshot.edges {
            canvas.link(&edge.from, &edge.to)?;
        }
        for entry in snapshot.undo {
            if !canvas.objects.contains_key(&entry.object_id) {
                return Err(CreativeError::new("CREATIVE_CANVAS_MISSING", "undo target vanished"));
            }
            canvas.undo.push(UndoEntry { object_id: entry.object_id, previous_version: entry.previous_version });
        }
        Ok(canvas)
    }

    pub fn get(&self, id: &str) -> Result<&CanvasObject> {
        self.objects.get(id).ok_or_else(|| CreativeError::new("CREATIVE_CANVAS_MISSING", format!("no object '{id}'")))
    }

    pub fn insert(&mut self, id: &str, kind: CanvasObjectKind, payload: &str) -> Result<()> {
        check_id(id)?;
        check_text("payload", payload)?;
        if self.objects.len() >= MAX_OBJECTS {
            return Err(CreativeError::new("CREATIVE_CANVAS_LIMIT", "too many objects"));
        }
        if self.objects.contains_key(id) {
            return Err(CreativeError::new("CREATIVE_CANVAS_DUP", format!("object '{id}' already exists")));
        }
        let hash = hash_text(payload);
        self.objects.insert(
            id.to_string(),
            CanvasObject {
                id: id.to_string(),
                kind,
                current: 1,
                versions: vec![ObjectVersion { version: 1, payload: payload.to_string(), content_hash: hash }],
            },
        );
        Ok(())
    }

    pub fn link(&mut self, from: &str, to: &str) -> Result<()> {
        if self.edges.len() >= MAX_EDGES {
            return Err(CreativeError::new("CREATIVE_CANVAS_LIMIT", "too many edges"));
        }
        if !self.objects.contains_key(from) || !self.objects.contains_key(to) {
            return Err(CreativeError::new("CREATIVE_CANVAS_MISSING", "both ends of an edge must exist"));
        }
        if self.edges.iter().any(|e| e.from == from && e.to == to) {
            return Ok(());
        }
        self.edges.push(CanvasEdge { from: from.to_string(), to: to.to_string() });
        Ok(())
    }

    /// Dependents of `id`, without applying any change (AC-07).
    pub fn impact_preview(&self, id: &str, plan: &str) -> Result<ImpactPreview> {
        check_text("plan", plan)?;
        if !self.objects.contains_key(id) {
            return Err(CreativeError::new("CREATIVE_CANVAS_MISSING", format!("no object '{id}'")));
        }
        // one impact engine: the canvas is a project graph whose every edge invalidates (plan D0)
        let graph = ProjectGraph {
            nodes: self.objects.keys().map(|key| Node { id: key.clone(), kind: NodeKind::Asset, order: 0, locked: false, human_approved: false }).collect(),
            edges: self
                .edges
                .iter()
                .map(|e| Edge { from: e.from.clone(), to: e.to.clone(), edge_type: EdgeType::DependsOn, invalidate_on_revision: true })
                .collect(),
            documents: Vec::new(),
        };
        let affected = graph.plan_revision(&[id])?.affected.into_iter().filter(|a| a != id).collect();
        Ok(ImpactPreview { target_id: id.to_string(), affected, plan: plan.to_string() })
    }

    /// Targeted update of one object: new version, original hash kept (AC-06, AC-11). Dependents stay unchanged.
    pub fn apply_targeted(&mut self, id: &str, payload: &str) -> Result<u32> {
        check_text("payload", payload)?;
        let obj = self.objects.get_mut(id).ok_or_else(|| CreativeError::new("CREATIVE_CANVAS_MISSING", format!("no object '{id}'")))?;
        if obj.versions.len() >= MAX_VERSIONS {
            return Err(CreativeError::new("CREATIVE_CANVAS_LIMIT", "too many versions"));
        }
        let previous = obj.current;
        let next = previous.checked_add(1).ok_or_else(|| CreativeError::new("CREATIVE_REVISION", "version overflow"))?;
        obj.versions.push(ObjectVersion { version: next, payload: payload.to_string(), content_hash: hash_text(payload) });
        obj.current = next;
        self.undo.push(UndoEntry { object_id: id.to_string(), previous_version: previous });
        Ok(next)
    }

    /// Selects a stored version without deleting later ones (non-destructive version picker).
    pub fn restore_version(&mut self, id: &str, version: u32) -> Result<()> {
        let obj = self.objects.get_mut(id).ok_or_else(|| CreativeError::new("CREATIVE_CANVAS_MISSING", format!("no object '{id}'")))?;
        if !obj.versions.iter().any(|v| v.version == version) {
            return Err(CreativeError::new("CREATIVE_CANVAS_VERSION", format!("no version {version} of '{id}'")));
        }
        let previous = obj.current;
        obj.current = version;
        self.undo.push(UndoEntry { object_id: id.to_string(), previous_version: previous });
        Ok(())
    }

    /// Restores the previous version of the last targeted edit (AC-07).
    pub fn undo(&mut self) -> Result<String> {
        let Some(entry) = self.undo.pop() else {
            return Err(CreativeError::new("CREATIVE_UNDO_EMPTY", "nothing to undo"));
        };
        let obj = self.objects.get_mut(&entry.object_id).ok_or_else(|| CreativeError::new("CREATIVE_CANVAS_MISSING", "undo target vanished"))?;
        if !obj.versions.iter().any(|v| v.version == entry.previous_version) {
            return Err(CreativeError::new("CREATIVE_CANVAS_VERSION", "previous version is missing"));
        }
        obj.current = entry.previous_version;
        Ok(entry.object_id)
    }

    /// Hash of a specific stored version (used to prove the original source is unchanged).
    pub fn version_hash(&self, id: &str, version: u32) -> Result<&str> {
        let obj = self.get(id)?;
        obj.versions
            .iter()
            .find(|v| v.version == version)
            .map(|v| v.content_hash.as_str())
            .ok_or_else(|| CreativeError::new("CREATIVE_CANVAS_VERSION", format!("no version {version} of '{id}'")))
    }
}
