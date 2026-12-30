use cfa4_mi::{ContentHash, HashAlg, IndexState, Provenance, TimeAnchor};
use cfa4_time::Tick;

use super::*;
use crate::mi_text::{MiText, TranscriptLine};
use crate::testdb::setup;

fn bare(tx: Option<SyncSender<Request>>) -> StoreIndex {
    StoreIndex { tx: Mutex::new(tx), worker: Mutex::new(None), indexer: Mutex::new(None), stop: Arc::new(AtomicBool::new(false)) }
}

fn query(text: &str) -> TextQuery {
    TextQuery { text: text.into(), limit: 10, path: None }
}

#[test]
fn bad_requests_are_refused_before_any_database_work() {
    let (tx, _rx) = sync_channel::<Request>(1);
    let index = bare(Some(tx));
    assert!(matches!(index.status(Some("")), Err(MiError::InvalidRequest(_))));
    assert!(matches!(index.request_index("a\0b", IndexPriority::Idle), Err(MiError::InvalidRequest(_))));
    assert!(matches!(index.search(&query("  ")), Err(MiError::InvalidRequest(_))));
}

#[test]
fn a_stopped_worker_is_unavailable_not_a_hang() {
    let (tx, rx) = sync_channel::<Request>(1);
    drop(rx);
    let index = bare(Some(tx));
    assert!(matches!(index.status(None), Err(MiError::Unavailable(_))));
    let closed = bare(None);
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

/// A one-second mono 8 kHz WAV file.
fn wav() -> Vec<u8> {
    let data = vec![128u8; 8000];
    let mut out = Vec::new();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&8000u32.to_le_bytes());
    out.extend_from_slice(&8000u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes());
    out.extend_from_slice(&8u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    out.extend_from_slice(&data);
    out
}

#[tokio::test]
async fn an_index_request_hashes_and_reads_the_facts_in_the_background() {
    let Some((db, store)) = setup().await else { return };
    let dir = std::env::temp_dir().join(format!("cfa4-mi-engine-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("clip.wav");
    std::fs::write(&file, wav()).expect("write");
    let path = file.to_string_lossy().into_owned();

    let config = db.config();
    let index = tokio::task::spawn_blocking(move || StoreIndex::start(config, Duration::from_secs(30))).await.expect("join").expect("start");
    let path2 = path.clone();
    let first = tokio::task::spawn_blocking(move || {
        let status = index.request_index(&path2, IndexPriority::Requested);
        (index, status)
    })
    .await
    .expect("join");
    let (index, status) = first;
    let status = status.expect("request");
    assert_eq!(status.state, IndexState::Pending);
    assert_eq!(status.asset_id.as_bytes().get(14), Some(&b'7'), "UUIDv7");

    let mut done = None;
    for _ in 0..100 {
        let found = store.mi().asset(&status.asset_id).await.expect("asset");
        if found.as_ref().is_some_and(|a| a.index_state == IndexState::Indexed && a.hash.is_some() && a.duration_ticks.is_some()) {
            done = found;
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let asset = done.expect("the indexer finished its stages and activated the generation");
    assert!(asset.duration_ticks.is_some_and(|d| d > 0));
    // a second request of an asset that is already indexed starts nothing new
    let again = tokio::task::spawn_blocking(move || index.request_index(&path, IndexPriority::Idle)).await.expect("join").expect("again");
    assert_eq!((again.asset_id, again.state), (status.asset_id, IndexState::Indexed));
    let _ = std::fs::remove_dir_all(&dir);
}
