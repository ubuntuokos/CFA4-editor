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

/// Schema v2 (ADR 0025): the studio tables take rows, refuse bad ones, follow their story on
/// delete, and one rollback removes only them.
#[tokio::test]
async fn the_studio_tables_migrate_up_and_down() {
    let Some((_db, store)) = setup().await else { return };
    store.migrate().await.expect("migrate");
    let hash = "a".repeat(64);
    let client = store.client().await.expect("client");
    for sql in [
        "INSERT INTO story.screenplay (story_id) VALUES ('s1')".to_owned(),
        "INSERT INTO story.screenplay_branch (story_id, branch_id, head_revision) VALUES ('s1', 'main', 1)".to_owned(),
        format!("INSERT INTO story.screenplay_version (story_id, branch_id, revision, content_hash, doc) VALUES ('s1', 'main', 1, '{hash}', '{{}}')"),
        "INSERT INTO story.entity (story_id, entity_id, kind, current_version) VALUES ('s1', 'c1', 'CHARACTER', 1)".to_owned(),
        format!("INSERT INTO story.entity_version (story_id, entity_id, version, content_hash, doc) VALUES ('s1', 'c1', 1, '{hash}', '{{}}')"),
        "INSERT INTO story.edge (story_id, from_id, to_id, edge_type, invalidate_on_revision) VALUES ('s1', 'c1', 'e1', 'DEPENDS_ON', true)".to_owned(),
    ] {
        client.execute(&sql, &[]).await.unwrap_or_else(|e| panic!("{sql}: {e:?}"));
    }
    for sql in [
        "INSERT INTO story.entity (story_id, entity_id, kind, current_version) VALUES ('s1', 'x', 'VEHICLE', 1)",
        "INSERT INTO story.edge (story_id, from_id, to_id, edge_type, invalidate_on_revision) VALUES ('s1', 'a', 'b', 'LIKES', true)",
        "INSERT INTO story.screenplay_version (story_id, branch_id, revision, content_hash, doc) VALUES ('s1', 'main', 2, 'short', '{}')",
    ] {
        assert!(client.execute(sql, &[]).await.is_err(), "{sql}");
    }
    client.execute("DELETE FROM story.screenplay WHERE story_id = 's1'", &[]).await.expect("delete");
    for table in ["screenplay_branch", "screenplay_version", "entity", "entity_version", "edge"] {
        let row = client.query_one(&format!("SELECT count(*) FROM story.{table}"), &[]).await.expect("count");
        assert_eq!(row.get::<_, i64>(0), 0, "{table}");
    }
    drop(client);
    assert_eq!(store.rollback("story").await.expect("rollback"), Some(3));
    assert_eq!(store.rollback("story").await.expect("rollback"), Some(2));
    let client = store.client().await.expect("client");
    let tables = client.query("SELECT tablename FROM pg_tables WHERE schemaname = 'story'", &[]).await.expect("catalog");
    let names: Vec<String> = tables.iter().map(|r| r.get(0)).collect();
    assert!(names.iter().any(|n| n == "creative_project") && !names.iter().any(|n| n == "screenplay"), "{names:?}");
    drop(client);
    assert_eq!(store.migrate().await.expect("again"), vec![("story".to_owned(), 2), ("story".to_owned(), 3)]);
}

/// Schema v3: a world fact is an entity; rolling v3 back removes the facts and keeps the rest.
#[tokio::test]
async fn world_facts_are_versioned_entities() {
    use crate::story_studio::{Doc, Scope};
    let Some((_db, store)) = setup().await else { return };
    store.migrate().await.expect("migrate");
    let story = store.story();
    let hash = "b".repeat(64);
    let doc = serde_json::json!({"subject": "c1", "statement": "lost the left glove", "fromScene": "s3"});
    let d = Doc { doc: &doc, content_hash: &hash };
    let scope = Scope { story_id: "s1", project_id: None };
    story.create_screenplay(scope, "main", d).await.expect("create");
    assert_eq!(story.save_entity(scope, "f1", "WORLD_FACT", 0, d).await.expect("fact"), 1);
    assert_eq!(story.save_entity(scope, "c1", "CHARACTER", 0, d).await.expect("character"), 1);
    assert_eq!(story.entities(scope, Some("WORLD_FACT")).await.expect("list").len(), 1);
    assert_eq!(store.rollback("story").await.expect("rollback"), Some(3));
    let left = story.entities(scope, None).await.expect("left");
    assert_eq!(left.len(), 1);
    assert_eq!(left[0]["kind"], "CHARACTER");
}
