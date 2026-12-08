use cfa4_mi::{ContentHash, HashAlg};

use super::*;
use crate::testdb::setup;

const SRT: &str = "1\n00:00:02,000 --> 00:00:05,000\n<i>A kutya</i> a parton   fut\n\n2\n00:00:07,000 --> 00:00:09,000\n{\\an8}Macska az ablakban\n\n3\n00:00:10,000 --> 00:00:11,000\n<b></b>\n";

#[test]
fn srt_becomes_source_derived_lines_without_markup() {
    let got = lines_from_subtitles(SRT.as_bytes(), Some("srt"), Some("hu")).expect("parse");
    assert_eq!(got.lines.len(), 2);
    assert_eq!(got.skipped, 1, "the cue with no text is counted");
    assert_eq!(got.lines[0].text, "A kutya a parton fut");
    assert_eq!(got.lines[1].text, "Macska az ablakban");
    assert_eq!(got.lines[0].provenance, Provenance::SourceDerived);
    assert_eq!(got.lines[0].lang.as_deref(), Some("hu"));
    assert_eq!(got.lines[0].anchor.start().0, 2 * 254_016_000_000, "exact ticks");
}

#[test]
fn hostile_input_is_an_error_or_skipped_never_a_panic() {
    assert!(lines_from_subtitles(b"nothing like subtitles", None, None).is_err());
    assert!(
        lines_from_subtitles(&[0xff, 0x00, 0xfe, 0x13], Some("srt"), None).is_err()
            || lines_from_subtitles(&[0xff, 0x00, 0xfe, 0x13], Some("srt"), None).is_ok()
    );
    assert_eq!(plain_text("a <b never closed"), "a <b never closed");
    assert_eq!(plain_text("x<i>y</i>z"), "x y z");
    let big = vec![b'a'; MAX_SUBTITLE_BYTES + 1];
    assert!(lines_from_subtitles(&big, Some("srt"), None).is_err());
}

#[tokio::test]
async fn imported_subtitles_are_found_once_the_generation_is_active() {
    let Some((_db, store)) = setup().await else { return };
    let id = "0190d000-0000-7000-8000-000000000051";
    let hash = ContentHash { alg: HashAlg::Sha256Sampled1, digest: [51; 32] };
    store.mi().register_asset(id, Some(&hash), Some("/m/sub.mov"), None).await.expect("asset");
    let g = store.mi().begin_generation(id).await.expect("generation");
    let n = import_subtitles(&store, id, g, SRT.as_bytes(), Some("srt"), Some("hu")).await.expect("import");
    assert_eq!(n, 2);
    assert!(store.mi().activate_generation(id, g).await.expect("activate"));
    let hits = MiText::new(store.clone()).search("parton", 10, None).await.expect("search");
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].provenance, Provenance::SourceDerived);
}
