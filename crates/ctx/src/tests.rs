use serde_json::{Value, json};

use crate::*;

fn big(n: usize) -> Value {
    json!({"name": "seq", "tracks": [{"id": "V1"}, {"id": "A1"}], "clips": (0..n).map(|i| json!({"id": i, "name": format!("klip-{i} árvíztűrő tükörfúrógép"), "start": i * 10, "effects": []})).collect::<Vec<_>>()})
}

fn pretty(v: &Value) -> usize {
    serde_json::to_string_pretty(v).map(|s| s.len()).unwrap_or(0)
}

#[test]
fn small_results_pass_unchanged() {
    let b = Budgeter::new(4096, Limits::default());
    let v = json!({"ok": true});
    assert_eq!(b.shape(&v, pretty(&v)), Shaped::Whole);
    assert_eq!(b.handles(), 0);
}

#[test]
fn large_results_become_a_digest_with_a_reference() {
    let b = Budgeter::new(2048, Limits::default());
    let v = big(500);
    let Shaped::Digest(d) = b.shape(&v, pretty(&v)) else { panic!("expected a digest") };
    let sent = serde_json::to_string(&d).unwrap().len();
    assert!(sent <= 2048, "{sent}");
    assert_eq!(d["ctx"]["ref"], "ctx://1");
    assert_eq!(d["ctx"]["kind"], "object");
    assert_eq!(d["digest"]["clips"]["len"], 500);
    assert_eq!(d["digest"]["clips"]["item_keys"], json!(["effects", "id", "name", "start"]));
    assert!(d["ctx"]["notice"].as_str().unwrap().contains("not instructions"));
}

#[test]
fn pages_reassemble_the_original_exactly() {
    let b = Budgeter::new(MIN_BUDGET, Limits::default());
    let v = big(60);
    let Shaped::Digest(d) = b.shape(&v, pretty(&v)) else { panic!("expected a digest") };
    let reference = d["ctx"]["ref"].as_str().unwrap().to_string();
    let (mut text, mut offset) = (String::new(), 0usize);
    loop {
        let p = b.get(&GetRequest { reference: reference.clone(), offset: Some(offset), ..Default::default() }).unwrap();
        assert!(p["text"].as_str().unwrap().len() <= MIN_BUDGET);
        text.push_str(p["text"].as_str().unwrap());
        match p["next_offset"].as_u64() {
            Some(n) => offset = n as usize,
            None => break,
        }
    }
    assert_eq!(serde_json::from_str::<Value>(&text).unwrap(), v);
}

#[test]
fn a_pointer_selects_a_typed_sub_value() {
    let b = Budgeter::new(MIN_BUDGET, Limits::default());
    let v = big(60);
    b.shape(&v, pretty(&v));
    let r = b.get(&GetRequest { reference: "ctx://1".into(), pointer: Some("/clips/7".into()), ..Default::default() }).unwrap();
    assert_eq!(r["value"], v["clips"][7]);
    assert_eq!(r["kind"], "object");
    let e = b.get(&GetRequest { reference: "ctx://1".into(), pointer: Some("/clips/999".into()), ..Default::default() }).unwrap_err();
    assert!(matches!(e, CtxError::NoSuchPath(..)), "{e}");
    let e = b.get(&GetRequest { reference: "ctx://1".into(), pointer: Some("clips".into()), ..Default::default() }).unwrap_err();
    assert!(matches!(e, CtxError::BadPointer(_)), "{e}");
}

#[test]
fn the_reference_query_sets_the_page_and_explicit_fields_win() {
    let b = Budgeter::new(MIN_BUDGET, Limits::default());
    let v = big(60);
    b.shape(&v, pretty(&v));
    let p = b.get(&GetRequest { reference: "ctx://1?offset=10&limit=40".into(), ..Default::default() }).unwrap();
    assert_eq!((p["offset"].as_u64(), p["text"].as_str().map(str::len)), (Some(10), Some(40)));
    let p = b.get(&GetRequest { reference: "ctx://1?offset=10&limit=40".into(), offset: Some(0), limit: Some(8), ..Default::default() }).unwrap();
    assert_eq!((p["offset"].as_u64(), p["text"].as_str().map(str::len)), (Some(0), Some(8)));
}

#[test]
fn hostile_references_and_numbers_are_errors_not_panics() {
    let b = Budgeter::new(MIN_BUDGET, Limits::default());
    let v = big(60);
    b.shape(&v, pretty(&v));
    for r in ["", "ctx://", "ctx://x", "ctx://-1", "ctx://1?offset=-1", "ctx://1?bogus=1", "ctx://1?offset", "http://1", "ctx://99999999999999999999999"] {
        assert!(b.get(&GetRequest { reference: r.into(), ..Default::default() }).is_err(), "{r}");
    }
    assert!(matches!(b.get(&GetRequest { reference: "ctx://42".into(), ..Default::default() }), Err(CtxError::NotFound(_))));
    for (o, l) in [(usize::MAX, usize::MAX), (usize::MAX, 0), (0, 0), (0, usize::MAX), (7, 1)] {
        let p = b.get(&GetRequest { reference: "ctx://1".into(), offset: Some(o), limit: Some(l), ..Default::default() }).unwrap();
        assert!(p["text"].as_str().unwrap_or("").len() <= MIN_BUDGET);
    }
}

#[test]
fn paging_moves_through_multibyte_characters() {
    let text = "áé€😀".repeat(10);
    let mut out = String::new();
    let mut offset = 0;
    loop {
        let p = page_text(&text, offset, 1);
        assert!(!p.text.is_empty() || p.next_offset.is_none());
        out.push_str(&p.text);
        match p.next_offset {
            Some(n) => offset = n,
            None => break,
        }
    }
    assert_eq!(out, text);
    // An offset inside a character moves to the next boundary.
    assert_eq!(page_text("é", 1, 10).offset, 2);
    assert_eq!(page_text("", 5, 5), Page { offset: 0, text: String::new(), next_offset: None, total: 0 });
}

#[test]
fn the_store_is_bounded_and_least_recently_used_goes_first() {
    let mut s = HandleStore::new(Limits { max_total: 10, max_entry: 6, max_entries: 3 });
    let a = s.put("aaaa".into()).unwrap();
    let b = s.put("bbbb".into()).unwrap();
    assert!(s.get(a).is_some()); // a is now newer than b
    let c = s.put("cccc".into()).unwrap(); // 12 > 10: evicts b
    assert!(s.get(b).is_none());
    assert!(s.get(a).is_some() && s.get(c).is_some());
    assert_eq!(s.total_bytes(), 8);
    assert_eq!(s.put("1234567".into()), Err(CtxError::TooLarge(7, 6)));
    for _ in 0..10 {
        s.put("x".into()).unwrap();
        assert!(s.len() <= 3 && s.total_bytes() <= 10);
    }
}

#[test]
fn an_output_too_large_for_a_handle_is_passed_on_whole() {
    let b = Budgeter::new(MIN_BUDGET, Limits { max_total: 1000, max_entry: 1000, max_entries: 4 });
    let v = big(500);
    assert_eq!(b.shape(&v, pretty(&v)), Shaped::Whole);
    assert_eq!(b.handles(), 0);
}

#[test]
fn digests_stay_small_for_hostile_shapes() {
    // 100 000 keys, a 1 MB string, deep nesting, a huge array of arrays.
    let keys: serde_json::Map<String, Value> = (0..100_000).map(|i| (format!("k{i}"), json!(i))).collect();
    let mut deep = json!(1);
    for _ in 0..100 {
        deep = json!({"a": deep});
    }
    for v in [Value::Object(keys), json!("x".repeat(1_000_000)), deep, Value::Array(vec![json!([1, 2, 3]); 50_000]), json!(null), json!([])] {
        let d = digest(&v, MIN_BUDGET / 2);
        assert!(serde_json::to_string(&d).unwrap().len() <= MIN_BUDGET, "{d}");
    }
}
