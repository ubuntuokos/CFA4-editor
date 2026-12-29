use cfa4_mi::{ContentHash, HashAlg, Provenance};

use super::*;
use crate::mi_text::{MiText, TranscriptLine};
use crate::testdb::{count, setup};

fn uuid(n: u32) -> String {
    format!("0190e000-0000-7000-8000-{n:012x}")
}

fn shot(a: i64, b: i64) -> TimeAnchor {
    TimeAnchor::new(Tick(a), Tick(b)).expect("anchor")
}

async fn asset(store: &Store, n: u32) -> u64 {
    let mi = store.mi();
    let hash = ContentHash { alg: HashAlg::Sha256Sampled1, digest: [u8::try_from(n).unwrap_or(1); 32] };
    mi.register_asset(&uuid(n), Some(&hash), Some("/m/a.mov"), None).await.expect("asset");
    mi.begin_generation(&uuid(n)).await.expect("generation")
}

#[tokio::test]
async fn shots_are_read_only_from_the_active_generation_and_keep_exact_ticks() {
    let Some((_db, store)) = setup().await else { return };
    let shots = MiShots::new(store.clone());
    let g = asset(&store, 1).await;
    assert_eq!(shots.put_shots(&uuid(1), g, &[shot(0, 254_016_000_000), shot(254_016_000_000, 600_000_000_001)]).await.expect("put"), 2);
    assert!(shots.shots(&uuid(1)).await.expect("building").is_empty(), "a building generation is not read (AC-09)");
    assert!(store.mi().activate_generation(&uuid(1), g).await.expect("activate"));
    let read = shots.shots(&uuid(1)).await.expect("active");
    assert_eq!(read, vec![shot(0, 254_016_000_000), shot(254_016_000_000, 600_000_000_001)]);
    assert_eq!(count(&store, "SELECT count(*) FROM mi.segment WHERE kind = 'shot' AND provenance = 'MACHINE_EXTRACTED'").await, 2);
    assert!(shots.put_shots(&uuid(1), g, &[shot(0, 1)]).await.is_err(), "an active generation is never written again");
}

#[tokio::test]
async fn running_the_stage_again_replaces_the_shots_and_keeps_the_transcript() {
    let Some((_db, store)) = setup().await else { return };
    let shots = MiShots::new(store.clone());
    let g = asset(&store, 1).await;
    let line = TranscriptLine { anchor: shot(0, 10), text: "szöveg".into(), lang: Some("hu".into()), speaker: None, provenance: Provenance::AiGenerated };
    MiText::new(store.clone()).put_transcript(&uuid(1), g, &[line]).await.expect("text");
    shots.put_shots(&uuid(1), g, &[shot(0, 5), shot(5, 10)]).await.expect("first");
    shots.put_shots(&uuid(1), g, &[shot(0, 10)]).await.expect("again");
    assert_eq!(count(&store, "SELECT count(*) FROM mi.segment WHERE kind = 'shot'").await, 1, "no doubles after a repeat");
    assert_eq!(count(&store, "SELECT count(*) FROM mi.segment WHERE kind = 'speech'").await, 1, "the transcript stays");
}

#[tokio::test]
async fn bad_requests_are_refused_without_touching_the_rows() {
    let Some((_db, store)) = setup().await else { return };
    let shots = MiShots::new(store.clone());
    let g = asset(&store, 1).await;
    assert!(shots.put_shots("not-a-uuid", g, &[]).await.is_err());
    assert!(shots.put_shots(&uuid(1), g, &[shot(5, 10), shot(0, 5)]).await.is_err(), "out of order");
    assert!(shots.put_shots(&uuid(1), g, &[shot(0, 6), shot(5, 10)]).await.is_err(), "overlap");
    assert!(shots.put_shots(&uuid(1), g + 7, &[shot(0, 5)]).await.is_err(), "unknown generation");
    assert_eq!(count(&store, "SELECT count(*) FROM mi.segment").await, 0);
    assert_eq!(shots.put_shots(&uuid(1), g, &[]).await.expect("empty is fine"), 0);
}
