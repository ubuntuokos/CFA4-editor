//! Premiere Pro project reader (P1 of PRPROJ-IMPORT): recognition, bounded unpacking, the object
//! graph and its hostile inputs. Every document here is written by hand; no Adobe content.

use std::io::Write;

use cfa4_interchange::prproj::{self, Graph, MAX_REF_DEPTH};
use cfa4_interchange::{Error, Format, detect, import};
use flate2::Compression;
use flate2::write::GzEncoder;
use proptest::prelude::*;

fn gzip(text: &str) -> Vec<u8> {
    let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(text.as_bytes()).unwrap();
    enc.finish().unwrap()
}

const EMPTY: &str = r#"<?xml version="1.0" encoding="UTF-8" ?><PremiereData Version="3"/>"#;

const SMALL: &str = r#"<?xml version="1.0" encoding="UTF-8" ?>
<PremiereData Version="3">
  <Project ObjectID="1" ClassID="aaaa" Version="1"><RootItem ObjectRef="2"/><Name>Sommer 2026 – 夏</Name></Project>
  <RootItem ObjectID="2" ClassID="bbbb"><Items><Item ObjectRef="3"/><Item ObjectURef="9f1c0000-0000-0000-0000-000000000001"/></Items></RootItem>
  <Clip ObjectID="3" ClassID="cccc"/>
  <Clip ObjectUID="9f1c0000-0000-0000-0000-000000000001" ClassID="cccc"/>
</PremiereData>"#;

#[test]
fn detects_gzip_and_plain_projects() {
    assert_eq!(detect(&gzip(SMALL), None), Some(Format::Prproj));
    assert_eq!(detect(&gzip(SMALL), Some("prproj")), Some(Format::Prproj));
    assert_eq!(detect(SMALL.as_bytes(), None), Some(Format::Prproj));
    assert_eq!(Format::from_extension(".PRPROJ"), Some(Format::Prproj));
    assert!(!Format::Prproj.can_export());
}

#[test]
fn does_not_claim_other_documents() {
    assert_eq!(detect(&gzip("just a compressed note"), None), None);
    assert_eq!(detect(&gzip(r#"<mlt LC_NUMERIC="C"><profile/></mlt>"#), None), None);
    assert_eq!(detect(b"<xmeml version=\"4\"><sequence/></xmeml>", None), Some(Format::Fcp7Xml));
    assert_eq!(detect(&[], None), None);
    assert_eq!(detect(&[0x1f, 0x8b, 0x08], None), None);
}

#[test]
fn empty_project_is_empty_not_a_crash() {
    for bytes in [gzip(EMPTY), EMPTY.as_bytes().to_vec()] {
        assert_eq!(import(&bytes, Format::Prproj, None).unwrap_err(), Error::Empty);
    }
}

#[test]
fn project_with_content_says_it_is_not_readable_yet() {
    let err = import(&gzip(SMALL), Format::Prproj, None).unwrap_err();
    assert!(matches!(err, Error::Other(m) if m.contains("not available yet")));
}

#[test]
fn damaged_input_is_an_error() {
    let good = gzip(SMALL);
    for cut in [0, 1, 3, 10, good.len() / 2, good.len() - 1] {
        assert!(import(&good[..cut], Format::Prproj, None).is_err(), "cut {cut}");
    }
    assert!(import(b"not a project at all", Format::Prproj, None).is_err());
    assert!(import(b"<other/>", Format::Prproj, None).is_err());
    assert!(import(&[0xff, 0xfe, 0x00], Format::Prproj, None).is_err());
}

#[test]
fn compression_bomb_is_refused_before_it_is_allocated() {
    let bomb = gzip(&format!("<PremiereData>{}</PremiereData>", " ".repeat(3 * 1024 * 1024)));
    assert!(bomb.len() < 100_000, "the test input is small: {}", bomb.len());
    let err = prproj::unpack_limited(&bomb, 1024 * 1024).unwrap_err();
    assert!(matches!(&err, Error::Parse { message, .. } if message.contains("larger than")), "{err:?}");
    assert!(prproj::unpack_limited(&bomb, 4 * 1024 * 1024).is_ok());
}

#[test]
fn entity_tricks_are_not_followed() {
    let laughs =
        r#"<?xml version="1.0"?><!DOCTYPE lolz [<!ENTITY a "aaaaaaaaaa"><!ENTITY b "&a;&a;&a;&a;&a;&a;&a;&a;&a;&a;">]><PremiereData>&b;</PremiereData>"#;
    assert!(import(&gzip(laughs), Format::Prproj, None).is_err());
    let external = r#"<?xml version="1.0"?><!DOCTYPE x SYSTEM "file:///etc/passwd"><PremiereData><Name>&xxe;</Name></PremiereData>"#;
    let err = import(external.as_bytes(), Format::Prproj, None).unwrap_err();
    assert!(!format!("{err:?}").contains("root:"));
}

#[test]
fn graph_indexes_objects_and_follows_references() {
    let doc = prproj::parse(SMALL).unwrap();
    let g = Graph::build(&doc).unwrap();
    assert_eq!(g.object_count(), 4);
    assert_eq!(g.dangling_refs(), 0);
    assert_eq!(g.duplicate_ids(), 0);
    let project = g.object("1").unwrap();
    let root_ref = project.children().find(|n| n.has_tag_name("RootItem")).unwrap();
    assert_eq!(g.resolve(root_ref), g.object("2"));
    let reach = g.reachable(project);
    assert_eq!(reach.nodes.len(), 4, "project, root item, and both clips (by id and by UID)");
    assert!(!reach.truncated);
    assert_eq!(g.object_by_uid("9f1c0000-0000-0000-0000-000000000001").map(|n| n.tag_name().name()), Some("Clip"));
}

#[test]
fn reference_cycles_end_the_walk() {
    let text = r#"<PremiereData><A ObjectID="1"><R ObjectRef="2"/></A><B ObjectID="2"><R ObjectRef="1"/><R ObjectRef="2"/></B></PremiereData>"#;
    let doc = prproj::parse(text).unwrap();
    let g = Graph::build(&doc).unwrap();
    let reach = g.reachable(g.object("1").unwrap());
    assert_eq!(reach.nodes.len(), 2);
    assert!(!reach.truncated);
}

#[test]
fn a_very_deep_chain_is_cut_not_followed_forever() {
    let n = MAX_REF_DEPTH + 40;
    let mut text = String::from("<PremiereData>");
    for i in 1..=n {
        text.push_str(&format!(r#"<O ObjectID="{i}"><R ObjectRef="{}"/></O>"#, i + 1));
    }
    text.push_str(&format!(r#"<O ObjectID="{}"/></PremiereData>"#, n + 1));
    let doc = prproj::parse(&text).unwrap();
    let g = Graph::build(&doc).unwrap();
    let reach = g.reachable(g.object("1").unwrap());
    assert!(reach.truncated);
    assert_eq!(reach.nodes.len(), MAX_REF_DEPTH + 1);
}

#[test]
fn dangling_and_duplicate_identifiers_are_counted() {
    let text = r#"<PremiereData><A ObjectID="1"><R ObjectRef="7"/><R ObjectURef="nope"/></A><B ObjectID="1"/></PremiereData>"#;
    let doc = prproj::parse(text).unwrap();
    let g = Graph::build(&doc).unwrap();
    assert_eq!(g.dangling_refs(), 2);
    assert_eq!(g.duplicate_ids(), 1);
    assert_eq!(g.object("1").map(|n| n.tag_name().name()), Some("A"), "the first object keeps the identifier");
}

#[test]
fn names_in_any_script_do_not_matter_to_the_reader() {
    let names = ["日本語のクリップ", "مشروع", "פרויקט", "🎬 take 3", "ß\u{0301}"];
    for name in names {
        let text = format!(r#"<PremiereData><Project ObjectID="1"><Name>{name}</Name></Project></PremiereData>"#);
        let err = import(&gzip(&text), Format::Prproj, None).unwrap_err();
        assert!(matches!(err, Error::Other(_)), "{name}: {err:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = detect(&bytes, Some("prproj"));
        let _ = import(&bytes, Format::Prproj, None);
    }

    #[test]
    fn mutated_projects_never_panic(pos in 0usize..4096, byte in any::<u8>(), cut in 0usize..4096) {
        let mut good = gzip(SMALL);
        let at = pos % good.len();
        good[at] = byte;
        let _ = detect(&good, None);
        let _ = import(&good, Format::Prproj, None);
        let end = cut % (good.len() + 1);
        let _ = import(&good[..end], Format::Prproj, None);
        let mut plain = SMALL.as_bytes().to_vec();
        let at = pos % plain.len();
        plain[at] = byte;
        let _ = import(&plain, Format::Prproj, None);
    }
}
