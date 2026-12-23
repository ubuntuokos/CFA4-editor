use cfa4_creative_workflow::{CanvasObjectKind, CreativeEngine};

use crate::testdb::setup;

#[tokio::test]
async fn a_creative_project_roundtrips_without_touching_backlot_tables() {
    let Some((_db, store)) = setup().await else { return };
    store.migrate().await.expect("migrate");
    let mut engine = CreativeEngine::create_project("proj-db", "Pilot", "short").expect("create");
    engine.canvas.insert("frame-1", CanvasObjectKind::StoryboardFrame, "wide").expect("insert");
    let snap = engine.snapshot();
    store.story().save(&snap, Some("prod-1")).await.expect("save");
    let loaded = store.story().load("proj-db").await.expect("load").expect("present");
    assert_eq!(loaded.project.title, "Pilot");
    assert_eq!(loaded.canvas.objects.iter().find(|o| o.id == "frame-1").map(|o| o.current), Some(1));
    let listed = store.story().list().await.expect("list");
    assert_eq!(listed.len(), 1);

    let client = store.client().await.expect("client");
    let backlot = client
        .query(
            "SELECT tablename FROM pg_tables WHERE schemaname = 'backlot' AND tablename IN ('production', 'workflow_definition', 'workflow_instance', 'task')",
            &[],
        )
        .await
        .expect("backlot catalog");
    // The complementary schema must not create those names under `story`.
    let stolen = client
        .query(
            "SELECT tablename FROM pg_tables WHERE schemaname = 'story' AND tablename IN ('production', 'workflow_definition', 'workflow_instance', 'task')",
            &[],
        )
        .await
        .expect("story catalog");
    assert!(stolen.is_empty(), "story schema must not duplicate backlot tables");
    let _ = backlot;
}
