use cfa4_creative_workflow::{CanvasObjectKind, CreativeEngine};
use serde_json::json;

use crate::story_studio::{Doc, Scope, StudioError};
use crate::testdb::setup;

/// D0: the canvas and the studio write the same entity, and neither overwrites the other.
#[tokio::test]
async fn canvas_cast_lives_in_story_entities() {
    let Some((_db, store)) = setup().await else { return };
    store.migrate().await.expect("migrate");
    let story = store.story();
    let mut engine = CreativeEngine::create_project("p1", "Film", "goal").expect("project");
    engine.canvas.insert("anna", CanvasObjectKind::Character, "tall").expect("insert");
    engine.canvas.insert("note", CanvasObjectKind::Scene, "free").expect("insert");
    let original = engine.snapshot();
    let first = story.save(&original, None).await.expect("save");
    let payload = |s: &cfa4_creative_workflow::CreativeSnapshot, id: &str| {
        let o = s.canvas.objects.iter().find(|o| o.id == id).expect("object");
        o.current_version().expect("version").payload.clone()
    };
    assert_eq!(payload(&first, "anna"), r#"{"entityId":"anna","version":1}"#);
    assert_eq!(payload(&first, "note"), "free");
    let scope = Scope { story_id: "p1", project_id: Some("p1") };
    assert_eq!(story.entity(scope, "anna", None).await.expect("entity")["doc"], json!({"text": "tall"}));

    // the same text again, from a caller that did not take the returned snapshot: no new version
    story.save(&original, None).await.expect("again");
    story.save(&first, None).await.expect("refs");
    assert_eq!(story.entity(scope, "anna", None).await.expect("entity")["version"], 1);

    // the studio may open the branchless screenplay, and edits the character
    let hash = "c".repeat(64);
    let doc = json!({"text": "short"});
    let d = Doc { doc: &doc, content_hash: &hash };
    story.create_screenplay(scope, "main", d).await.expect("first branch");
    assert!(matches!(story.create_screenplay(scope, "main", d).await, Err(StudioError::Exists(_))));
    assert_eq!(story.save_entity(scope, "anna", "CHARACTER", 1, d).await.expect("studio"), 2);

    // an untouched canvas keeps saving; an edit made on version 1 is refused
    story.save(&first, None).await.expect("unchanged");
    story.save(&original, None).await.expect("unchanged text");
    let mut edited = CreativeEngine::restore(first.clone()).expect("restore");
    edited.canvas.apply_targeted("anna", "older idea").expect("edit");
    assert!(matches!(story.save(&edited.snapshot(), None).await, Err(StudioError::Conflict(_))));
    assert_eq!(story.entity(scope, "anna", None).await.expect("entity")["doc"], doc);
}
