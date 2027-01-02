//! Tests of `mi.map` over the demo project and the in-memory index (AC-1, AC-2, AC-3 of
//! CFA4-KATOPSIS-ADAPTATION-001).

use std::sync::Arc;

use cfa4_mi::{IndexPriority, MediaIndex, MemoryIndex, Provenance, SegmentKind, TimeAnchor};
use cfa4_project::{ItemId, MediaRef};
use cfa4_time::{TICKS_PER_SECOND, Tick};
use serde_json::{Value, json};

use crate::Session;

fn anchor(from_ticks: i64, to_ticks: i64) -> TimeAnchor {
    TimeAnchor::new(Tick(from_ticks), Tick(to_ticks)).expect("anchor")
}

/// The demo project with the media behind its first clip turned into a real file, which the
/// index knows with one scene, one shot and one spoken line.
struct Fixture {
    s: Session,
    index: Arc<MemoryIndex>,
    dir: std::path::PathBuf,
    path: String,
    item: ItemId,
    clip: u64,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn fixture(name: &str) -> Fixture {
    let dir = std::env::temp_dir().join(format!("cfa4-mi-map-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let file = dir.join("a.mov");
    std::fs::write(&file, b"x").expect("file");
    let path = file.to_string_lossy().into_owned();

    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).expect("demo");
    let seq = s.active_sequence().expect("sequence");
    let clip = seq.video_tracks.iter().flat_map(|t| t.items.iter()).next().expect("clip");
    let (item, clip_id, src) = (clip.item, clip.id.0, clip.source_in.0);
    Arc::make_mut(&mut s.project).item_mut(item).expect("item").as_media_mut().expect("media").media = MediaRef::File { path: path.clone() };

    let index = Arc::new(MemoryIndex::new());
    index.request_index(&path, IndexPriority::Requested).expect("index");
    index.add_segment(&path, SegmentKind::Scene, anchor(src, src + 2 * TICKS_PER_SECOND), Provenance::MachineExtracted).expect("scene");
    index.add_text(&path, anchor(src + TICKS_PER_SECOND / 2, src + TICKS_PER_SECOND), "Jó napot", Provenance::AiGenerated).expect("text");
    s.set_media_index(index.clone());
    Fixture { s, index, dir, path, item, clip: clip_id }
}

fn map(s: &mut Session, params: Value) -> Value {
    s.execute("mi.map", params).expect("map")
}

fn of_type<'a>(v: &'a Value, kind: &str) -> Vec<&'a Value> {
    v["entities"].as_array().expect("entities").iter().filter(|e| e["type"] == kind).collect()
}

fn relations<'a>(v: &'a Value, kind: &str) -> Vec<&'a Value> {
    v["relations"].as_array().expect("relations").iter().filter(|r| r["type"] == kind).collect()
}

/// AC-1: the same input gives the same map, every entity has an id and a provenance.
#[test]
fn the_same_input_gives_the_same_map_with_ids_and_provenance() {
    let mut f = fixture("same");
    let first = map(&mut f.s, json!({"limit": 1000}));
    assert_eq!(first, map(&mut f.s, json!({"limit": 1000})));
    let entities = first["entities"].as_array().expect("entities");
    assert!(entities.iter().all(|e| e["id"].as_str().is_some_and(|i| !i.is_empty()) && e["provenance"].as_str().is_some()), "{first}");
    let mut ids: Vec<&str> = entities.iter().filter_map(|e| e["id"].as_str()).collect();
    ids.sort_unstable();
    let n = ids.len();
    ids.dedup();
    assert_eq!(ids.len(), n, "ids are unique");
    assert!(f.s.journal.iter().all(|(id, _)| id != "mi.map"), "reading the map is not an edit");
}

/// AC-2: every relation ends at entities of the map, and temporal ones carry exact ranges.
#[test]
fn every_relation_is_traceable() {
    let mut f = fixture("trace");
    let v = map(&mut f.s, json!({"limit": 1000}));
    let ids: Vec<&str> = v["entities"].as_array().expect("entities").iter().filter_map(|e| e["id"].as_str()).collect();
    for r in v["relations"].as_array().expect("relations") {
        assert!(ids.contains(&r["from"].as_str().expect("from")) && ids.contains(&r["to"].as_str().expect("to")), "{r}");
    }
    let node = format!("item:{}", f.item.0);
    let spoken = relations(&v, "transcribed_from");
    assert_eq!(spoken.len(), 1);
    assert_eq!(spoken[0]["to"], node.as_str());
    assert_eq!(spoken[0]["range"]["timeBase"], "media");
    let overlap = relations(&v, "overlaps");
    assert_eq!(overlap.len(), 1, "scene and speech overlap");
    assert_eq!(overlap[0]["range"]["end"].as_i64().zip(overlap[0]["range"]["start"].as_i64()).map(|(e, s)| e - s), Some(TICKS_PER_SECOND / 2));
    assert!(!relations(&v, "placed_on_timeline").is_empty() && !relations(&v, "contains").is_empty());
}

#[test]
fn without_an_index_or_with_a_dead_one_the_project_part_is_answered() {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).expect("demo");
    let v = map(&mut s, json!({}));
    assert_eq!(v["index"]["available"], false);
    assert!(!of_type(&v, "sequence").is_empty() && !of_type(&v, "clip").is_empty() && of_type(&v, "segment").is_empty(), "{v}");
}

/// AC-3: a missing or rewritten file changes only what depends on it.
#[test]
fn a_missing_or_changed_file_touches_only_its_dependents() {
    let mut f = fixture("change");
    let before = map(&mut f.s, json!({"limit": 1000}));
    assert_eq!(of_type(&before, "segment").len(), 2);

    std::fs::remove_file(&f.path).expect("remove");
    let gone = map(&mut f.s, json!({"limit": 1000}));
    let node = format!("item:{}", f.item.0);
    let media = gone["entities"].as_array().expect("e").iter().find(|e| e["id"] == node.as_str()).expect("media");
    assert_eq!((media["missing"].as_bool(), media["active"].as_bool()), (Some(true), Some(false)));
    assert!(of_type(&gone, "segment").iter().all(|x| x["active"] == false), "the index rows stay but are not active");
    let others = |v: &Value| {
        v["entities"]
            .as_array()
            .expect("e")
            .iter()
            .filter(|e| e["id"] != node.as_str() && e["type"] != "segment" && e["type"] != "clip")
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(others(&before), others(&gone), "independent entities are unchanged");

    f.index.forget(&f.path);
    let rewritten = map(&mut f.s, json!({"limit": 1000}));
    assert!(of_type(&rewritten, "segment").is_empty(), "the old content's rows are not shown for the new file");
}

#[test]
fn clip_sequence_and_scene_scopes_keep_to_their_part() {
    let mut f = fixture("scope");
    let clip = map(&mut f.s, json!({"scope": "clip", "target": f.clip, "limit": 1000}));
    assert_eq!(of_type(&clip, "clip").len(), 1);
    assert_eq!(of_type(&clip, "media").len(), 1);
    assert_eq!(of_type(&clip, "segment").len(), 2);

    let seq = map(&mut f.s, json!({"scope": "sequence", "limit": 1000}));
    assert_eq!(of_type(&seq, "sequence").len(), 1);
    let none = map(&mut f.s, json!({"scope": "sequence", "from": 1_000_000 * TICKS_PER_SECOND, "limit": 1000}));
    assert!(of_type(&none, "clip").is_empty() && of_type(&none, "segment").is_empty());

    let scene_id = of_type(&clip, "segment").iter().find(|x| x["kind"] == "scene").and_then(|x| x["id"].as_str()).expect("scene").to_owned();
    let scene = map(&mut f.s, json!({"scope": "scene", "target": scene_id, "limit": 1000}));
    assert_eq!(of_type(&scene, "segment").len(), 2);
    assert!(of_type(&scene, "clip").iter().any(|c| c["id"] == format!("clip:{}", f.clip).as_str()));
}

#[test]
fn paging_returns_every_entity_and_relation_once() {
    let mut f = fixture("page");
    let all = map(&mut f.s, json!({"limit": 1000}));
    let (mut entities, mut rels, mut offset) = (Vec::new(), 0, 0u64);
    loop {
        let page = map(&mut f.s, json!({"limit": 3, "offset": offset}));
        entities.extend(page["entities"].as_array().expect("e").clone());
        rels += page["relations"].as_array().expect("r").len();
        match page["nextOffset"].as_u64() {
            Some(next) => offset = next,
            None => break,
        }
    }
    assert_eq!(Some(&entities), all["entities"].as_array());
    assert_eq!(Some(rels), all["relations"].as_array().map(Vec::len));
}

#[test]
fn filters_and_bad_parameters() {
    let mut f = fixture("filter");
    let ai = map(&mut f.s, json!({"provenance": "AI_GENERATED", "limit": 1000}));
    assert!(ai["entities"].as_array().is_some_and(|e| e.len() == 1 && e[0]["kind"] == "speech"), "{ai}");
    let only = map(&mut f.s, json!({"relation": "overlaps", "limit": 1000}));
    assert!(only["relations"].as_array().is_some_and(|r| r.iter().all(|x| x["type"] == "overlaps")));
    for bad in [
        json!({"scope": "bin"}),
        json!({"scope": "clip"}),
        json!({"scope": "clip", "target": 999_999}),
        json!({"scope": "scene", "target": "nope"}),
        json!({"scope": "sequence", "target": "x"}),
        json!({"target": {}}),
        json!({"from": 1}),
        json!({"scope": "sequence", "from": 5, "to": 5}),
        json!({"scope": "sequence", "from": -1}),
        json!({"limit": 0}),
        json!({"limit": 100_000}),
        json!({"provenance": "VERIFIED"}),
    ] {
        assert!(f.s.execute("mi.map", bad.clone()).is_err(), "{bad}");
    }
}
