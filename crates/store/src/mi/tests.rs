use serde_json::json;

use super::*;
use crate::testdb::{count, setup};

fn uuid(n: u32) -> String {
    format!("0190a000-0000-7000-8000-{n:012x}")
}

fn hash(fill: u8) -> ContentHash {
    ContentHash { alg: HashAlg::Sha256Sampled1, digest: [fill; 32] }
}

#[tokio::test]
async fn a_file_seen_again_keeps_its_asset() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    let first = mi.register_asset(&uuid(1), Some(&hash(7)), Some("/media/a.mov"), Some(1_000)).await.expect("register");
    assert_eq!((first.id.as_str(), first.index_state), (uuid(1).as_str(), IndexState::Pending));
    assert_eq!(first.hash, Some(hash(7)));
    // the same content under another path and another proposed id: the first id and row win
    let again = mi.register_asset(&uuid(2), Some(&hash(7)), Some("/moved/a.mov"), None).await.expect("again");
    assert_eq!(again.id, uuid(1));
    assert_eq!((again.last_path.as_deref(), again.duration_ticks), (Some("/moved/a.mov"), Some(1_000)), "the old duration is kept when none is given");
    // the same digest from another algorithm is another asset
    let full = ContentHash { alg: HashAlg::Sha256, digest: [7; 32] };
    assert_eq!(mi.register_asset(&uuid(3), Some(&full), None, None).await.expect("full").id, uuid(3));
    assert_eq!(count(&store, "SELECT count(*) FROM mi.asset").await, 2);
    assert_eq!(mi.asset(&uuid(1)).await.expect("get").map(|a| a.id), Some(uuid(1)));
    assert_eq!(mi.asset(&uuid(9)).await.expect("get"), None);
}

#[tokio::test]
async fn an_asset_without_a_hash_waits_and_a_duplicate_is_reported_not_merged() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    let pending = mi.register_asset(&uuid(1), None, Some("/media/b.mov"), None).await.expect("register");
    assert_eq!((pending.hash, pending.index_state), (None, IndexState::PendingHash));
    assert!(mi.set_index_state(&uuid(1), IndexState::Indexing).await.is_ok_and(|changed| !changed), "no state change before the hash is known");
    assert!(mi.set_index_state(&uuid(1), IndexState::PendingHash).await.is_err());
    mi.register_asset(&uuid(2), Some(&hash(9)), None, None).await.expect("known file");
    // the hash turns out to be the one of asset 2: nothing is written, the caller learns whose it is
    assert_eq!(mi.set_hash(&uuid(1), &hash(9)).await.expect("set"), Err(uuid(2)));
    assert_eq!(mi.asset(&uuid(1)).await.expect("get").map(|a| a.index_state), Some(IndexState::PendingHash));
    assert_eq!(mi.set_hash(&uuid(1), &hash(10)).await.expect("set"), Ok(()));
    let done = mi.asset(&uuid(1)).await.expect("get").expect("row");
    assert_eq!((done.hash, done.index_state), (Some(hash(10)), IndexState::Pending));
    assert!(mi.set_hash(&uuid(1), &hash(11)).await.is_err(), "a hash is set once");
    assert!(mi.set_index_state(&uuid(1), IndexState::Indexing).await.expect("state"));
}

#[tokio::test]
async fn a_new_generation_replaces_the_old_one_in_one_step() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    mi.register_asset(&uuid(1), Some(&hash(1)), None, None).await.expect("register");
    assert_eq!(mi.active_generation(&uuid(1)).await.expect("none yet"), None);
    let g1 = mi.begin_generation(&uuid(1)).await.expect("begin");
    assert_eq!(g1, 1);
    assert!(!mi.activate_generation(&uuid(1), 99).await.expect("unknown"), "only a building generation can be activated");
    assert!(mi.activate_generation(&uuid(1), g1).await.expect("activate"));
    assert!(!mi.activate_generation(&uuid(1), g1).await.expect("twice"), "it is no longer building");
    assert_eq!(mi.asset(&uuid(1)).await.expect("get").map(|a| a.index_state), Some(IndexState::Indexed));
    // the rebuild runs next to the active generation, which stays the one that is searched
    let g2 = mi.begin_generation(&uuid(1)).await.expect("begin");
    assert_eq!(g2, 2);
    assert_eq!(mi.active_generation(&uuid(1)).await.expect("active"), Some(1));
    assert!(mi.activate_generation(&uuid(1), g2).await.expect("activate"));
    assert_eq!(mi.active_generation(&uuid(1)).await.expect("active"), Some(2));
    assert_eq!(count(&store, "SELECT count(*) FROM mi.index_generation WHERE state = 'retired'").await, 1);
    assert!(mi.begin_generation(&uuid(5)).await.is_err(), "an unknown asset has no generations");
    // two writers never get the same number
    let id = uuid(1);
    let (a, b) = tokio::join!(mi.begin_generation(&id), mi.begin_generation(&id));
    let (a, b) = (a.expect("a"), b.expect("b"));
    assert!(a != b && a >= 3 && b >= 3, "{a} {b}");
}

#[tokio::test]
async fn the_checkpoint_of_an_index_task_survives_a_repeat() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    mi.register_asset(&uuid(1), Some(&hash(1)), None, None).await.expect("register");
    mi.register_asset(&uuid(2), Some(&hash(2)), None, None).await.expect("register");
    let g = mi.begin_generation(&uuid(1)).await.expect("begin");
    let task = format!("mi-index-{}-{g}", uuid(1));
    assert_eq!(mi.last_checkpoint(&task).await.expect("none"), None);
    mi.save_checkpoint(&task, 0, &uuid(1), g, &json!({"stage": "hash"})).await.expect("stage 0");
    mi.save_checkpoint(&task, 1, &uuid(1), g, &json!({"stage": "metadata"})).await.expect("stage 1");
    mi.save_checkpoint(&task, 1, &uuid(1), g, &json!({"stage": "metadata", "again": true})).await.expect("repeat");
    let last = mi.last_checkpoint(&task).await.expect("last").expect("row");
    assert_eq!((last.stage, last.generation, last.asset_id.as_str()), (1, g, uuid(1).as_str()));
    assert_eq!(last.detail, json!({"stage": "metadata", "again": true}));
    assert_eq!(count(&store, "SELECT count(*) FROM mi.job_checkpoint").await, 2);
    // a stage cannot be moved to another asset, and a generation that does not exist is refused
    mi.save_checkpoint(&task, 1, &uuid(2), g, &json!({})).await.expect_err("the stage belongs to asset 1");
    assert_eq!(mi.last_checkpoint(&task).await.expect("last").map(|c| c.asset_id), Some(uuid(1)));
    assert!(mi.save_checkpoint(&task, 2, &uuid(1), g + 5, &json!({})).await.is_err());
    // deleting the asset takes its generations and checkpoints with it (the index is derived data)
    store.client().await.expect("client").execute("DELETE FROM mi.asset WHERE id = $1::text::uuid", &[&uuid(1)]).await.expect("delete");
    assert_eq!(count(&store, "SELECT count(*) FROM mi.job_checkpoint").await, 0);
}

#[tokio::test]
async fn hostile_input_is_refused_before_it_reaches_the_tables() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    assert!(mi.register_asset("not-a-uuid", None, None, None).await.is_err());
    assert!(mi.register_asset(&uuid(1), None, Some(""), None).await.is_err());
    assert!(mi.register_asset(&uuid(1), None, Some("nul\0"), None).await.is_err());
    assert!(mi.register_asset(&uuid(1), None, Some(&"p".repeat(4097)), None).await.is_err());
    assert!(mi.register_asset(&uuid(1), None, None, Some(-1)).await.is_err());
    assert!(mi.asset("x").await.is_err() && mi.begin_generation("x").await.is_err() && mi.active_generation("x").await.is_err());
    assert!(mi.last_checkpoint("").await.is_err());
    assert!(mi.last_checkpoint(&"t".repeat(257)).await.is_err());
    let g = u64::MAX;
    assert!(mi.activate_generation(&uuid(1), g).await.is_err());
    assert!(mi.save_checkpoint("t", u64::MAX, &uuid(1), 1, &json!({})).await.is_err());
    assert!(mi.save_checkpoint("t", 0, &uuid(1), 1, &json!({"big": "x".repeat(70_000)})).await.is_err());
    assert_eq!(count(&store, "SELECT (SELECT count(*) FROM mi.asset) + (SELECT count(*) FROM mi.job_checkpoint)").await, 0);
}

#[tokio::test]
async fn the_tables_refuse_what_the_rules_forbid() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    mi.register_asset(&uuid(1), Some(&hash(1)), None, None).await.expect("register");
    let g = mi.begin_generation(&uuid(1)).await.expect("begin");
    let client = store.client().await.expect("client");
    let a = uuid(1);
    let seg = |n: u32, start: i64, end: i64, kind: &str, prov: &str| {
        let sql = format!(
            "INSERT INTO mi.segment (id, asset_id, generation, start_tick, end_tick, kind, provenance) VALUES ('{}', '{a}', {g}, {start}, {end}, '{kind}', '{prov}')",
            uuid(100 + n)
        );
        let client = &client;
        async move { client.execute(&sql, &[]).await }
    };
    assert!(seg(1, 0, 254_016_000_000, "speech", "SOURCE_DERIVED").await.is_ok());
    assert!(seg(2, 5, 5, "speech", "SOURCE_DERIVED").await.is_err(), "an empty range");
    assert!(seg(3, 9, 4, "speech", "SOURCE_DERIVED").await.is_err(), "a reversed range");
    assert!(seg(4, -1, 4, "speech", "SOURCE_DERIVED").await.is_err(), "a negative start");
    assert!(seg(5, 0, 4, "face", "SOURCE_DERIVED").await.is_err(), "an unknown kind");
    assert!(seg(6, 0, 4, "shot", "VERIFIED").await.is_err(), "an unknown provenance class");
    // the transcript search index is generated from the text (with `mi.hu` when the unaccent extension is there, else `simple`)
    client
        .execute(&format!("INSERT INTO mi.transcript (segment_id, text, lang) VALUES ('{}', 'Az ablak mögött esik az eső', 'hu')", uuid(101)), &[])
        .await
        .expect("transcript");
    assert_eq!(count(&store, "SELECT count(*) FROM mi.transcript WHERE tsv @@ plainto_tsquery(COALESCE((SELECT c.oid::regconfig FROM pg_ts_config c JOIN pg_namespace n ON n.oid = c.cfgnamespace WHERE n.nspname = 'mi' AND c.cfgname = 'hu'), 'simple'::regconfig), 'eső')").await, 1);
    assert_eq!(count(&store, "SELECT count(*) FROM mi.transcript WHERE tsv @@ plainto_tsquery(COALESCE((SELECT c.oid::regconfig FROM pg_ts_config c JOIN pg_namespace n ON n.oid = c.cfgnamespace WHERE n.nspname = 'mi' AND c.cfgname = 'hu'), 'simple'::regconfig), 'hó')").await, 0);
    assert!(client.execute(&format!("INSERT INTO mi.transcript (segment_id, text, confidence) VALUES ('{}', 'x', 1.5)", uuid(101)), &[]).await.is_err());
    // an embedding model: the pgvector HNSW limits are part of the schema (2000 / 4000 dimensions)
    let model = |n: u32, dims: i32, storage: &str| {
        format!(
            "INSERT INTO mi.embedding_model (id, implementation, weight_sha256, dims, metric, storage, modality, state) VALUES ('{}', 'clip', '{}', {dims}, 'cosine', '{storage}', 'image', 'new')",
            uuid(200 + n),
            format!("{n:x}").repeat(64).chars().take(64).collect::<String>()
        )
    };
    assert!(client.execute(&model(1, 2000, "vector"), &[]).await.is_ok());
    assert!(client.execute(&model(2, 2001, "vector"), &[]).await.is_err());
    assert!(client.execute(&model(3, 4000, "halfvec"), &[]).await.is_ok());
    assert!(client.execute(&model(4, 4001, "halfvec"), &[]).await.is_err());
    assert!(client.execute(&model(5, 0, "vector"), &[]).await.is_err());
    // faces: switched on only with who and when
    assert!(client.execute("INSERT INTO mi.face_consent (project_ref, enabled) VALUES ('/p/a.fcproj', true)", &[]).await.is_err());
    assert!(client.execute("INSERT INTO mi.face_consent (project_ref) VALUES ('/p/a.fcproj')", &[]).await.is_ok());
    assert!(client.execute("UPDATE mi.face_consent SET enabled = true, enabled_at = now(), enabled_by = 'owner'", &[]).await.is_ok());
    // a hash and its algorithm come together, and an indexed asset has a hash
    assert!(client.execute(&format!("INSERT INTO mi.asset (id, hash_alg, index_state) VALUES ('{}', 'sha256s1', 'pending')", uuid(7)), &[]).await.is_err());
    assert!(client.execute(&format!("INSERT INTO mi.asset (id, index_state) VALUES ('{}', 'indexed')", uuid(8)), &[]).await.is_err());
}

#[tokio::test]
async fn the_mi_schema_migrates_back_and_forth() {
    let Some((_db, store)) = setup().await else { return };
    assert_eq!(store.rollback("mi").await.expect("down project_uuid"), Some(3));
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM information_schema.columns WHERE table_schema = 'mi' AND table_name = 'project_link' AND column_name = 'project_id'"
        )
        .await,
        1
    );
    assert_eq!(store.rollback("mi").await.expect("down change events"), Some(2));
    assert_eq!(count(&store, "SELECT count(*) FROM pg_namespace WHERE nspname = 'mi'").await, 1, "the schema stays until step 1 is undone");
    assert_eq!(store.rollback("mi").await.expect("down"), Some(1));
    assert_eq!(count(&store, "SELECT count(*) FROM pg_namespace WHERE nspname = 'mi'").await, 0);
    assert_eq!(store.rollback("mi").await.expect("nothing left"), None);
    assert_eq!(store.migrate().await.expect("up"), vec![("mi".to_owned(), 1), ("mi".to_owned(), 2), ("mi".to_owned(), 3)]);
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM information_schema.columns WHERE table_schema = 'mi' AND table_name = 'project_link' AND column_name = 'project_uuid'"
        )
        .await,
        1
    );
    assert_eq!(count(&store, "SELECT count(*) FROM information_schema.tables WHERE table_schema = 'mi'").await, 11);
}

// ---- embeddings (PG-4) ----

fn model_uuid(n: u32) -> String {
    format!("0190b000-0000-7000-8000-{n:012x}")
}

fn weights(fill: char) -> String {
    fill.to_string().repeat(64)
}

/// An asset with one active generation and `n` one-second segments; their ids are `uuid(100 + i)`
/// offset by `base`. Segments are written by hand: the stages that write them come later.
async fn asset_with_segments(store: &Store, asset: u32, base: u32, n: u32) -> u64 {
    let mi = store.mi();
    mi.register_asset(&uuid(asset), Some(&hash(u8::try_from(asset).unwrap_or(1))), None, None).await.expect("asset");
    let generation = mi.begin_generation(&uuid(asset)).await.expect("begin");
    let client = store.client().await.expect("client");
    for i in 0..n {
        let start = i64::from(i) * 254_016_000_000;
        client
            .execute(
                "INSERT INTO mi.segment (id, asset_id, generation, start_tick, end_tick, kind, provenance) \
                 VALUES ($1::text::uuid, $2::text::uuid, $3, $4, $5, 'shot', 'MACHINE_EXTRACTED')",
                &[&uuid(base + i), &uuid(asset), &i64::try_from(generation).unwrap_or(1), &start, &(start + 254_016_000_000)],
            )
            .await
            .expect("segment");
    }
    assert!(mi.activate_generation(&uuid(asset), generation).await.expect("activate"));
    generation
}

#[tokio::test]
async fn an_embedding_model_is_registered_once_and_its_limits_are_checked() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    let a =
        mi.register_embedding_model(&model_uuid(1), "clip-b32", &weights('a'), 4, Metric::Cosine, Storage::Vector, Modality::Image).await.expect("register");
    assert_eq!((a.dims, a.state.as_str(), a.index_name.clone()), (4, "new", None));
    let again =
        mi.register_embedding_model(&model_uuid(2), "clip-b32", &weights('a'), 4, Metric::Cosine, Storage::Vector, Modality::Image).await.expect("again");
    assert_eq!(again.id, model_uuid(1), "the same weights and modality are the same model");
    // the same weights for another modality are another model
    let text = mi.register_embedding_model(&model_uuid(3), "clip-b32", &weights('a'), 4, Metric::Cosine, Storage::Vector, Modality::Text).await.expect("text");
    assert_eq!(text.id, model_uuid(3));
    // HNSW limits: 2000 for vector, 4000 for halfvec; zero and bad hashes are refused
    assert!(mi.register_embedding_model(&model_uuid(4), "big", &weights('b'), 2001, Metric::L2, Storage::Vector, Modality::Image).await.is_err());
    assert!(mi.register_embedding_model(&model_uuid(4), "big", &weights('b'), 4000, Metric::L2, Storage::Halfvec, Modality::Image).await.is_ok());
    assert!(mi.register_embedding_model(&model_uuid(5), "none", &weights('c'), 0, Metric::L2, Storage::Vector, Modality::Image).await.is_err());
    assert!(mi.register_embedding_model(&model_uuid(5), "bad", "XYZ", 4, Metric::L2, Storage::Vector, Modality::Image).await.is_err());
    assert_eq!(mi.embedding_model(&model_uuid(9)).await.expect("get"), None);
}

#[tokio::test]
async fn vectors_are_found_by_distance_per_model_and_only_in_the_active_generation() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    let m1 = mi.register_embedding_model(&model_uuid(1), "m1", &weights('a'), 3, Metric::L2, Storage::Vector, Modality::Image).await.expect("m1");
    if !mi.vectors_available().await.expect("probe") {
        // a cluster without pgvector: a typed, actionable error, everything else works
        let err = mi.put_embeddings(&m1.id, &[]).await.expect_err("no pgvector");
        assert_eq!(err.code(), crate::ErrorCode::DbVectorUnavailable);
        assert!(mi.search_embeddings(&m1.id, &[0.0, 0.0, 0.0], 1).await.is_err());
        return;
    }
    asset_with_segments(&store, 1, 100, 3).await;
    let put =
        mi.put_embeddings(&m1.id, &[(uuid(100), vec![0.0, 0.0, 0.0]), (uuid(101), vec![1.0, 0.0, 0.0]), (uuid(102), vec![5.0, 5.0, 5.0])]).await.expect("put");
    assert_eq!(put, 3);
    assert_eq!(mi.embedding_model(&m1.id).await.expect("m").map(|m| m.state), Some("indexing".to_owned()));
    let hits = mi.search_embeddings(&m1.id, &[0.9, 0.0, 0.0], 2).await.expect("search");
    assert_eq!(hits.iter().map(|h| h.segment_id.as_str()).collect::<Vec<_>>(), vec![uuid(101), uuid(100)]);
    assert!(hits[0].distance < hits[1].distance);
    // writing a segment's vector again replaces it
    mi.put_embeddings(&m1.id, &[(uuid(102), vec![0.9, 0.0, 0.1])]).await.expect("replace");
    assert_eq!(mi.search_embeddings(&m1.id, &[0.9, 0.0, 0.0], 1).await.expect("s")[0].segment_id, uuid(102));
    assert_eq!(count(&store, "SELECT count(*) FROM mi.embedding").await, 3);

    // another model never mixes in: its search sees only its own vectors
    let m2 = mi.register_embedding_model(&model_uuid(2), "m2", &weights('b'), 2, Metric::Cosine, Storage::Halfvec, Modality::Text).await.expect("m2");
    mi.put_embeddings(&m2.id, &[(uuid(100), vec![1.0, 0.0])]).await.expect("m2 put");
    let only = mi.search_embeddings(&m2.id, &[1.0, 0.0], 10).await.expect("m2 search");
    assert_eq!(only.iter().map(|h| h.segment_id.as_str()).collect::<Vec<_>>(), vec![uuid(100)]);
    assert!(only[0].distance.abs() < 1e-6);

    // a new generation: its segments are searchable only once it is active (AC-09)
    let g2 = mi.begin_generation(&uuid(1)).await.expect("g2");
    let client = store.client().await.expect("client");
    client
        .execute(
            "INSERT INTO mi.segment (id, asset_id, generation, start_tick, end_tick, kind, provenance) \
             VALUES ($1::text::uuid, $2::text::uuid, $3, 0, 10, 'shot', 'MACHINE_EXTRACTED')",
            &[&uuid(200), &uuid(1), &i64::try_from(g2).unwrap_or(2)],
        )
        .await
        .expect("g2 segment");
    mi.put_embeddings(&m1.id, &[(uuid(200), vec![0.9, 0.0, 0.0])]).await.expect("g2 put");
    let before = mi.search_embeddings(&m1.id, &[0.9, 0.0, 0.0], 10).await.expect("before");
    assert!(before.iter().all(|h| h.segment_id != uuid(200)), "a building generation is not searched");
    assert!(mi.activate_generation(&uuid(1), g2).await.expect("swap"));
    let after = mi.search_embeddings(&m1.id, &[0.9, 0.0, 0.0], 10).await.expect("after");
    assert_eq!(after.iter().map(|h| h.segment_id.as_str()).collect::<Vec<_>>(), vec![uuid(200)], "the retired generation is gone from the results");
}

#[tokio::test]
async fn hostile_vectors_and_limits_are_refused_before_sql() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    let m = mi.register_embedding_model(&model_uuid(1), "m", &weights('a'), 3, Metric::Cosine, Storage::Vector, Modality::Audio).await.expect("m");
    assert!(mi.put_embeddings(&m.id, &[(uuid(100), vec![1.0, 2.0])]).await.is_err(), "wrong dimension");
    assert!(mi.put_embeddings(&m.id, &[(uuid(100), vec![1.0, f32::NAN, 0.0])]).await.is_err());
    assert!(mi.put_embeddings(&m.id, &[(uuid(100), vec![f32::INFINITY, 0.0, 0.0])]).await.is_err());
    assert!(mi.put_embeddings(&m.id, &[("not-a-uuid".into(), vec![1.0, 2.0, 3.0])]).await.is_err());
    assert!(mi.put_embeddings(&model_uuid(9), &[]).await.is_err(), "unknown model");
    let too_many: Vec<(String, Vec<f32>)> = (0..1001).map(|_| (uuid(100), vec![0.0; 3])).collect();
    assert!(mi.put_embeddings(&m.id, &too_many).await.is_err());
    assert!(mi.search_embeddings(&m.id, &[1.0, 2.0, 3.0], 0).await.is_err());
    assert!(mi.search_embeddings(&m.id, &[1.0, 2.0, 3.0], 1001).await.is_err());
    assert!(mi.search_embeddings(&m.id, &[1.0], 1).await.is_err());
    assert!(mi.build_model_index(&m.id, 1).await.is_err(), "the build memory is bounded");
    assert!(mi.build_model_index(&m.id, 100_000).await.is_err());
}

#[tokio::test]
async fn a_model_gets_its_own_index_and_can_be_deleted() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    let m = mi.register_embedding_model(&model_uuid(1), "m", &weights('a'), 3, Metric::Cosine, Storage::Halfvec, Modality::Image).await.expect("m");
    if !mi.vectors_available().await.expect("probe") {
        assert_eq!(mi.build_model_index(&m.id, 64).await.expect_err("no pgvector").code(), crate::ErrorCode::DbVectorUnavailable);
        return;
    }
    asset_with_segments(&store, 1, 100, 2).await;
    mi.put_embeddings(&m.id, &[(uuid(100), vec![1.0, 0.0, 0.0]), (uuid(101), vec![0.0, 1.0, 0.0])]).await.expect("put");
    let built = mi.build_model_index(&m.id, 64).await.expect("index");
    let name = built.index_name.clone().expect("index name");
    assert_eq!(built.state, "ready");
    assert_eq!(count(&store, &format!("SELECT count(*) FROM pg_indexes WHERE schemaname = 'mi' AND indexname = '{name}'")).await, 1);
    assert_eq!(mi.build_model_index(&m.id, 64).await.expect("again").index_name, Some(name.clone()), "idempotent");
    let hits = mi.search_embeddings(&m.id, &[0.0, 1.0, 0.0], 1).await.expect("search");
    assert_eq!(hits[0].segment_id, uuid(101));

    assert_eq!(mi.delete_model_embeddings(&m.id).await.expect("delete"), 2);
    assert_eq!(count(&store, &format!("SELECT count(*) FROM pg_indexes WHERE schemaname = 'mi' AND indexname = '{name}'")).await, 0);
    let after = mi.embedding_model(&m.id).await.expect("m").expect("still registered");
    assert_eq!((after.state.as_str(), after.index_name), ("new", None));
    assert!(mi.search_embeddings(&m.id, &[0.0, 1.0, 0.0], 5).await.expect("empty").is_empty());
}

#[tokio::test]
async fn deleting_a_segment_removes_its_vectors() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    let m = mi.register_embedding_model(&model_uuid(1), "m", &weights('a'), 2, Metric::Ip, Storage::Vector, Modality::Text).await.expect("m");
    if !mi.vectors_available().await.expect("probe") {
        return;
    }
    asset_with_segments(&store, 1, 100, 1).await;
    mi.put_embeddings(&m.id, &[(uuid(100), vec![1.0, 1.0])]).await.expect("put");
    let client = store.client().await.expect("client");
    client.execute("DELETE FROM mi.segment WHERE id = $1::text::uuid", &[&uuid(100)]).await.expect("delete");
    assert_eq!(count(&store, "SELECT count(*) FROM mi.embedding").await, 0);
}
