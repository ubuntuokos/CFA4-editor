use cfa4_mi::{ContentHash, HashAlg};

use super::*;
use crate::testdb::setup;

fn hash(n: u8) -> ContentHash {
    ContentHash { alg: HashAlg::Sha256Sampled1, digest: [n; 32] }
}

#[tokio::test]
async fn a_rescan_tells_new_unchanged_moved_changed_missing_and_restored_apart() {
    let Some((_db, store)) = setup().await else { return };
    let mi = store.mi();
    let Reconciled::New { asset_id: a } = mi.reconcile("/m/a.mov", Some(&hash(1))).await.expect("new") else { panic!("not new") };
    assert_eq!(mi.reconcile("/m/a.mov", Some(&hash(1))).await.expect("same"), Reconciled::Unchanged);
    assert_eq!(mi.reconcile("/m/never.mov", None).await.expect("unknown"), Reconciled::Unchanged);

    // moved: same content, other path, same id
    let moved = mi.reconcile("/m/b.mov", Some(&hash(1))).await.expect("moved");
    assert_eq!(moved, Reconciled::Moved { asset_id: a.clone(), from: Some("/m/a.mov".into()) });
    assert_eq!(mi.asset(&a).await.expect("asset").and_then(|x| x.last_path).as_deref(), Some("/m/b.mov"));

    // missing once, not again; restored when it is back
    assert_eq!(mi.reconcile("/m/b.mov", None).await.expect("gone"), Reconciled::Missing { asset_id: a.clone() });
    assert_eq!(mi.reconcile("/m/b.mov", None).await.expect("still gone"), Reconciled::Unchanged);
    assert_eq!(mi.reconcile("/m/b.mov", Some(&hash(1))).await.expect("back"), Reconciled::Restored { asset_id: a.clone() });

    // changed: other content at the path, a new asset takes it, the old one keeps its id
    let Reconciled::ContentChanged { old, new } = mi.reconcile("/m/b.mov", Some(&hash(2))).await.expect("changed") else { panic!("not changed") };
    assert_eq!(old, a);
    assert_ne!(new, a);
    assert_eq!(mi.asset(&a).await.expect("old").and_then(|x| x.last_path), None);
    assert_eq!(mi.asset(&new).await.expect("new").and_then(|x| x.last_path).as_deref(), Some("/m/b.mov"));
    let kinds: Vec<String> = mi.changes(&a).await.expect("changes").into_iter().map(|c| c.0).collect();
    assert_eq!(kinds, ["moved", "missing", "restored", "content_changed"]);
}

#[tokio::test]
async fn bad_paths_are_refused() {
    let Some((_db, store)) = setup().await else { return };
    assert!(store.mi().reconcile("", None).await.is_err());
    assert!(store.mi().changes("not-a-uuid").await.is_err());
}
