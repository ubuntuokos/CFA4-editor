//! The port of FA3 `tests/test_creative_project_workflow.py`, plus the edge cases of the port.

use cfa4_creative_workflow::revision::{DocumentOrigin, Edge, EdgeType, Node, NodeKind, ProjectGraph, ScopedDocument};

fn node(id: &str, kind: NodeKind, order: i64) -> Node {
    Node { id: id.into(), kind, order, locked: false, human_approved: false }
}

fn edge(from: &str, to: &str, edge_type: EdgeType, invalidate_on_revision: bool) -> Edge {
    Edge { from: from.into(), to: to.into(), edge_type, invalidate_on_revision }
}

fn doc(id: &str, origin: DocumentOrigin, scope: &str) -> ScopedDocument {
    ScopedDocument {
        id: id.into(),
        origin,
        editable: origin != DocumentOrigin::ImportedReference,
        provenance_ref: (origin == DocumentOrigin::Ai).then(|| "prov:ai:1".into()),
        scope: vec![scope.into()],
    }
}

fn sample() -> ProjectGraph {
    ProjectGraph {
        nodes: vec![
            node("spec", NodeKind::ProjectSpec, 0),
            node("shot-1", NodeKind::Shot, 1),
            node("asset-1", NodeKind::Asset, 0),
            node("timeline-1", NodeKind::TimelineSegment, 0),
            node("shot-2", NodeKind::Shot, 2),
            node("asset-2", NodeKind::Asset, 0),
        ],
        edges: vec![
            edge("shot-1", "asset-1", EdgeType::DerivedFrom, true),
            edge("asset-1", "timeline-1", EdgeType::EditSource, true),
            edge("shot-2", "asset-2", EdgeType::DerivedFrom, true),
            edge("spec", "shot-1", EdgeType::ProvidesContext, false),
        ],
        documents: vec![
            doc("user-spec", DocumentOrigin::User, "*"),
            doc("ai-notes", DocumentOrigin::Ai, "shot-1"),
            doc("ref", DocumentOrigin::ImportedReference, "shot-2"),
        ],
    }
}

fn ids(set: &std::collections::BTreeSet<String>) -> Vec<&str> {
    set.iter().map(String::as_str).collect()
}

#[test]
fn a_revision_stays_in_its_scope() {
    let graph = sample();
    graph.validate().expect("valid");
    let plan = graph.plan_revision(&["shot-1"]).expect("plan");
    assert_eq!(ids(&plan.affected), ["asset-1", "shot-1", "timeline-1"]);
    assert_eq!(ids(&plan.preserved), ["asset-2", "shot-2", "spec"]);
    assert_eq!(ids(&plan.regenerate_candidates), ["asset-1"]);
    assert!(!plan.approval_required());
    let seen: Vec<&str> = graph.context_slice(&plan).expect("slice").iter().map(|d| d.id.as_str()).collect();
    assert_eq!(seen, ["user-spec", "ai-notes"]);
    assert_eq!(graph.ordered_shots().expect("shots"), ["shot-1", "shot-2"]);
}

#[test]
fn an_approved_or_locked_node_needs_a_human() {
    let mut graph = sample();
    graph.nodes[2].human_approved = true;
    graph.nodes[3].locked = true;
    let plan = graph.plan_revision(&["shot-1"]).expect("plan");
    assert!(plan.approval_required());
    assert_eq!(ids(&plan.approval_boundary), ["asset-1", "timeline-1"]);
}

#[test]
fn a_cycle_ends_and_bad_input_fails_closed() {
    let mut graph = sample();
    graph.edges.push(edge("timeline-1", "shot-1", EdgeType::RevisionImpacts, true));
    assert_eq!(graph.plan_revision(&["shot-1"]).expect("plan").affected.len(), 3);
    for changed in [&[][..], &["missing"][..]] {
        assert_eq!(graph.plan_revision(changed).expect_err("unknown").code, "CREATIVE_NODE");
    }

    let code = |g: &ProjectGraph| g.validate().expect_err("invalid").code;
    let mut g = sample();
    g.documents[2].editable = true;
    assert_eq!(code(&g), "CREATIVE_READ_ONLY");
    let mut g = sample();
    g.documents[1].provenance_ref = Some(String::new());
    assert_eq!(code(&g), "CREATIVE_PROVENANCE");
    let mut g = sample();
    g.documents[0].scope = vec!["nowhere".into()];
    assert_eq!(code(&g), "CREATIVE_NODE");
    let mut g = sample();
    g.edges[0].to = "nowhere".into();
    assert_eq!(code(&g), "CREATIVE_NODE");
    let mut g = sample();
    g.nodes.push(node("spec", NodeKind::Asset, 0));
    assert_eq!(code(&g), "CREATIVE_DUPLICATE");
    // an edge must say whether it invalidates
    assert!(serde_json::from_str::<Edge>(r#"{"from":"a","to":"b","edge_type":"DEPENDS_ON"}"#).is_err());
}
