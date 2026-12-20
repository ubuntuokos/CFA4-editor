//! F1 acceptance: a valid recipe imports, a bad one is rejected with a stable class and code, and a
//! rejection never changes the registry.

use cfa4_recipe::artifact::ApprovalStatus;
use cfa4_recipe::error::ErrorClass;
use cfa4_recipe::fsload::{check_relative_path, load_dir};
use cfa4_recipe::limits::*;
use cfa4_recipe::{ImportOutcome, Registry, parse_recipe};
use serde_json::{Value, json};

const SEC: i64 = cfa4_time::TICKS_PER_SECOND;

fn recipe_json(id: &str) -> Value {
    json!({
        "schema_version": 1,
        "id": id,
        "name": "Soft title rise",
        "category": "typography",
        "summary": "A title rises into place while it fades in.",
        "tags": ["title", "rise", "fade"],
        "duration": 2 * SEC,
        "parameters": [
            { "name": "distance", "label": "Rise distance", "kind": { "type": "number", "min": 0.0, "max": 500.0, "default": 80.0 } },
            { "name": "style", "label": "Look", "kind": { "type": "choice", "options": ["soft", "snappy"], "default": "soft" } }
        ],
        "steps": [
            { "target": "title", "start": 0, "duration": SEC, "property": "position_y",
              "keys": [ { "at": 0, "value": { "param": "distance" } }, { "at": SEC, "value": 0.0, "easing": "ease_out" } ] },
            { "target": "title", "start": 0, "duration": SEC, "property": "opacity",
              "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0 } ] }
        ],
        "license": { "spdx": "LicenseRef-CFA4-Own", "source": "Written for CFA4" },
        "provenance": { "origin": "own", "author": "CFA4 contributors" }
    })
}

fn bytes(v: &Value) -> Vec<u8> {
    serde_json::to_vec(v).unwrap()
}

fn expect_err(v: &Value, class: ErrorClass, code: &str) {
    let e = parse_recipe(&bytes(v)).unwrap_err();
    assert_eq!((e.class, e.code), (class, code), "got {e}");
}

#[test]
fn valid_recipe_parses_and_imports() {
    let mut reg = Registry::new();
    let out = reg.import_bytes(&bytes(&recipe_json("soft-title-rise"))).unwrap();
    let ImportOutcome::Added(meta) = out else { panic!("expected Added, got {out:?}") };
    assert_eq!((meta.version, meta.parent, meta.approval), (1, None, ApprovalStatus::Draft));
    assert_eq!(meta.content_hash.len(), 64);
    assert_eq!(reg.len(), 1);
}

#[test]
fn same_content_is_unchanged_and_changed_content_is_a_new_version() {
    let mut reg = Registry::new();
    let v1 = recipe_json("soft-title-rise");
    reg.import_bytes(&bytes(&v1)).unwrap();
    assert!(matches!(reg.import_bytes(&bytes(&v1)).unwrap(), ImportOutcome::Unchanged(m) if m.version == 1));
    let mut v2 = v1.clone();
    v2["summary"] = json!("Changed text.");
    let ImportOutcome::NewVersion(m) = reg.import_bytes(&bytes(&v2)).unwrap() else { panic!() };
    assert_eq!((m.version, m.parent), (2, Some(1)));
    // Going back to the first content is version 3, not a no-op.
    let ImportOutcome::NewVersion(m) = reg.import_bytes(&bytes(&v1)).unwrap() else { panic!() };
    assert_eq!((m.version, m.parent), (3, Some(2)));
    assert_eq!(reg.versions("soft-title-rise").len(), 3);
    assert_eq!(reg.len(), 1);
}

#[test]
fn identical_content_under_another_id_is_rejected_as_duplicate() {
    let mut reg = Registry::new();
    reg.import_bytes(&bytes(&recipe_json("soft-title-rise"))).unwrap();
    let e = reg.import_bytes(&bytes(&recipe_json("other-id"))).unwrap_err();
    assert_eq!((e.class, e.code), (ErrorClass::Duplicate, "RECIPE_DUPLICATE_CONTENT"));
    assert_eq!(reg.len(), 1);
    assert!(reg.latest("other-id").is_none());
    // Different content under the other id is fine.
    let mut v = recipe_json("other-id");
    v["summary"] = json!("A different text.");
    assert!(matches!(reg.import_bytes(&bytes(&v)).unwrap(), ImportOutcome::Added(_)));
}

#[test]
fn tag_order_does_not_change_identity() {
    let mut a = recipe_json("t");
    let mut b = recipe_json("t");
    a["tags"] = json!(["a", "b", "b"]);
    b["tags"] = json!(["b", "a"]);
    let mut reg = Registry::new();
    reg.import_bytes(&bytes(&a)).unwrap();
    assert!(matches!(reg.import_bytes(&bytes(&b)).unwrap(), ImportOutcome::Unchanged(_)));
}

#[test]
fn rejections_have_stable_class_and_code() {
    // size and depth
    let big = vec![b' '; MAX_RECIPE_BYTES + 1];
    assert_eq!(parse_recipe(&big).unwrap_err().code, "RECIPE_FILE_TOO_LARGE");
    let deep = format!("{}1{}", "[".repeat(MAX_DEPTH + 1), "]".repeat(MAX_DEPTH + 1));
    assert_eq!(parse_recipe(deep.as_bytes()).unwrap_err().class, ErrorClass::TooDeep);
    // syntax
    assert_eq!(parse_recipe(b"{\"id\":").unwrap_err().class, ErrorClass::Syntax);
    assert_eq!(parse_recipe(&[0xff, 0xfe, 0x00]).unwrap_err().code, "RECIPE_NOT_UTF8");
    // schema
    let mut v = recipe_json("x");
    v["surprise"] = json!(1);
    expect_err(&v, ErrorClass::Schema, "RECIPE_SCHEMA");
    let mut v = recipe_json("x");
    v["duration"] = json!("long");
    expect_err(&v, ErrorClass::Schema, "RECIPE_SCHEMA");
    let mut v = recipe_json("x");
    v["schema_version"] = json!(4);
    expect_err(&v, ErrorClass::Schema, "RECIPE_SCHEMA_VERSION");
    // semantic
    let mut v = recipe_json("Bad Id");
    expect_err(&v, ErrorClass::Semantic, "RECIPE_ID_INVALID");
    v = recipe_json("x");
    v["duration"] = json!(0);
    expect_err(&v, ErrorClass::Semantic, "RECIPE_DURATION_RANGE");
    v = recipe_json("x");
    v["steps"][0]["keys"][1]["at"] = json!(0);
    expect_err(&v, ErrorClass::Semantic, "RECIPE_KEY_ORDER");
    v = recipe_json("x");
    v["steps"][0]["keys"][1]["at"] = json!(2 * SEC);
    expect_err(&v, ErrorClass::Semantic, "RECIPE_KEY_TIME");
    v = recipe_json("x");
    v["steps"][0]["start"] = json!(SEC + 1);
    expect_err(&v, ErrorClass::Semantic, "RECIPE_STEP_OUTSIDE");
    v = recipe_json("x");
    v["steps"][0]["start"] = json!(i64::MAX);
    expect_err(&v, ErrorClass::Semantic, "RECIPE_STEP_TIME");
    v = recipe_json("x");
    v["steps"][1]["keys"][0]["value"] = json!(2.0);
    expect_err(&v, ErrorClass::Semantic, "RECIPE_VALUE_RANGE");
    v = recipe_json("x");
    v["steps"][0]["keys"][0]["value"] = json!({"param": "ghost"});
    expect_err(&v, ErrorClass::Semantic, "RECIPE_PARAM_UNKNOWN");
    v = recipe_json("x");
    v["steps"][0]["keys"][0]["value"] = json!({"param": "style"});
    expect_err(&v, ErrorClass::Semantic, "RECIPE_PARAM_TYPE");
    v = recipe_json("x");
    v["parameters"][0]["kind"]["max"] = json!(1.0e9);
    expect_err(&v, ErrorClass::Semantic, "RECIPE_PARAM_RANGE");
    v = recipe_json("x");
    v["parameters"][1]["kind"]["default"] = json!("loud");
    expect_err(&v, ErrorClass::Semantic, "RECIPE_PARAM_CHOICES");
    v = recipe_json("x");
    let step = v["steps"][1].clone();
    v["steps"].as_array_mut().unwrap().push(step);
    expect_err(&v, ErrorClass::Semantic, "RECIPE_NONDETERMINISTIC_OVERLAP");
    v = recipe_json("x");
    v["name"] = json!("bad\u{0007}name");
    expect_err(&v, ErrorClass::Semantic, "RECIPE_TEXT_CONTROL");
}

#[test]
fn licences_are_checked() {
    for spdx in ["CC-BY-NC-4.0", "AGPL-3.0-only", "GPL-2.0-only", "Proprietary", ""] {
        let mut v = recipe_json("x");
        v["license"]["spdx"] = json!(spdx);
        expect_err(&v, ErrorClass::Licence, "RECIPE_LICENSE_REJECTED");
    }
    let mut v = recipe_json("x");
    v["license"] = json!({ "spdx": "CC-BY-4.0", "source": "somewhere" });
    expect_err(&v, ErrorClass::Licence, "RECIPE_ATTRIBUTION_MISSING");
    v["license"]["attribution"] = json!("Jane Doe, CC BY 4.0");
    assert!(parse_recipe(&bytes(&v)).is_ok());
}

#[test]
fn a_rejected_import_leaves_the_registry_unchanged() {
    let mut reg = Registry::new();
    reg.import_bytes(&bytes(&recipe_json("soft-title-rise"))).unwrap();
    let before: Vec<_> = reg.versions("soft-title-rise").iter().map(|e| e.meta.clone()).collect();
    let hits_before = reg.search("title", 10);
    for bad in [
        b"{".to_vec(),
        vec![b'x'; MAX_RECIPE_BYTES + 5],
        bytes(&{
            let mut v = recipe_json("soft-title-rise");
            v["license"]["spdx"] = json!("CC-BY-NC-4.0");
            v
        }),
    ] {
        assert!(reg.import_bytes(&bad).is_err());
    }
    let after: Vec<_> = reg.versions("soft-title-rise").iter().map(|e| e.meta.clone()).collect();
    assert_eq!(before, after);
    assert_eq!(reg.len(), 1);
    assert_eq!(hits_before, reg.search("title", 10));
}

#[test]
fn search_ranks_filters_and_handles_odd_queries() {
    let mut reg = Registry::new();
    for (id, name, tags) in [("rise", "Title rise", vec!["title"]), ("pop", "Pop in", vec!["title", "bounce"]), ("zoom", "Slow zoom", vec!["camera"])] {
        let mut v = recipe_json(id);
        v["name"] = json!(name);
        v["tags"] = json!(tags);
        v["summary"] = json!(format!("{name} summary"));
        // the free text also finds the slot names (J-5): keep them out of the ranking this test checks
        for step in v["steps"].as_array_mut().unwrap() {
            step["target"] = json!("layer");
        }
        reg.import_bytes(&bytes(&v)).unwrap();
    }
    let ids = |q: &str| reg.search(q, 10).into_iter().map(|h| h.id).collect::<Vec<_>>();
    assert_eq!(ids("title"), vec!["rise", "pop"]); // name weight beats tag weight
    assert_eq!(ids("tit ri"), vec!["rise"]); // prefixes, all tokens
    assert_eq!(ids("zoo"), vec!["zoom"]);
    assert_eq!(ids("camera title"), Vec::<String>::new());
    assert!(ids("").is_empty());
    assert!(ids("   !!! ").is_empty());
    assert!(reg.search(&"a ".repeat(10_000), 10).len() <= 10);
    assert!(reg.search("title", 0).is_empty());
}

#[test]
fn approval_transitions_and_visibility() {
    let mut reg = Registry::new();
    reg.import_bytes(&bytes(&recipe_json("a"))).unwrap();
    assert!(reg.set_approval("a", 1, ApprovalStatus::Approved).is_err(), "Draft cannot jump to Approved");
    reg.set_approval("a", 1, ApprovalStatus::PendingReview).unwrap();
    reg.set_approval("a", 1, ApprovalStatus::Approved).unwrap();
    // A new version supersedes the approved one.
    let mut v2 = recipe_json("a");
    v2["summary"] = json!("new");
    reg.import_bytes(&bytes(&v2)).unwrap();
    assert_eq!(reg.get("a", 1).unwrap().meta.approval, ApprovalStatus::Superseded);
    // Quarantine hides it from search and is final.
    reg.set_approval("a", 2, ApprovalStatus::Quarantined).unwrap();
    assert!(reg.search("title", 10).is_empty());
    assert!(reg.set_approval("a", 2, ApprovalStatus::Draft).is_err());
    assert_eq!(reg.set_approval("a", 9, ApprovalStatus::Draft).unwrap_err().code, "RECIPE_NOT_FOUND");
}

#[test]
fn registry_capacity_is_bounded() {
    let mut reg = Registry::new();
    for n in 0..MAX_VERSIONS {
        let mut v = recipe_json("a");
        v["summary"] = json!(format!("version {n}"));
        reg.import_bytes(&bytes(&v)).unwrap();
    }
    let mut v = recipe_json("a");
    v["summary"] = json!("one too many");
    assert_eq!(reg.import_bytes(&bytes(&v)).unwrap_err().code, "RECIPE_TOO_MANY_VERSIONS");
    assert_eq!(reg.versions("a").len(), MAX_VERSIONS);
}

#[test]
fn mutated_input_never_panics_and_good_results_stay_valid() {
    let base = bytes(&recipe_json("soft-title-rise"));
    let mut reg = Registry::new();
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for round in 0..4000 {
        let mut b = base.clone();
        match round % 4 {
            0 => {
                let i = (next() as usize) % b.len();
                b[i] ^= 1 << (next() % 8);
            }
            1 => b.truncate((next() as usize) % b.len()),
            2 => {
                let i = (next() as usize) % b.len();
                b.insert(i, (next() & 0xff) as u8);
            }
            _ => {
                let (i, j) = ((next() as usize) % b.len(), (next() as usize) % b.len());
                b.swap(i, j);
            }
        }
        let before = reg.len();
        match reg.import_bytes(&b) {
            Ok(_) => {}
            Err(_) => assert_eq!(reg.len(), before),
        }
    }
    // Everything that got in is valid and findable.
    for id in reg.ids().map(str::to_string).collect::<Vec<_>>() {
        let e = reg.latest(&id).unwrap();
        assert!(cfa4_recipe::validate::validate(&e.recipe).is_ok());
    }
}

fn scratch(name: &str) -> std::path::PathBuf {
    let d = std::env::temp_dir().join(format!("cfa4-recipe-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn folder_load_skips_bad_files_and_never_follows_symlinks() {
    let d = scratch("load");
    std::fs::write(d.join("good.json"), bytes(&recipe_json("good"))).unwrap();
    std::fs::write(d.join("bad.json"), b"{ not json").unwrap();
    std::fs::write(d.join("notes.txt"), b"ignored").unwrap();
    std::fs::write(d.join("huge.json"), vec![b' '; MAX_RECIPE_BYTES + 10]).unwrap();
    std::fs::create_dir_all(d.join("sub")).unwrap();
    let mut inner = recipe_json("inner");
    inner["summary"] = json!("A different text.");
    std::fs::write(d.join("sub").join("inner.json"), bytes(&inner)).unwrap();
    let outside = scratch("outside");
    std::fs::write(outside.join("secret.json"), bytes(&recipe_json("secret"))).unwrap();
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(outside.join("secret.json"), d.join("link.json")).unwrap();
        std::os::unix::fs::symlink(&outside, d.join("linkdir")).unwrap();
    }
    let mut reg = Registry::new();
    let report = load_dir(&d, &mut reg).unwrap();
    let accepted: Vec<_> = report.accepted.iter().map(|(p, _)| p.as_str()).collect();
    assert_eq!(accepted, vec!["good.json", "sub/inner.json"]);
    let rejected: Vec<_> = report.rejected.iter().map(|(p, e)| (p.as_str(), e.code)).collect();
    assert!(rejected.contains(&("bad.json", "RECIPE_SYNTAX")), "{rejected:?}");
    assert!(rejected.contains(&("huge.json", "RECIPE_FILE_TOO_LARGE")), "{rejected:?}");
    #[cfg(unix)]
    {
        assert!(rejected.contains(&("link.json", "RECIPE_PATH_SYMLINK")), "{rejected:?}");
        assert!(rejected.contains(&("linkdir", "RECIPE_PATH_SYMLINK")), "{rejected:?}");
        assert!(reg.latest("secret").is_none());
        // A symlinked root is refused outright.
        let root_link = std::env::temp_dir().join(format!("cfa4-recipe-rootlink-{}", std::process::id()));
        let _ = std::fs::remove_file(&root_link);
        std::os::unix::fs::symlink(&d, &root_link).unwrap();
        assert_eq!(load_dir(&root_link, &mut Registry::new()).unwrap_err().code, "RECIPE_PATH_SYMLINK");
        let _ = std::fs::remove_file(&root_link);
    }
    assert_eq!(reg.len(), 2);
    assert_eq!(load_dir(&d.join("good.json"), &mut Registry::new()).unwrap_err().code, "RECIPE_PATH_NOT_DIR");
    let _ = std::fs::remove_dir_all(&d);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn folder_depth_and_count_are_bounded() {
    let d = scratch("deep");
    let mut p = d.clone();
    for i in 0..=MAX_DIR_DEPTH + 1 {
        p = p.join(format!("d{i}"));
    }
    std::fs::create_dir_all(&p).unwrap();
    std::fs::write(p.join("x.json"), bytes(&recipe_json("x"))).unwrap();
    let mut reg = Registry::new();
    let report = load_dir(&d, &mut reg).unwrap();
    assert!(reg.is_empty());
    assert!(report.rejected.iter().any(|(_, e)| e.code == "RECIPE_PATH_DEEP"));
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn relative_paths_are_checked() {
    for ok in ["a.json", "a/b/c.json"] {
        assert!(check_relative_path(ok).is_ok(), "{ok}");
    }
    for (bad, code) in [
        ("", "RECIPE_PATH_INVALID"),
        ("/etc/passwd", "RECIPE_PATH_ABSOLUTE"),
        ("../x.json", "RECIPE_PATH_TRAVERSAL"),
        ("a/../../x", "RECIPE_PATH_TRAVERSAL"),
        ("a//b", "RECIPE_PATH_INVALID"),
        ("./a", "RECIPE_PATH_INVALID"),
        ("a\\b", "RECIPE_PATH_INVALID"),
        ("a\0b", "RECIPE_PATH_INVALID"),
        ("a/b/c/d/e/f/g.json", "RECIPE_PATH_DEEP"),
    ] {
        assert_eq!(check_relative_path(bad).unwrap_err().code, code, "{bad:?}");
    }
}

#[test]
fn public_import_validates_and_normalises_a_hand_built_recipe() {
    let mut r = parse_recipe(&bytes(&recipe_json("a.b"))).expect("valid");
    // Built by hand, not parsed: unsorted tags with a duplicate must hash like the sorted form.
    r.tags = vec!["zoom".into(), "fade".into(), "zoom".into()];
    let mut reg = Registry::new();
    let out = reg.import(r.clone()).expect("import");
    assert!(matches!(out, ImportOutcome::Added(_)));
    r.tags = vec!["fade".into(), "zoom".into()];
    assert!(matches!(reg.import(r.clone()).expect("again"), ImportOutcome::Unchanged(_)));
    // An invalid recipe is refused on the public entry point too.
    r.id = "other.id".into();
    r.name.clear();
    let before = reg.len();
    assert!(reg.import(r).is_err());
    assert_eq!(reg.len(), before);
}

#[test]
fn unusable_recipes_do_not_crowd_out_usable_hits() {
    let mut reg = Registry::new();
    let n = MAX_HITS + 5;
    for i in 0..n {
        let mut v = recipe_json(&format!("q.a{i:04}"));
        v["name"] = json!("title");
        v["summary"] = json!(format!("variant {i}"));
        reg.import_bytes(&bytes(&v)).expect("import");
        reg.set_approval(&format!("q.a{i:04}"), 1, ApprovalStatus::Quarantined).expect("quarantine");
    }
    let mut ok = recipe_json("q.zusable");
    ok["name"] = json!("title");
    ok["summary"] = json!("the only usable one");
    reg.import_bytes(&bytes(&ok)).expect("import");
    let hits = reg.search("title", 1);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].id, "q.zusable");
}

// ---------- schema 2 (J-4, J-6) ----------

fn v2(mut v: Value) -> Value {
    v["schema_version"] = json!(2);
    v
}

fn with_step(mut v: Value, step: Value) -> Value {
    v["steps"] = json!([step]);
    v
}

#[test]
fn schema_two_features_need_schema_two() {
    let elastic = with_step(
        recipe_json("x"),
        json!({ "target": "t", "start": 0, "duration": SEC, "property": "opacity", "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0, "easing": "elastic" } ] }),
    );
    expect_err(&elastic, ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_2");
    assert!(parse_recipe(&bytes(&v2(elastic))).is_ok());
    let anchor =
        with_step(recipe_json("x"), json!({ "target": "t", "start": 0, "duration": SEC, "property": "anchor_x", "keys": [ { "at": 0, "value": 0.0 } ] }));
    expect_err(&anchor, ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_2");
    let mut compat = recipe_json("x");
    compat["compat"] = json!({ "min_app_version": "0.10.0" });
    expect_err(&compat, ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_2");
    let mut infl = recipe_json("x");
    infl["steps"][0]["keys"][1]["easing"] = json!("ease_in_out");
    infl["steps"][0]["keys"][1]["influence"] = json!([0.5, 0.5]);
    expect_err(&infl, ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_2");
    expect_err(&v2(json!({"schema_version": 4})), ErrorClass::Schema, "RECIPE_SCHEMA");
}

#[test]
fn a_schema_one_recipe_reads_and_hashes_as_before() {
    let r = parse_recipe(&bytes(&recipe_json("soft-title-rise"))).unwrap();
    let text = serde_json::to_string(&r).unwrap();
    for new in ["compat", "influence", "\"path\""] {
        assert!(!text.contains(new), "a schema 1 recipe must serialise without {new}: the content hash stays the same");
    }
}

#[test]
fn every_preset_easing_and_custom_handles_parse() {
    for e in ["sine", "expo", "circ", "back", "elastic", "bounce"] {
        let v = with_step(
            v2(recipe_json("x")),
            json!({ "target": "t", "start": 0, "duration": SEC, "property": "scale_x", "keys": [ { "at": 0, "value": 0.5 }, { "at": SEC, "value": 1.0, "easing": e } ] }),
        );
        assert!(parse_recipe(&bytes(&v)).is_ok(), "{e}");
    }
    let mut v = v2(recipe_json("x"));
    v["steps"][0]["keys"][1]["easing"] = json!("ease_in_out");
    v["steps"][0]["keys"][1]["influence"] = json!([0.7, 0.2]);
    assert!(parse_recipe(&bytes(&v)).is_ok());
    // handles only go with ease_in_out, and stay in 0.01..=1
    let mut linear = v.clone();
    linear["steps"][0]["keys"][1]["easing"] = json!("linear");
    expect_err(&linear, ErrorClass::Semantic, "RECIPE_INFLUENCE_EASING");
    for bad in [json!([0.0, 0.5]), json!([0.5, 1.5]), json!([0.5, -1.0])] {
        let mut w = v.clone();
        w["steps"][0]["keys"][1]["influence"] = bad;
        expect_err(&w, ErrorClass::Semantic, "RECIPE_VALUE_RANGE");
    }
}

fn path_step(points: Value) -> Value {
    json!({ "target": "t", "start": 0, "duration": SEC, "property": "position_path", "path": { "points": points, "ease": "ease_in_out" } })
}

#[test]
fn a_position_path_step_needs_a_path_and_no_keys() {
    let ok = with_step(v2(recipe_json("x")), path_step(json!([[0.0, 0.0], [100.0, 50.0], [200.0, 0.0]])));
    assert!(parse_recipe(&bytes(&ok)).is_ok());
    expect_err(&with_step(v2(recipe_json("x")), path_step(json!([[0.0, 0.0]]))), ErrorClass::Semantic, "RECIPE_PATH_POINTS");
    expect_err(&with_step(v2(recipe_json("x")), path_step(json!([[0.0, 0.0], [0.0, 0.0]]))), ErrorClass::Semantic, "RECIPE_PATH_POINTS");
    expect_err(&with_step(v2(recipe_json("x")), path_step(json!([[0.0, 0.0], [1e9, 0.0]]))), ErrorClass::Semantic, "RECIPE_VALUE_RANGE");
    let many: Vec<Value> = (0..=MAX_PATH_POINTS).map(|i| json!([i as f64, 0.0])).collect();
    expect_err(&with_step(v2(recipe_json("x")), path_step(json!(many))), ErrorClass::Semantic, "RECIPE_PATH_POINTS");
    let mut keyed = path_step(json!([[0.0, 0.0], [10.0, 10.0]]));
    keyed["keys"] = json!([{ "at": 0, "value": 0.0 }]);
    expect_err(&with_step(v2(recipe_json("x")), keyed), ErrorClass::Semantic, "RECIPE_PATH_KEYS");
    let mut missing = path_step(json!([[0.0, 0.0], [10.0, 10.0]]));
    missing.as_object_mut().unwrap().remove("path");
    expect_err(&with_step(v2(recipe_json("x")), missing), ErrorClass::Semantic, "RECIPE_PATH_MISSING");
    // a path on another property is a mistake
    let mut stray = v2(recipe_json("x"));
    stray["steps"][0]["path"] = json!({ "points": [[0.0, 0.0], [1.0, 1.0]] });
    expect_err(&stray, ErrorClass::Semantic, "RECIPE_PATH_UNEXPECTED");
    // a path writes both axes: a position_x step at the same time would collide
    let mut clash = v2(recipe_json("x"));
    clash["steps"] = json!([
        path_step(json!([[0.0, 0.0], [10.0, 10.0]])),
        { "target": "t", "start": 0, "duration": SEC, "property": "position_x", "keys": [ { "at": 0, "value": 0.0 } ] }
    ]);
    expect_err(&clash, ErrorClass::Semantic, "RECIPE_NONDETERMINISTIC_OVERLAP");
}

#[test]
fn the_compatibility_record_is_checked() {
    let mut v = v2(recipe_json("x"));
    v["compat"] = json!({ "min_app_version": "0.10.0", "requires": ["easing.elastic", "property.anchor"] });
    assert!(parse_recipe(&bytes(&v)).is_ok());
    for bad in ["0.10", "1.x.0", "", "1.2.3.4", "-1.0.0"] {
        let mut w = v.clone();
        w["compat"]["min_app_version"] = json!(bad);
        expect_err(&w, ErrorClass::Semantic, "RECIPE_COMPAT_VERSION");
    }
    let mut twice = v.clone();
    twice["compat"]["requires"] = json!(["easing.elastic", "easing.elastic"]);
    expect_err(&twice, ErrorClass::Semantic, "RECIPE_COMPAT_FEATURE");
    let mut shouting = v.clone();
    shouting["compat"]["requires"] = json!(["Easing Elastic"]);
    expect_err(&shouting, ErrorClass::Semantic, "RECIPE_COMPAT_FEATURE");
    let mut many = v.clone();
    many["compat"]["requires"] = json!((0..=MAX_REQUIRES).map(|i| format!("feature-{i}")).collect::<Vec<_>>());
    expect_err(&many, ErrorClass::TooLarge, "RECIPE_TOO_MANY_REQUIRES");
    // an unknown field in the record is a schema error, like everywhere else
    let mut extra = v;
    extra["compat"]["os"] = json!("linux");
    expect_err(&extra, ErrorClass::Schema, "RECIPE_SCHEMA");
}

// ---------- schema 3: free cubic Bézier easing ----------

fn v3(mut v: Value) -> Value {
    v["schema_version"] = json!(3);
    v
}

fn bezier_recipe(curve: Value) -> Value {
    let mut v = v3(recipe_json("x"));
    v["steps"][0]["keys"][1]["easing"] = json!("cubic_bezier");
    if !curve.is_null() {
        v["steps"][0]["keys"][1]["curve"] = curve;
    }
    v
}

#[test]
fn a_cubic_bezier_key_needs_schema_3_and_a_valid_curve() {
    assert!(parse_recipe(&bytes(&bezier_recipe(json!([0.2, 1.4, 0.4, 1.0])))).is_ok());
    let mut v2r = bezier_recipe(json!([0.2, 1.4, 0.4, 1.0]));
    v2r["schema_version"] = json!(2);
    expect_err(&v2r, ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_3");
    expect_err(&bezier_recipe(Value::Null), ErrorClass::Semantic, "RECIPE_CURVE_MISSING");
    let mut stray = v3(recipe_json("x"));
    stray["steps"][0]["keys"][1]["easing"] = json!("ease_in_out");
    stray["steps"][0]["keys"][1]["curve"] = json!([0.2, 0.0, 0.4, 1.0]);
    expect_err(&stray, ErrorClass::Semantic, "RECIPE_CURVE_EASING");
    // x outside 0..=1 and y outside -2..=3 are refused
    assert!(parse_recipe(&bytes(&bezier_recipe(json!([1.5, 0.0, 0.4, 1.0])))).is_err());
    assert!(parse_recipe(&bytes(&bezier_recipe(json!([0.2, 5.0, 0.4, 1.0])))).is_err());
}

#[test]
fn spline_handles_need_schema_3_one_entry_per_point_and_sane_values() {
    let mut v = v3(with_step(recipe_json("x"), path_step(json!([[0.0, 0.0], [300.0, 100.0], [600.0, 0.0]]))));
    v["steps"][0]["path"]["handles"] = json!([null, [-80.0, 0.0, 80.0, 0.0], null]);
    assert!(parse_recipe(&bytes(&v)).is_ok());
    let mut v2r = v.clone();
    v2r["schema_version"] = json!(2);
    expect_err(&v2r, ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_3");
    let mut short = v.clone();
    short["steps"][0]["path"]["handles"] = json!([null, null]);
    expect_err(&short, ErrorClass::Semantic, "RECIPE_PATH_HANDLES");
    let mut wild = v.clone();
    wild["steps"][0]["path"]["handles"] = json!([null, [1.0e9, 0.0, 0.0, 0.0], null]);
    assert!(parse_recipe(&bytes(&wild)).is_err());
    // a schema 2 path without handles reads and serialises as before
    let plain = v2(with_step(recipe_json("y"), path_step(json!([[0.0, 0.0], [300.0, 100.0]]))));
    assert!(!serde_json::to_string(&parse_recipe(&bytes(&plain)).unwrap()).unwrap().contains("handles"));
}

// ---------- schema 3: masks ----------

fn mask_steps() -> Value {
    json!([
        { "target": "t", "start": 0, "duration": SEC, "property": "mask_shape", "mask": { "shape": "ellipse", "center": [960.0, 540.0], "size": [800.0, 500.0] } },
        { "target": "t", "start": 0, "duration": SEC, "property": "mask_feather", "keys": [ { "at": 0, "value": 200.0 }, { "at": SEC, "value": 10.0 } ] },
        { "target": "t", "start": 0, "duration": SEC, "property": "mask_opacity", "keys": [ { "at": 0, "value": 0.0 }, { "at": SEC, "value": 1.0 } ] }
    ])
}

fn mask_recipe(steps: Value) -> Value {
    let mut v = v3(recipe_json("x"));
    v["steps"] = steps;
    v
}

#[test]
fn mask_steps_need_schema_3_a_shape_and_sane_values() {
    assert!(parse_recipe(&bytes(&mask_recipe(mask_steps()))).is_ok());
    let mut old = mask_recipe(mask_steps());
    old["schema_version"] = json!(2);
    expect_err(&old, ErrorClass::Schema, "RECIPE_NEEDS_SCHEMA_3");
    // the shape step needs `mask` and no keys; `mask` elsewhere is refused
    let mut s = mask_steps();
    s[0].as_object_mut().unwrap().remove("mask");
    expect_err(&mask_recipe(s), ErrorClass::Semantic, "RECIPE_MASK_MISSING");
    let mut s = mask_steps();
    s[0]["keys"] = json!([{ "at": 0, "value": 1.0 }]);
    expect_err(&mask_recipe(s), ErrorClass::Semantic, "RECIPE_MASK_KEYS");
    let mut s = mask_steps();
    s[1]["mask"] = s[0]["mask"].clone();
    expect_err(&mask_recipe(s), ErrorClass::Semantic, "RECIPE_MASK_UNEXPECTED");
    let mut s = mask_steps();
    s[0]["mask"]["size"] = json!([0.0, 100.0]);
    expect_err(&mask_recipe(s), ErrorClass::Semantic, "RECIPE_MASK_SIZE");
    // the animated values keep their ranges (opacity 0..1, feather 0..2000)
    let mut s = mask_steps();
    s[2]["keys"][1]["value"] = json!(1.5);
    assert!(parse_recipe(&bytes(&mask_recipe(s))).is_err());
    let mut s = mask_steps();
    s[1]["keys"][0]["value"] = json!(-1.0);
    assert!(parse_recipe(&bytes(&mask_recipe(s))).is_err());
}
