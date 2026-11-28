//! Typed digest of a JSON value: what is in it and how big, not the content.
//!
//! The digest keeps scalars and short strings, names the keys of objects, and replaces arrays and
//! long strings by a `{"$type": ..}` marker with the length and a short sample. It is cut down in
//! steps until it fits the byte budget it was asked for, and recursion is bounded by construction
//! (at most [`LEVELS`]`[0].depth` levels), whatever the input nesting.

use serde_json::{Map, Value, json};

/// How much of a value one digest step keeps.
#[derive(Clone, Copy)]
struct Caps {
    /// Levels of containers shown below the root.
    depth: usize,
    /// Keys of an object that are shown.
    keys: usize,
    /// Items of an array that are shown.
    items: usize,
    /// Characters of a string that are shown.
    text: usize,
}

/// From the richest to the poorest digest; the first that fits wins.
const LEVELS: [Caps; 4] = [
    Caps { depth: 3, keys: 48, items: 3, text: 160 },
    Caps { depth: 2, keys: 32, items: 2, text: 96 },
    Caps { depth: 1, keys: 16, items: 1, text: 48 },
    Caps { depth: 1, keys: 8, items: 0, text: 24 },
];
/// Key names listed for an object that is not expanded.
const NAMES: usize = 16;

/// The JSON type of `v` as a word: `object`, `array`, `text`, `number`, `bool` or `null`.
pub fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Object(_) => "object",
        Value::Array(_) => "array",
        Value::String(_) => "text",
        Value::Number(_) => "number",
        Value::Bool(_) => "bool",
        Value::Null => "null",
    }
}

/// `s` cut to at most `n` characters (on a character boundary).
fn head(s: &str, n: usize) -> &str {
    match s.char_indices().nth(n) {
        Some((i, _)) => s.get(..i).unwrap_or(""),
        None => s,
    }
}

fn names(m: &Map<String, Value>) -> Vec<&str> {
    m.keys().take(NAMES).map(String::as_str).collect()
}

fn shape(v: &Value, depth: usize, c: Caps) -> Value {
    match v {
        Value::String(s) if s.chars().count() <= c.text => v.clone(),
        Value::String(s) => json!({"$type": "text", "bytes": s.len(), "head": head(s, c.text)}),
        Value::Array(a) => {
            let mut m = Map::new();
            m.insert("$type".into(), json!("array"));
            m.insert("len".into(), json!(a.len()));
            if let Some(Value::Object(first)) = a.first() {
                m.insert("item_keys".into(), json!(names(first)));
            }
            if depth > 0 && c.items > 0 && !a.is_empty() {
                let sample: Vec<Value> = a.iter().take(c.items).map(|x| shape(x, depth - 1, c)).collect();
                m.insert("sample".into(), Value::Array(sample));
            }
            Value::Object(m)
        }
        Value::Object(o) if depth == 0 => json!({"$type": "object", "keys": o.len(), "names": names(o)}),
        Value::Object(o) => {
            let mut m = Map::new();
            for (k, x) in o.iter().take(c.keys) {
                m.insert(k.clone(), shape(x, depth - 1, c));
            }
            if o.len() > c.keys {
                m.insert("$more_keys".into(), json!(o.len() - c.keys));
            }
            Value::Object(m)
        }
        _ => v.clone(),
    }
}

/// A digest of `v` of at most about `max_bytes` serialized bytes (compact JSON). Below the poorest
/// step there is only the type and the key names, which is small whatever the input.
pub fn digest(v: &Value, max_bytes: usize) -> Value {
    for c in LEVELS {
        let d = shape(v, c.depth, c);
        if serde_json::to_string(&d).map(|s| s.len()).unwrap_or(usize::MAX) <= max_bytes {
            return d;
        }
    }
    match v {
        Value::Object(o) => json!({"$type": "object", "keys": o.len(), "names": names(o).into_iter().take(4).collect::<Vec<_>>()}),
        Value::Array(a) => json!({"$type": "array", "len": a.len()}),
        Value::String(s) => json!({"$type": "text", "bytes": s.len()}),
        other => other.clone(),
    }
}
