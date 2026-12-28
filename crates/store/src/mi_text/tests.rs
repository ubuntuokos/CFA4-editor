use cfa4_mi::{ContentHash, HashAlg};

use super::*;
use crate::testdb::{count, setup};

fn uuid(n: u32) -> String {
    format!("0190d000-0000-7000-8000-{n:012x}")
}

fn line(from_s: i64, to_s: i64, text: &str, provenance: Provenance) -> TranscriptLine {
    let tick = |s: i64| Tick(s * 254_016_000_000);
    TranscriptLine { anchor: TimeAnchor::new(tick(from_s), tick(to_s)).expect("anchor"), text: text.into(), lang: Some("hu".into()), speaker: None, provenance }
}

async fn asset(store: &Store, n: u32, path: &str) -> u64 {
    let mi = store.mi();
    let hash = ContentHash { alg: HashAlg::Sha256Sampled1, digest: [u8::try_from(n).unwrap_or(1); 32] };
    mi.register_asset(&uuid(n), Some(&hash), Some(path), None).await.expect("asset");
    mi.begin_generation(&uuid(n)).await.expect("generation")
}

#[tokio::test]
async fn text_is_searchable_only_once_its_generation_is_active() {
    let Some((_db, store)) = setup().await else { return };
    let text = MiText::new(store.clone());
    let g = asset(&store, 1, "/m/a.mov").await;
    let written = text
        .put_transcript(
            &uuid(1),
            g,
            &[line(2, 5, "a kutya a parton fut", Provenance::SourceDerived), line(7, 9, "macska az ablakban", Provenance::AiGenerated)],
        )
        .await
        .expect("put");
    assert_eq!(written, 2);
    assert!(text.search("kutya", 10, None).await.expect("building").is_empty(), "a building generation is not searched (AC-09)");
    assert!(store.mi().activate_generation(&uuid(1), g).await.expect("activate"));
    let hits = text.search("PARTON kutya", 10, None).await.expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].path.as_deref(), hits[0].provenance, hits[0].generation), (Some("/m/a.mov"), Provenance::SourceDerived, g));
    assert_eq!(hits[0].anchor.start().0, 2 * 254_016_000_000, "exact ticks");
    assert_eq!(
        text.search("macska", 10, None).await.expect("machine").first().map(|h| h.provenance),
        Some(Provenance::AiGenerated),
        "machine text stays marked"
    );
    assert!(text.search("kutya macska", 10, None).await.expect("all words").is_empty());
}

#[tokio::test]
async fn a_new_generation_replaces_the_old_text_in_one_step() {
    let Some((_db, store)) = setup().await else { return };
    let text = MiText::new(store.clone());
    let g1 = asset(&store, 1, "/m/a.mov").await;
    text.put_transcript(&uuid(1), g1, &[line(0, 1, "régi szöveg", Provenance::SourceDerived)]).await.expect("g1");
    assert!(store.mi().activate_generation(&uuid(1), g1).await.expect("activate"));
    let g2 = store.mi().begin_generation(&uuid(1)).await.expect("g2");
    text.put_transcript(&uuid(1), g2, &[line(0, 1, "új szöveg", Provenance::Human)]).await.expect("g2 text");
    assert_eq!(text.search("régi", 10, None).await.expect("old").len(), 1, "the old generation stays searchable until the new one is complete");
    assert!(text.search("új", 10, None).await.expect("new").is_empty());
    assert!(store.mi().activate_generation(&uuid(1), g2).await.expect("swap"));
    assert!(text.search("régi", 10, None).await.expect("old gone").is_empty());
    assert_eq!(text.search("új", 10, None).await.expect("new")[0].provenance, Provenance::Human);
    // a finished generation is never written again
    assert!(text.put_transcript(&uuid(1), g1, &[line(0, 1, "késő", Provenance::Human)]).await.is_err(), "retired");
    assert!(text.put_transcript(&uuid(1), g2, &[line(0, 1, "késő", Provenance::Human)]).await.is_err(), "active");
    assert!(text.put_transcript(&uuid(1), 99, &[line(0, 1, "x", Provenance::Human)]).await.is_err(), "unknown");
}

#[tokio::test]
async fn results_follow_path_and_time_order_and_can_be_narrowed() {
    let Some((_db, store)) = setup().await else { return };
    let text = MiText::new(store.clone());
    let gb = asset(&store, 2, "/m/b.mov").await;
    let ga = asset(&store, 1, "/m/a.mov").await;
    text.put_transcript(&uuid(2), gb, &[line(1, 2, "közös szó", Provenance::Human)]).await.expect("b");
    text.put_transcript(&uuid(1), ga, &[line(8, 9, "közös szó", Provenance::Human), line(3, 4, "közös szó", Provenance::Human)]).await.expect("a");
    store.mi().activate_generation(&uuid(2), gb).await.expect("b on");
    store.mi().activate_generation(&uuid(1), ga).await.expect("a on");
    let all = text.search("közös", 10, None).await.expect("all");
    assert_eq!(
        all.iter().map(|h| (h.path.as_deref().unwrap_or(""), h.anchor.start().0 / 254_016_000_000)).collect::<Vec<_>>(),
        vec![("/m/a.mov", 3), ("/m/a.mov", 8), ("/m/b.mov", 1)]
    );
    assert_eq!(text.search("közös", 1, None).await.expect("limit").len(), 1);
    assert_eq!(text.search("közös", 10, Some("/m/b.mov")).await.expect("path").len(), 1);
}

#[tokio::test]
async fn deleting_an_asset_removes_its_text_and_hostile_input_is_refused() {
    let Some((_db, store)) = setup().await else { return };
    let text = MiText::new(store.clone());
    let g = asset(&store, 1, "/m/a.mov").await;
    text.put_transcript(&uuid(1), g, &[line(0, 1, "törlendő", Provenance::Human)]).await.expect("put");
    assert_eq!(count(&store, "SELECT count(*) FROM mi.transcript").await, 1);
    let client = store.client().await.expect("client");
    client.execute("DELETE FROM mi.asset WHERE id = $1::text::uuid", &[&uuid(1)]).await.expect("delete");
    assert_eq!(
        count(&store, "SELECT count(*) FROM mi.transcript").await + count(&store, "SELECT count(*) FROM mi.segment").await,
        0,
        "text and segments go with the asset"
    );
    // hostile input
    let empty = TranscriptLine { text: String::new(), ..line(0, 1, "x", Provenance::Human) };
    assert!(text.put_transcript(&uuid(1), g, &[empty]).await.is_err());
    let nul = TranscriptLine { text: "a\0b".into(), ..line(0, 1, "x", Provenance::Human) };
    assert!(text.put_transcript(&uuid(1), g, &[nul]).await.is_err());
    let short_lang = TranscriptLine { lang: Some("h".into()), ..line(0, 1, "x", Provenance::Human) };
    assert!(text.put_transcript(&uuid(1), g, &[short_lang]).await.is_err());
    assert!(text.put_transcript("nope", g, &[]).await.is_err());
    let many: Vec<TranscriptLine> = (0..=MAX_LINES).map(|_| line(0, 1, "x", Provenance::Human)).collect();
    assert!(text.put_transcript(&uuid(1), g, &many).await.is_err());
    assert!(text.search("", 10, None).await.is_err());
    assert!(text.search("a", 0, None).await.is_err());
    assert!(text.search("a", MAX_HITS + 1, None).await.is_err());
    assert!(text.search(&"a ".repeat(MAX_WORDS + 1), 10, None).await.is_err());
    assert!(text.search("a", 10, Some("")).await.is_err());
}

#[tokio::test]
async fn hungarian_text_is_found_without_its_accents_when_unaccent_is_there() {
    let Some((_db, store)) = setup().await else { return };
    let text = MiText::new(store.clone());
    let g = asset(&store, 7, "/m/hu.mov").await;
    text.put_transcript(&uuid(7), g, &[line(1, 4, "Árvíztűrő tükörfúrógép a műhelyben", Provenance::SourceDerived)]).await.expect("put");
    assert!(store.mi().activate_generation(&uuid(7), g).await.expect("activate"));
    let exact = text.search("árvíztűrő", 10, None).await.expect("exact");
    assert_eq!(exact.len(), 1, "the exact form is always found");
    let client = store.client().await.expect("client");
    let lexical: bool = client
        .query_one(
            "SELECT EXISTS (SELECT 1 FROM pg_ts_config c JOIN pg_namespace n ON n.oid = c.cfgnamespace WHERE n.nspname = 'mi' AND c.cfgname = 'hu')",
            &[],
        )
        .await
        .expect("config")
        .get(0);
    let folded = text.search("ARVIZTURO MUHELYBEN", 10, None).await.expect("folded");
    assert_eq!(folded.len(), usize::from(lexical), "without accents it is found exactly when `mi.hu` exists");
    // a second migration run changes nothing and does not lose the text
    store.migrate().await.expect("migrate again");
    assert_eq!(text.search("árvíztűrő", 10, None).await.expect("after").len(), 1);
}
