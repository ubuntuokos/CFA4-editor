//! Tests of the `mi.map` reads against a throw-away PostgreSQL cluster.

use cfa4_mi::{ContentHash, HashAlg, Provenance, SegmentKind, TimeAnchor};
use cfa4_time::Tick;

use crate::mi_text::{MiText, TranscriptLine};
use crate::testdb::setup;

fn hash(n: u8) -> ContentHash {
    ContentHash { alg: HashAlg::Sha256Sampled1, digest: [n; 32] }
}

async fn indexed(store: &crate::Store, path: &str, n: u8, text: &str) -> String {
    let asset = store.mi().register_path(path).await.expect("register");
    store.mi().set_hash(&asset.asset_id, &hash(n)).await.expect("hash").expect("not a duplicate");
    let g = store.mi().begin_generation(&asset.asset_id).await.expect("generation");
    let anchor = TimeAnchor::new(Tick(0), Tick(254_016_000_000)).expect("anchor");
    let line = TranscriptLine { anchor, text: text.into(), lang: Some("hu".into()), speaker: None, provenance: Provenance::AiGenerated };
    MiText::new(store.clone()).put_transcript(&asset.asset_id, g, &[line]).await.expect("put");
    assert!(store.mi().activate_generation(&asset.asset_id, g).await.expect("activate"));
    asset.asset_id
}

#[tokio::test]
async fn a_change_of_one_file_leaves_the_others_alone() {
    let Some((_db, store)) = setup().await else { return };
    let a = indexed(&store, "/m/a.mov", 71, "alfa").await;
    let b = indexed(&store, "/m/b.mov", 72, &"ő".repeat(500)).await;
    let paths = vec!["/m/a.mov".to_owned(), "/m/b.mov".to_owned(), "/m/never.mov".to_owned()];
    let first = store.mi().map_assets(&paths).await.expect("map");
    assert_eq!(first.assets.iter().map(|x| x.asset_id.as_str()).collect::<Vec<_>>(), [a.as_str(), b.as_str()]);
    assert_eq!((first.assets[0].segments.len(), first.assets[0].segments[0].kind, first.truncated), (1, SegmentKind::Speech, false));
    assert_eq!(first.assets[1].segments[0].text.as_deref().map(|t| t.chars().count()), Some(200));
    assert_eq!(first, store.mi().map_assets(&paths).await.expect("again"), "the same input gives the same answer");

    store.mi().reconcile("/m/a.mov", Some(&hash(73))).await.expect("content changed");
    store.mi().reconcile("/m/b.mov", None).await.expect("missing");
    let after = store.mi().map_assets(&paths).await.expect("map");
    assert_ne!(after.assets[0].asset_id, a, "the new content is a new asset");
    assert!(after.assets[0].segments.is_empty(), "the old text is not shown for the new content");
    assert_eq!((after.assets[1].asset_id.as_str(), after.assets[1].missing, after.assets[1].segments.len()), (b.as_str(), true, 1));
    assert!(store.mi().map_assets(&["a\0".to_owned()]).await.is_err());
}
