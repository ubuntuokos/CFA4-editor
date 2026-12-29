//! Data files for live graphic cues (CFA4-UNREAL-CAPABILITY-ADAPTATION-001 §30.3, PS-1): a
//! local CSV (header row, then rows) or JSON (one object, or an array of objects) file fills the
//! editable properties of a template graphic. The file is untrusted: size, row, field and value
//! counts are bounded, and a file that cannot be read leaves the last good values in place.

use std::collections::BTreeMap;
use std::time::SystemTime;

use cfa4_project::TrackItem;
use cfa4_project::graphic;
use cfa4_project::gtemplate::{ControlKind, layer_uid};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::Session;

/// Largest data file.
pub const MAX_BYTES: u64 = 1 << 20;
/// Most rows.
pub const MAX_ROWS: usize = 10_000;
/// Most fields in a file or binding.
pub const MAX_FIELDS: usize = 256;
/// Longest value, in characters.
pub const MAX_VALUE: usize = 2000;

/// A data file's rows.
#[derive(Debug, Default, PartialEq)]
pub struct Table {
    pub fields: Vec<String>,
    pub rows: Vec<BTreeMap<String, String>>,
}

/// What a live cue keeps of its data binding.
#[derive(Clone)]
pub struct CueData {
    pub binding: cfa4_project::graphic_design::DataBinding,
    /// The row shown (the binding's, or the one chosen live).
    pub row: u32,
    /// The last good value of each bound property (control id → text).
    pub values: BTreeMap<String, String>,
    /// The file's modification time and size when it was read.
    pub stamp: Option<(SystemTime, u64)>,
    pub rows: usize,
    pub warning: Option<String>,
}

impl CueData {
    pub fn to_json(&self) -> Value {
        json!({"path": self.binding.path, "row": self.row, "rows": self.rows, "auto": self.binding.auto, "warning": self.warning})
    }
}

pub fn stamp(path: &str) -> Option<(SystemTime, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

pub fn read(s: &Session, path: &str) -> std::result::Result<Table, String> {
    let meta = std::fs::metadata(path).map_err(|e| format!("cannot read the data file: {e}"))?;
    if !meta.is_file() {
        return Err("the data path is not a file".into());
    }
    if meta.len() > MAX_BYTES {
        return Err("the data file is larger than 1 MiB".into());
    }
    let bytes = s.services.read_file(path).map_err(|e| format!("cannot read the data file: {e}"))?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err("the data file is larger than 1 MiB".into());
    }
    let text = String::from_utf8(bytes).map_err(|_| "the data file is not UTF-8 text".to_string())?;
    let json = path.to_ascii_lowercase().ends_with(".json");
    parse(text.trim_start_matches('\u{feff}'), json)
}

fn clip_value(v: &str) -> String {
    v.chars().take(MAX_VALUE).collect()
}

pub fn parse(text: &str, json: bool) -> std::result::Result<Table, String> {
    let mut table = Table::default();
    if json {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("the JSON is not valid: {e}"))?;
        let rows = match v {
            Value::Array(a) => a,
            o @ Value::Object(_) => vec![o],
            _ => return Err("the JSON is neither an object nor a list of objects".into()),
        };
        if rows.len() > MAX_ROWS {
            return Err(format!("more than {MAX_ROWS} rows"));
        }
        for r in rows {
            let Value::Object(o) = r else { return Err("a row is not an object".into()) };
            let mut row = BTreeMap::new();
            for (k, v) in o {
                let v = match v {
                    Value::String(s) => clip_value(&s),
                    Value::Number(n) => n.to_string(),
                    Value::Bool(b) => b.to_string(),
                    _ => continue,
                };
                if !table.fields.contains(&k) {
                    if table.fields.len() >= MAX_FIELDS {
                        return Err(format!("more than {MAX_FIELDS} fields"));
                    }
                    table.fields.push(k.clone());
                }
                row.insert(k, v);
            }
            table.rows.push(row);
        }
    } else {
        let mut records = crate::segment_io::parse_csv(text, "live.data.read").map_err(|e| e.to_string())?.into_iter();
        table.fields = records.next().ok_or("the data file is empty")?;
        if table.fields.len() > MAX_FIELDS {
            return Err(format!("more than {MAX_FIELDS} fields"));
        }
        for r in records {
            if table.rows.len() >= MAX_ROWS {
                return Err(format!("more than {MAX_ROWS} rows"));
            }
            table.rows.push(table.fields.iter().cloned().zip(r.iter().map(|v| clip_value(v))).collect());
        }
    }
    if table.rows.is_empty() {
        return Err("the data file has no rows".into());
    }
    Ok(table)
}

/// Take the bound fields of `row` into `values`; a missing field keeps its last value.
pub fn take_values(values: &mut BTreeMap<String, String>, fields: &BTreeMap<String, String>, row: &BTreeMap<String, String>) -> Vec<String> {
    values.retain(|k, _| fields.contains_key(k));
    let mut missing = Vec::new();
    for (control, field) in fields {
        match row.get(field) {
            Some(v) => {
                values.insert(control.clone(), v.clone());
            }
            None => missing.push(format!("the data has no field `{field}`")),
        }
    }
    missing
}

/// A property value in the form the graphics layer takes it; None when the text does not fit.
fn to_value(kind: ControlKind, text: &str, min: Option<f64>, max: Option<f64>) -> Option<Value> {
    let t = text.trim();
    let number = |x: &str| x.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    match kind {
        ControlKind::Text | ControlKind::Font => Some(json!(text)),
        ControlKind::Slider => {
            let v = number(t)?;
            let v = min.map_or(v, |m| v.max(m));
            Some(json!(max.map_or(v, |m| v.min(m))))
        }
        ControlKind::Color => {
            let hex = t.strip_prefix('#')?;
            (matches!(hex.len(), 6 | 8) && hex.bytes().all(|b| b.is_ascii_hexdigit())).then(|| json!(t))
        }
        ControlKind::Checkbox => match t.to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" => Some(json!(true)),
            "0" | "false" | "no" | "" => Some(json!(false)),
            _ => None,
        },
        ControlKind::Position => {
            let (x, y) = t.split_once(';').or_else(|| t.split_once(','))?;
            Some(json!([number(x)?, number(y)?]))
        }
    }
}

/// Put `values` on the template properties of `item` (a live cue's own copy of a clip).
pub fn apply(item: &mut TrackItem, values: &BTreeMap<String, String>, playhead: Tick) -> Vec<String> {
    let Some(link) = item.graphic.as_ref().and_then(|g| g.template.clone()) else { return vec!["the graphic has no template".into()] };
    let last = Tick((item.end().0 - 1).max(item.start.0));
    let mt = item.source_time_at(playhead.clamp(item.start, last));
    let mut problems = Vec::new();
    for c in &link.controls {
        let Some(text) = values.get(&c.id) else { continue };
        let Some(v) = to_value(c.kind, text, c.min, c.max) else {
            problems.push(format!("`{}`: the value does not fit", c.name));
            continue;
        };
        let Some(e) = item.effects.iter_mut().find(|e| graphic::is_layer(e) && layer_uid(e) == c.layer) else {
            problems.push(format!("`{}`: its layer is gone", c.name));
            continue;
        };
        // the data replaces an animation of the property
        if let Some(p) = e.params.get_mut(&c.param) {
            p.keyframes.clear();
        }
        let key = if c.kind == ControlKind::Font { "font" } else { c.param.as_str() };
        let props: serde_json::Map<String, Value> = [(key.to_string(), v)].into_iter().collect();
        if crate::graphics::apply_props(e, &props, mt, false).is_err() {
            problems.push(format!("`{}`: the value does not fit", c.name));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_csv_and_json() {
        let t = parse("name,score\n\"Smith, Ann\",3\nBo,4\n", false).unwrap();
        assert_eq!(t.fields, ["name", "score"]);
        assert_eq!(t.rows[0]["name"], "Smith, Ann");
        let t = parse(r#"{"name":"Ann","score":3,"nested":{}}"#, true).unwrap();
        assert_eq!(t.rows[0]["score"], "3");
        assert_eq!(t.fields.len(), 2);
    }

    #[test]
    fn refuses_broken_files() {
        for (text, json) in [("", false), ("a,b\n", false), ("a\n\"open", false), ("{", true), ("3", true), ("[3]", true), ("[]", true)] {
            assert!(parse(text, json).is_err(), "{text}");
        }
        let many = format!("a\n{}", "x\n".repeat(MAX_ROWS + 5));
        assert!(parse(&many, false).is_err());
    }

    #[test]
    fn values_are_checked_by_kind() {
        assert_eq!(to_value(ControlKind::Slider, "12.5", None, Some(10.0)), Some(json!(10.0)));
        assert_eq!(to_value(ControlKind::Slider, "NaN", None, None), None);
        assert_eq!(to_value(ControlKind::Color, "#ff00aa", None, None), Some(json!("#ff00aa")));
        assert_eq!(to_value(ControlKind::Color, "red", None, None), None);
        assert_eq!(to_value(ControlKind::Position, "1; 2", None, None), Some(json!([1.0, 2.0])));
        assert_eq!(to_value(ControlKind::Checkbox, "maybe", None, None), None);
    }
}
