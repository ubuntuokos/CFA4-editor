use serde_json::{Value, json};

use crate::Session;
use cfa4_project::{ItemId, Retrieval};

fn demo() -> (Session, ItemId) {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let q = s.active_sequence().unwrap();
    let item = q.audio_tracks[0].items[0].item;
    (s, item)
}

fn file(name: &str, content: &str) -> String {
    let dir = std::env::temp_dir().join(format!("cfa4-ext-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join(name);
    std::fs::write(&p, content).unwrap();
    p.to_string_lossy().into_owned()
}

const SRT: &str = "1\n00:00:00,500 --> 00:00:02,000\nHello there\n\n2\n00:00:02,500 --> 00:00:04,000\nSecond\n";

#[test]
fn srt_import_makes_a_track_and_one_record_in_one_undo_step() {
    let (mut s, _) = demo();
    let undo_before = s.history.undo.len();
    let r = s.execute("external.import", json!({"path": file("talk.srt", SRT)})).unwrap();
    assert_eq!(r["provider"], "file:srt");
    assert_eq!(s.history.undo.len(), undo_before + 1, "one undo step");
    let seq = ItemId(r["item"].as_u64().unwrap());
    let rec = &s.project.external[&seq][0];
    assert_eq!(rec.provider, "file:srt");
    assert_eq!(rec.content_sha256.len(), 64);
    assert!(matches!(&rec.retrieval, Retrieval::UserFile { file_name } if file_name == "talk.srt"), "no folder path is stored");
    assert!(s.active_sequence().unwrap().caption_tracks.iter().any(|t| t.name == "talk"));
    s.execute("edit.undo", json!({})).unwrap();
    assert!(s.project.external.is_empty(), "undo takes the record with the track");
}

#[test]
fn transcript_json_sets_the_transcript_and_a_record() {
    let (mut s, item) = demo();
    let t = r#"{"language":"en","speakers":["Ann"],"words":[{"text":"Hello","start":0.2,"end":0.5,"speaker":0},{"text":"world","start":0.6,"end":1.0}]}"#;
    let r = s.execute("external.import", json!({"path": file("t.json", t), "item": item.0})).unwrap();
    assert_eq!(r["words"], 2);
    let (root, _, _) = s.project.resolve_media(item).unwrap();
    assert_eq!(s.project.transcripts[&root].words.len(), 2);
    assert_eq!(s.project.external[&root][0].provider, "file:transcript-json");
    assert_eq!(s.project.external[&root][0].fields["language"], "en");
    // the same file again is revision 2
    let r = s.execute("external.import", json!({"path": file("t.json", t), "item": item.0})).unwrap();
    assert_eq!(r["revision"], 2);
}

#[test]
fn oembed_json_keeps_only_the_allowed_fields_and_never_html() {
    let (mut s, item) = demo();
    let j = r#"{"version":"1.0","type":"video","title":"A film","html":"<iframe src=x></iframe>","author_name":"Ann","author_url":"http://insecure.example/","thumbnail_url":"https://img.example/t.jpg","width":640,"secret":"x"}"#;
    s.execute("external.import", json!({"path": file("o.json", j), "item": item.0})).unwrap();
    let rec = &s.project.external[&item][0];
    assert_eq!(rec.fields["title"], "A film");
    assert_eq!(rec.fields["width"], "640");
    assert!(!rec.fields.contains_key("html") && !rec.fields.contains_key("secret"));
    assert!(!rec.fields.contains_key("author_url"), "a URL that is not https is dropped");
    assert!(rec.fields.contains_key("thumbnail_url"));
    let l = s.execute("external.list", json!({"item": item.0})).unwrap();
    assert_eq!(l["items"][0]["records"].as_array().unwrap().len(), 1);
}

#[test]
fn hostile_files_are_refused_and_change_nothing() {
    let (mut s, item) = demo();
    let undo = s.history.undo.len();
    let cases: Vec<(&str, String, bool)> = vec![
        ("a.txt", "x".into(), true),
        ("b.json", "not json".into(), true),
        ("c.json", "[1,2]".into(), true),
        ("d.json", r#"{"foo":1}"#.into(), true),
        ("e.json", r#"{"version":"2.0","type":"video"}"#.into(), true),
        ("f.json", r#"{"version":"1.0","type":"movie"}"#.into(), true),
        ("g.json", r#"{"words":[{"text":"a","start":-1,"end":1}]}"#.into(), true),
        ("h.json", r#"{"words":[{"text":"a","start":1e308,"end":1e308}]}"#.into(), true),
        ("i.json", r#"{"words":[{"text":"a","start":0,"end":1,"speaker":99999}]}"#.into(), true),
        ("j.json", r#"{"words":[]}"#.into(), true),
        ("k.json", r#"{"words":[{"start":0,"end":1}]}"#.into(), true),
    ];
    for (name, content, _) in cases {
        let r = s.execute("external.import", json!({"path": file(name, &content), "item": item.0}));
        assert!(r.is_err(), "{name} must be refused");
    }
    assert!(s.execute("external.import", json!({"path": file("l.json", r#"{"words":[{"text":"a","start":0,"end":1}]}"#)})).is_err(), "needs an item");
    assert!(s.execute("external.import", json!({"path": file("m.json", r#"{"version":"1.0","type":"link"}"#), "item": 987654321u64})).is_err());
    assert!(s.execute("external.import", json!({"path": "/nonexistent/none.srt"})).is_err());
    assert_eq!(s.history.undo.len(), undo, "nothing changed");
    assert!(s.project.external.is_empty());
    let _: Value = s.execute("external.list", json!({})).unwrap();
}

#[test]
fn external_import_is_registered_in_the_file_menu() {
    let mut s = Session::default();
    let list = s.execute("command.list", json!({})).unwrap();
    let rows = list.as_array().expect("command.list array");
    let import_cmd = rows.iter().find(|c| c["id"] == "external.import").expect("external.import command");
    assert_eq!(import_cmd["menu"], json!(["File"]));
    let list_cmd = rows.iter().find(|c| c["id"] == "external.list").expect("external.list command");
    assert_eq!(list_cmd["menu"], json!([]));
}
