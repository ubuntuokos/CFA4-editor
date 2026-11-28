//! `sequence.inspect` views (C1b): filtering and paging keep the complete reply as the default,
//! never lose or repeat a clip across pages, and refuse hostile parameters.

use serde_json::{Value, json};

use crate::Session;
use crate::sequence_view::{CLIP_FIELDS, MAX_LIMIT};

/// The demo project with `n` more clips appended on V1.
fn busy(n: usize) -> Session {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let media: Vec<u64> = (0..n).map(|i| 5 + (i % 6) as u64).collect();
    s.execute("timeline.place", json!({"items": media, "track": "V1", "time": 0})).unwrap();
    s
}

fn clips(js: &Value) -> Vec<u64> {
    ["video", "audio"]
        .iter()
        .flat_map(|k| js[*k].as_array().into_iter().flatten())
        .flat_map(|t| t["items"].as_array().into_iter().flatten())
        .map(|i| i["clip"].as_u64().unwrap())
        .collect()
}

fn err(s: &mut Session, params: Value) -> String {
    s.execute("sequence.inspect", params).unwrap_err().to_string()
}

#[test]
fn without_view_parameters_the_reply_is_the_complete_one() {
    let mut s = busy(12);
    let plain = s.execute("sequence.inspect", json!({})).unwrap();
    assert!(plain.get("page").is_none(), "no page block without a view");
    assert!(plain["video"][0].get("itemCount").is_none());
    let id = plain["id"].clone();
    // `item` alone and null view parameters are still the complete reply
    assert_eq!(s.execute("sequence.inspect", json!({"item": id})).unwrap(), plain);
    assert_eq!(s.execute("sequence.inspect", json!({"limit": null, "fields": null, "track": null})).unwrap(), plain);
    assert!(clips(&plain).len() > 12);
}

#[test]
fn pages_cover_every_clip_once_in_order() {
    let mut s = busy(40);
    let all = clips(&s.execute("sequence.inspect", json!({})).unwrap());
    let mut seen = Vec::new();
    let mut offset = 0u64;
    loop {
        let js = s.execute("sequence.inspect", json!({"limit": 7, "offset": offset})).unwrap();
        let page = &js["page"];
        assert_eq!(page["total"], all.len());
        let got = clips(&js);
        assert_eq!(page["returned"], got.len());
        assert!(got.len() <= 7);
        seen.extend(got);
        match page["next"].as_u64() {
            Some(n) => {
                assert!(n > offset, "the next page moves forward");
                offset = n;
            }
            None => break,
        }
    }
    assert_eq!(seen, all, "pages concatenate to the full list");
}

#[test]
fn a_page_past_the_end_is_empty_and_has_no_next() {
    let mut s = busy(5);
    let js = s.execute("sequence.inspect", json!({"limit": 10, "offset": 4_000_000_000u64})).unwrap();
    assert!(clips(&js).is_empty());
    assert_eq!(js["page"]["returned"], 0);
    assert!(js["page"]["next"].is_null());
    assert!(!js["video"].as_array().unwrap().is_empty(), "the tracks stay listed");
}

#[test]
fn track_and_range_filter_clips() {
    let mut s = busy(20);
    let full = s.execute("sequence.inspect", json!({})).unwrap();
    let v1: Vec<u64> = full["video"][0]["items"].as_array().unwrap().iter().map(|i| i["clip"].as_u64().unwrap()).collect();
    let by_name = s.execute("sequence.inspect", json!({"track": "V1"})).unwrap();
    assert_eq!(by_name["video"].as_array().unwrap().len(), 1);
    assert!(by_name["audio"].as_array().unwrap().is_empty());
    assert_eq!(clips(&by_name), v1);
    let id = full["video"][0]["id"].clone();
    assert_eq!(clips(&s.execute("sequence.inspect", json!({"track": id})).unwrap()), v1);
    assert_eq!(by_name["page"]["total"], v1.len());

    // a range keeps exactly the clips that overlap it
    let items = full["video"][0]["items"].as_array().unwrap();
    let (a, b) = (&items[3], &items[5]);
    let (start, end) = (a["start"].as_i64().unwrap() + 1, b["start"].as_i64().unwrap() + 1);
    let r = s.execute("sequence.inspect", json!({"track": "V1", "range": {"start": start, "end": end}})).unwrap();
    let expect: Vec<u64> =
        items.iter().filter(|i| i["end"].as_i64().unwrap() > start && i["start"].as_i64().unwrap() < end).map(|i| i["clip"].as_u64().unwrap()).collect();
    assert_eq!(clips(&r), expect);
    assert!(expect.len() >= 3);
    // open-ended ranges
    let tail = s.execute("sequence.inspect", json!({"track": "V1", "range": {"start": end}})).unwrap();
    assert!(clips(&tail).iter().all(|c| !expect[..1].contains(c)));
    // every track of the sequence keeps its index with a range alone
    let all_tracks = s.execute("sequence.inspect", json!({"range": {"end": 1}})).unwrap();
    assert_eq!(all_tracks["video"].as_array().unwrap().len(), full["video"].as_array().unwrap().len());
    assert_eq!(all_tracks["audio"].as_array().unwrap().len(), full["audio"].as_array().unwrap().len());
}

#[test]
fn fields_trim_clips_and_keep_the_clip_id() {
    let mut s = busy(6);
    let js = s.execute("sequence.inspect", json!({"fields": ["name", "start"]})).unwrap();
    for i in js["video"].as_array().unwrap().iter().flat_map(|t| t["items"].as_array().unwrap()) {
        let mut keys: Vec<&str> = i.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, ["clip", "name", "start"]);
    }
    let full = s.execute("sequence.inspect", json!({})).unwrap();
    assert!(js.to_string().len() * 3 < full.to_string().len(), "{} vs {}", js.to_string().len(), full.to_string().len());
}

/// `CLIP_FIELDS` is what `fields` accepts; a key the reply reports but the list lacks could not be asked for.
#[test]
fn clip_fields_list_matches_the_reply() {
    let mut s = busy(3);
    let js = s.execute("sequence.inspect", json!({})).unwrap();
    for t in ["video", "audio"] {
        for i in js[t].as_array().unwrap().iter().flat_map(|t| t["items"].as_array().unwrap()) {
            for k in i.as_object().unwrap().keys() {
                assert!(CLIP_FIELDS.contains(&k.as_str()), "`{k}` is reported but not in CLIP_FIELDS");
            }
        }
    }
    s.execute("sequence.inspect", json!({"fields": CLIP_FIELDS})).unwrap();
}

#[test]
fn summary_counts_without_clips() {
    let mut s = busy(10);
    let full = s.execute("sequence.inspect", json!({})).unwrap();
    let js = s.execute("sequence.inspect", json!({"summary": true})).unwrap();
    assert_eq!(js["page"]["total"], clips(&full).len());
    assert_eq!(js["page"]["returned"], 0);
    for (kind, n) in [("video", full["video"].as_array().unwrap().len()), ("audio", full["audio"].as_array().unwrap().len())] {
        assert_eq!(js[kind].as_array().unwrap().len(), n);
        for (i, t) in js[kind].as_array().unwrap().iter().enumerate() {
            assert!(t.get("items").is_none() && t.get("transitions").is_none() && t.get("lanes").is_none());
            assert_eq!(t["itemCount"], full[kind][i]["items"].as_array().unwrap().len());
            assert_eq!(t["transitionCount"], full[kind][i]["transitions"].as_array().unwrap().len());
        }
    }
    assert!(js.to_string().len() < full.to_string().len() / 2);
}

#[test]
fn transitions_follow_their_clips_across_pages() {
    let mut s = Session::default();
    s.execute("file.openDemoProject", json!({})).unwrap();
    let full = s.execute("sequence.inspect", json!({})).unwrap();
    let all: Vec<Value> = full["video"].as_array().unwrap().iter().flat_map(|t| t["transitions"].as_array().unwrap().clone()).collect();
    assert!(!all.is_empty(), "the demo has transitions");
    let total = clips(&full).len() as u64;
    let mut shown = std::collections::BTreeMap::new();
    for offset in 0..total {
        let js = s.execute("sequence.inspect", json!({"limit": 1, "offset": offset})).unwrap();
        let on_page = clips(&js);
        for x in js["video"].as_array().unwrap().iter().flat_map(|t| t["transitions"].as_array().unwrap()) {
            // a transition is only ever shown with a page that holds one of its clips (or the first, if it has none)
            let tied = [&x["from"], &x["to"]].iter().any(|c| c.as_u64().is_some_and(|c| on_page.contains(&c)));
            assert!(tied || (x["from"].is_null() && x["to"].is_null() && offset == 0), "{x} on page {offset}");
            *shown.entry(x["id"].as_u64().unwrap()).or_insert(0) += 1;
        }
    }
    for x in &all {
        assert!(shown.contains_key(&x["id"].as_u64().unwrap()), "transition {x} appears on some page");
    }
    // summary and range drop or keep them as asked
    let sm = s.execute("sequence.inspect", json!({"summary": true})).unwrap();
    assert!(sm["video"][0].get("transitions").is_none());
    let none = s.execute("sequence.inspect", json!({"range": {"start": i64::MAX - 1}})).unwrap();
    assert!(none["video"].as_array().unwrap().iter().all(|t| t["transitions"].as_array().unwrap().is_empty()));
}

#[test]
fn hostile_parameters_are_errors_not_empty_results() {
    let mut s = busy(4);
    for (params, needle) in [
        (json!({"limit": 0}), "limit"),
        (json!({"limit": MAX_LIMIT + 1}), "limit"),
        (json!({"limit": -1}), "limit"),
        (json!({"limit": 1.5}), "limit"),
        (json!({"limit": "ten"}), "limit"),
        (json!({"offset": -3}), "offset"),
        (json!({"offset": u64::MAX}), "offset"),
        (json!({"track": "V99"}), "no track"),
        (json!({"track": "X1"}), "no track"),
        (json!({"track": "V0"}), "no track"),
        (json!({"track": "V"}), "no track"),
        (json!({"track": 9_999_999}), "no track"),
        (json!({"track": []}), "no track"),
        (json!({"range": 5}), "range"),
        (json!({"range": {"start": "a"}}), "range.start"),
        (json!({"range": {"start": 10, "end": 10}}), "empty"),
        (json!({"range": {"start": 10, "end": 5}}), "empty"),
        (json!({"range": {"from": 1}}), "unknown key"),
        (json!({"fields": "name"}), "fields"),
        (json!({"fields": [1]}), "fields"),
        (json!({"fields": ["nope"]}), "unknown clip field"),
        (json!({"summary": "yes"}), "summary"),
    ] {
        let e = err(&mut s, params.clone());
        assert!(e.contains(needle), "{params}: {e}");
    }
    // extreme but valid ticks never overflow
    let js = s.execute("sequence.inspect", json!({"range": {"start": i64::MIN, "end": i64::MAX}, "limit": 1, "offset": 4_294_967_295u64})).unwrap();
    assert_eq!(js["page"]["returned"], 0);
}

#[test]
fn a_track_is_resolved_in_the_inspected_sequence_not_the_active_one() {
    let mut s = busy(3);
    s.execute("sequence.new", json!({"name": "Other"})).ok();
    let seq_id = s.execute("sequence.inspect", json!({})).unwrap()["id"].clone();
    let js = s.execute("sequence.inspect", json!({"item": seq_id, "track": "V1"})).unwrap();
    assert_eq!(js["video"].as_array().unwrap().len(), 1);
}
