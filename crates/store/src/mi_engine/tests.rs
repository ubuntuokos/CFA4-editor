use cfa4_mi::{ContentHash, HashAlg, IndexState, Provenance, TimeAnchor};
use cfa4_time::Tick;

use super::*;
use crate::mi_text::{MiText, TranscriptLine};
use crate::testdb::setup;

fn query(text: &str) -> TextQuery {
    TextQuery { text: text.into(), limit: 10, path: None }
}

#[test]
fn bad_requests_are_refused_before_any_database_work() {
    let (tx, _rx) = sync_channel::<Request>(1);
    let index = StoreIndex { tx: Mutex::new(Some(tx)), worker: Mutex::new(None) };
    assert!(matches!(index.status(Some("")), Err(MiError::InvalidRequest(_))));
    assert!(matches!(index.request_index("a\0b", IndexPriority::Idle), Err(MiError::InvalidRequest(_))));
    assert!(matches!(index.search(&query("  ")), Err(MiError::InvalidRequest(_))));
}

#[test]
fn a_stopped_worker_is_unavailable_not_a_hang() {
    let (tx, rx) = sync_channel::<Request>(1);
    drop(rx);
    let index = StoreIndex { tx: Mutex::new(Some(tx)), worker: Mutex::new(None) };
    assert!(matches!(index.status(None), Err(MiError::Unavailable(_))));
    let closed = StoreIndex { tx: Mutex::new(None), worker: Mutex::new(None) };
    assert!(matches!(closed.search(&query("kutya")), Err(MiError::Unavailable(_))));
}

#[tokio::test]
async fn registering_and_status_and_search_go_through_the_database() {
    let Some((_db, store)) = setup().await else { return };
    let first = store.mi().register_path("/m/e.mov").await.expect("register");
    assert_eq!((first.state, first.text_segments), (IndexState::PendingHash, 0));
    let again = store.mi().register_path("/m/e.mov").await.expect("again");
    assert_eq!(again.asset_id, first.asset_id, "the same path is the same asset");

    let hash = ContentHash { alg: HashAlg::Sha256Sampled1, digest: [61; 32] };
    store.mi().set_hash(&first.asset_id, &hash).await.expect("hash").expect("not a duplicate");
    let g = store.mi().begin_generation(&first.asset_id).await.expect("generation");
    let anchor = TimeAnchor::new(Tick(0), Tick(254_016_000_000)).expect("anchor");
    let line = TranscriptLine { anchor, text: "Árvíztűrő kutya".into(), lang: Some("hu".into()), speaker: None, provenance: Provenance::SourceDerived };
    MiText::new(store.clone()).put_transcript(&first.asset_id, g, &[line]).await.expect("put");
    assert!(store.mi().activate_generation(&first.asset_id, g).await.expect("activate"));

    let all = store.mi().statuses(None).await.expect("statuses");
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].text_segments, 1);
    assert_eq!(store.mi().statuses(Some("/m/none.mov")).await.expect("none").len(), 0);
    let hits = search(&store, &query("kutya")).await.expect("search");
    assert_eq!((hits.len(), hits[0].path.as_str(), hits[0].provenance), (1, "/m/e.mov", Provenance::SourceDerived));
}
