//! Tests of [`crate::quick_clip_variants`] (Quick Clip F5, CFA4-CFA3-CREATIVE-001 1.0 §5.3): three
//! variants from one quick clip in one undo step, the shared media stored once, each variant its
//! own sequence and export entry; a narrator or language variant dubs only that variant, and a
//! language without a translation model refuses the whole table before anything changes.

use cfa4_project::graphic::TEXT_LAYER;
use cfa4_project::{ItemId, ItemKind, ParamValue};
use serde_json::{Value, json};

use crate::quick_clip_dub_tests::{project_json, setup, tmp, with_fake};
use crate::quick_clip_variants::{MAX_TEXT, MAX_VARIANTS, VARIANT_OF_KEY, rows};

fn media_items(s: &crate::Session) -> usize {
    s.project.items.values().filter(|i| matches!(i.kind, ItemKind::Media(_))).count()
}

fn texts_in(s: &crate::Session, seq: u64) -> Vec<String> {
    let q = s.project.sequence(ItemId(seq)).unwrap();
    let mut out = Vec::new();
    for t in &q.video_tracks {
        for it in &t.items {
            for e in it.effects.iter().filter(|e| e.effect == TEXT_LAYER) {
                if let Some(ParamValue::Text(tx)) = e.params.get("text").map(|p| &p.value) {
                    out.push(tx.clone());
                }
            }
        }
    }
    out
}

#[test]
fn the_command_is_registered_and_needs_a_quick_clip() {
    let spec = crate::commands::find("quickClip.variants").unwrap();
    assert!(spec.journal);
    let mut s = crate::Session::default();
    assert!((spec.enabled)(&s).is_err(), "no quick clip yet");
    s.execute("file.openDemoProject", json!({})).unwrap();
    s.execute("quickClip.open", json!({})).unwrap();
    assert!((spec.enabled)(&s).is_ok());
}

#[test]
fn rows_are_checked_before_anything_is_made() {
    let ok = rows(&json!({"variants": [{"name": " A ", "hook": "", "aspect": "1x1"}, {}]})).unwrap();
    assert_eq!(ok[0].name.as_deref(), Some("A"));
    assert_eq!(ok[0].hook, None, "blank is none");
    assert_eq!(ok[0].aspect, Some("1:1"));
    assert_eq!(ok[1], Default::default());
    let long = "x".repeat(MAX_TEXT + 1);
    let many: Vec<Value> = (0..=MAX_VARIANTS).map(|_| json!({})).collect();
    for bad in [
        json!({}),
        json!({"variants": []}),
        json!({"variants": "a"}),
        json!({"variants": [1]}),
        json!({"variants": [{"hook": 5}]}),
        json!({"variants": [{"hook": long}]}),
        json!({"variants": [{"cta": "a\u{0}b"}]}),
        json!({"variants": [{"aspect": "2:3"}]}),
        json!({"variants": many}),
    ] {
        assert!(rows(&bad).is_err(), "{bad}");
    }
}

#[test]
fn three_variants_share_the_media_and_are_exported_separately() {
    let mut s = setup("en", 2);
    let src = crate::quick_clip::marked(&s).unwrap();
    let media = media_items(&s);
    let before = project_json(&s);
    let undo = s.history.undo.len();
    let r = s
        .execute(
            "quickClip.variants",
            json!({"variants": [
                {"name": "Question", "hook": "Did you know?", "cta": "Follow for more"},
                {"name": "Square", "hook": "Watch this", "aspect": "1:1"},
                {"cta": "Link in bio", "aspect": "9:16"},
            ]}),
        )
        .unwrap();
    assert_eq!(s.history.undo.len(), undo + 1, "one undo step");
    assert_eq!(s.history.undo.last().map(|e| e.0.as_str()), Some("Quick Clip Variants"));
    let made = r["made"].as_array().unwrap();
    assert_eq!(made.len(), 3);
    let ids: Vec<u64> = made.iter().map(|m| m["sequence"].as_u64().unwrap()).collect();
    assert!(ids.iter().all(|i| *i != src.0), "the quick clip itself is not changed");
    assert_eq!(media_items(&s), media, "the shared media is stored once: no media file is copied");
    // the variants point at the quick clip's media
    let src_media: std::collections::BTreeSet<ItemId> = s.project.sequence(src).unwrap().all_tracks().flat_map(|t| t.items.iter().map(|i| i.item)).collect();
    for id in &ids {
        let q = s.project.sequence(ItemId(*id)).unwrap();
        for it in q.audio_tracks.iter().flat_map(|t| t.items.iter()) {
            assert!(src_media.contains(&it.item), "a variant's sound is the quick clip's");
        }
        assert_eq!(s.project.item(ItemId(*id)).unwrap().metadata.get(VARIANT_OF_KEY), Some(&src.0.to_string()));
        assert!(!s.project.item(ItemId(*id)).unwrap().metadata.contains_key(crate::quick_clip::QUICK_CLIP_KEY));
    }
    // hook, call to action and aspect per row
    assert_eq!(texts_in(&s, ids[0]), vec!["Did you know?".to_string(), "Follow for more".to_string()]);
    assert_eq!(texts_in(&s, ids[1]), vec!["Watch this".to_string()]);
    assert_eq!(texts_in(&s, ids[2]), vec!["Link in bio".to_string()]);
    assert!(texts_in(&s, src.0).is_empty());
    let aspect = |id: u64| {
        let q = s.project.sequence(ItemId(id)).unwrap();
        crate::social::aspect_of(crate::social::display_width(q), q.settings.height)
    };
    assert_eq!(aspect(ids[0]), aspect(src.0), "no aspect asked: the quick clip's own");
    assert_eq!(aspect(ids[1]), Some("1:1"));
    assert_eq!(aspect(ids[2]), Some("9:16"));
    // the call to action ends with the variant
    let q = s.project.sequence(ItemId(ids[0])).unwrap();
    let end = q.duration();
    let last = q.video_tracks.iter().flat_map(|t| t.items.iter()).map(|i| i.start + i.duration).max().unwrap();
    assert_eq!(last, end);
    // each variant its own export entry; the quick clip stays the quick clip and stays open
    assert_eq!(r["queued"].as_array().map_or(0, Vec::len), 3, "{}", r["queued"]);
    assert_eq!(s.execute("export.queue.list", json!({})).unwrap()["items"].as_array().map_or(0, Vec::len), 3);
    assert_eq!(crate::quick_clip::marked(&s), Some(src));
    assert_eq!(s.state.active_sequence, Some(src));
    let state = s.execute("quickClip.state", json!({})).unwrap();
    assert_eq!(state["variants"].as_array().unwrap().len(), 3);
    assert_eq!(state["variants"][1]["row"]["aspect"], "1:1");
    // Social Deliverables does not take a variant for its reframed copy
    assert_eq!(crate::social::reframed_copy(&s, src, "1:1"), None, "a variant is not a reframed copy");
    s.undo().unwrap();
    assert_eq!(project_json(&s), before, "undo removes every variant");
}

#[test]
fn a_narrator_or_language_variant_dubs_only_itself_and_fails_closed() {
    let mut s = setup("hu", 2);
    let dir = tmp("variants");
    let src = crate::quick_clip::marked(&s).unwrap();
    let before = project_json(&s);
    // Hungarian speech, English voices, no translation model: the whole table is refused
    for row in [json!({"voice": "basic-male"}), json!({"language": "en"}), json!({"language": "hu"})] {
        let e = s.execute("quickClip.variants", json!({"variants": [{"hook": "fine"}, row], "export": false})).unwrap_err().to_string();
        assert!(e.contains("variant 2"), "{e}");
        assert_eq!(project_json(&s), before, "fail-closed: nothing changed ({e})");
    }
    // with a translation model into English the language variant is dubbed, the other is not
    with_fake(&mut s);
    let r = s
        .execute(
            "quickClip.variants",
            json!({"variants": [{"name": "HU"}, {"name": "EN", "language": "en", "voice": "basic-male"}], "export": false, "original": "mute"}),
        )
        .unwrap();
    let made = r["made"].as_array().unwrap();
    assert_eq!(made[0]["dubbed"], Value::Null);
    let d = &made[1]["dubbed"];
    assert_eq!(d["translated"], true, "{d}");
    assert_eq!(d["voice"], "basic-male");
    let en = ItemId(made[1]["sequence"].as_u64().unwrap());
    assert!(crate::quick_clip_dub::own_track(&s, en).is_some());
    assert!(crate::quick_clip_dub::own_track(&s, src).is_none(), "the quick clip has no dub");
    assert_eq!(s.project.sequence(src).unwrap().audio_tracks[0].items[0].gain_db, 0.0, "the quick clip's voice is untouched");
    assert_eq!(r["queued"], json!([]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hostile_options_change_nothing() {
    let mut s = setup("en", 1);
    let before = project_json(&s);
    for bad in [
        json!({"variants": [{}], "hookSeconds": 0}),
        json!({"variants": [{}], "hookSeconds": -1}),
        json!({"variants": [{}], "ctaSeconds": 1e9}),
        json!({"variants": [{}], "ctaSeconds": "x"}),
        json!({"variants": [{}], "original": "loud"}),
        json!({"variants": [{"voice": "no-such-voice"}]}),
        json!({"variants": [{"language": "EN!"}]}),
    ] {
        assert!(s.execute("quickClip.variants", bad.clone()).is_err(), "{bad}");
        assert_eq!(project_json(&s), before, "{bad}");
    }
}
