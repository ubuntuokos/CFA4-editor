use serde_json::json;

use super::{Doc, EdgeRef, Scope, StudioError};
use crate::testdb::setup;

#[tokio::test]
async fn a_screenplay_keeps_its_revisions_and_refuses_a_stale_save() {
    let Some((_db, store)) = setup().await else { return };
    store.migrate().await.expect("migrate");
    let story = store.story();
    let (h1, h2) = ("1".repeat(64), "2".repeat(64));
    let (one, two) = (json!({"n": 1}), json!({"n": 2}));
    let d1 = Doc { doc: &one, content_hash: &h1 };
    let d2 = Doc { doc: &two, content_hash: &h2 };
    let scope = Scope { story_id: "s1", project_id: None };

    story.create_screenplay(scope, "main", d1).await.expect("create");
    assert!(matches!(story.create_screenplay(scope, "main", d1).await, Err(StudioError::Exists(_))));
    assert_eq!(story.screenplays(None).await.expect("list").len(), 1);
    assert_eq!(story.save_revision(scope, "main", 1, d2).await.expect("save"), 2);
    assert!(matches!(story.save_revision(scope, "main", 1, d1).await, Err(StudioError::Conflict(_))));
    assert_eq!(story.revision(scope, "main", None).await.expect("head")["doc"], two);
    assert_eq!(story.revision(scope, "main", Some(1)).await.expect("first")["doc"], one);
    assert_eq!(story.revisions(scope, "main").await.expect("revisions").len(), 2);

    let unknown = "f".repeat(64);
    assert!(matches!(story.fork_branch(scope, "alt", "main", &unknown, d1).await, Err(StudioError::NotFound(_))));
    story.fork_branch(scope, "alt", "main", &h1, d1).await.expect("fork");
    assert!(matches!(story.fork_branch(scope, "alt", "main", &h1, d1).await, Err(StudioError::Exists(_))));
    assert_eq!(story.branches(scope).await.expect("branches").len(), 2);

    // another project does not see it
    let other = Scope { story_id: "s1", project_id: Some("p2") };
    assert!(matches!(story.revision(other, "main", None).await, Err(StudioError::NotFound(_))));
    assert!(matches!(story.save_revision(other, "main", 2, d1).await, Err(StudioError::NotFound(_))));
}

#[tokio::test]
async fn entities_are_versioned_and_edges_are_bound_to_their_story() {
    let Some((_db, store)) = setup().await else { return };
    store.migrate().await.expect("migrate");
    let story = store.story();
    let hash = "a".repeat(64);
    let doc = json!({"name": "Anna"});
    let d = Doc { doc: &doc, content_hash: &hash };
    let scope = Scope { story_id: "s1", project_id: None };
    story.create_screenplay(scope, "main", d).await.expect("create");

    assert_eq!(story.save_entity(scope, "c1", "CHARACTER", 0, d).await.expect("new"), 1);
    assert!(matches!(story.save_entity(scope, "c1", "CHARACTER", 0, d).await, Err(StudioError::Conflict(_))));
    assert!(matches!(story.save_entity(scope, "c1", "PROP", 1, d).await, Err(StudioError::Conflict(_))));
    assert_eq!(story.save_entity(scope, "c1", "CHARACTER", 1, d).await.expect("next"), 2);
    assert!(story.save_entity(scope, "v1", "VEHICLE", 0, d).await.is_err());
    assert_eq!(story.entity(scope, "c1", None).await.expect("load")["version"], 2);
    assert_eq!(story.entities(scope, Some("CHARACTER")).await.expect("list").len(), 1);
    assert_eq!(story.entities(scope, Some("PROP")).await.expect("list").len(), 0);

    let edge = EdgeRef { from_id: "c1", to_id: "scene-1", edge_type: "DEPENDS_ON" };
    story.add_edge(scope, edge, true).await.expect("add");
    story.add_edge(scope, edge, false).await.expect("again");
    let edges = story.edges(scope).await.expect("edges");
    assert_eq!(edges.len(), 1);
    assert_eq!(edges[0]["invalidateOnRevision"], false);
    assert!(story.delete_edge(scope, edge).await.expect("delete"));
    assert!(!story.delete_edge(scope, edge).await.expect("gone"));
}
