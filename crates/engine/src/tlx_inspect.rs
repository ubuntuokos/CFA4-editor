//! SMPTE Extensible Time Label inspector (ST 2120-1/-2, RP 2120-3; plan CFA4-SMPTE-GAP-002 2.4, E3):
//! a read-only command that reads a label from JSON text or a JSON file and says which items it
//! has, which RP 2120-3 profiles it conforms to, what each profile finds wrong, and (given a
//! frame rate) the ST 12 frame number and the tick of the label. Nothing in the project changes.
//!
//! Command: `tlx.inspect`.

use std::io::Read;

use cfa4_time::FrameRate;
use cfa4_tlx::profile::Profile;
use cfa4_tlx::{MAX_JSON_BYTES, Tlx};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, f64_p, str_p};
use crate::{Result, Session};

const CMD: &str = "tlx.inspect";

/// The text of the label: `json` as given, or the file `path` (at most `MAX_JSON_BYTES`).
fn source(p: &Value) -> Result<String> {
    if let Some(text) = str_p(p, "json") {
        return Ok(text.to_string());
    }
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "json or path is required"))?;
    let file = std::fs::File::open(path).map_err(|e| bad(CMD, format!("path: {e}")))?;
    let mut bytes = Vec::new();
    file.take(MAX_JSON_BYTES as u64 + 1).read_to_end(&mut bytes).map_err(|e| bad(CMD, format!("path: {e}")))?;
    if bytes.len() > MAX_JSON_BYTES {
        return Err(bad(CMD, format!("path: the file is larger than {MAX_JSON_BYTES} bytes")));
    }
    String::from_utf8(bytes).map_err(|_| bad(CMD, "path: the file is not UTF-8 text"))
}

/// The names of the items the label carries (known items first, then the ones the crate keeps as they are).
fn items(t: &Tlx) -> Vec<String> {
    let mut v = Vec::new();
    let known = [
        ("TLXptpTimestamp", t.ptp_timestamp.is_some()),
        ("TLXmediaCount", t.media_count.is_some()),
        ("TLXmediaUnitInterval", t.media_unit_interval.is_some()),
        ("TLXuniqueSourceID", t.unique_source_id.is_some()),
        ("TLXsourceName", t.source_name.is_some()),
        ("TLXst12", t.st12.is_some()),
    ];
    v.extend(known.into_iter().filter(|(_, has)| *has).map(|(n, _)| n.to_string()));
    v.extend(t.extra.keys().cloned());
    v
}

fn run(_s: &mut Session, p: &Value) -> Result<Value> {
    let text = source(p)?;
    let tlx = Tlx::from_json(&text).map_err(|e| bad(CMD, e.to_string()))?;
    let mut profiles = Vec::new();
    let mut problems = serde_json::Map::new();
    for profile in Profile::ALL {
        let found = profile.check(&tlx);
        if found.is_empty() {
            profiles.push(profile.name());
        } else {
            problems.insert(profile.name().to_string(), json!(found));
        }
    }
    let mut out = json!({
        "items": items(&tlx),
        "profiles": profiles,
        "problems": problems,
        "json": tlx.to_json(),
    });
    if let Some(fps) = f64_p(p, "fps") {
        let rate = FrameRate::from_f64(fps);
        if rate.num <= 0 || rate.den <= 0 {
            return Err(bad(CMD, format!("fps must be a positive frame rate, got {fps}")));
        }
        if let Some(st12) = &tlx.st12 {
            out["st12Frame"] = st12.to_frame(rate).map_or(Value::Null, |f| json!(f));
            out["st12Tick"] = st12.to_tick(rate).map_or(Value::Null, |t| json!(t.0));
        }
        if let Some(count) = &tlx.media_count {
            out["mediaCountTick"] = count.to_tick(tlx.media_unit_interval.as_ref()).map_or(Value::Null, |t| json!(t.0));
        }
    }
    if let Some(ts) = &tlx.ptp_timestamp {
        out["ptp"] = json!({"seconds": ts.seconds, "nanos": ts.nanos});
    }
    Ok(out)
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "TLX Inspector…",
        menu: &[],
        shortcut: None,
        params: r#"{"json":str?,"path":str?,"fps":f64?}"#,
        enabled: always,
        run,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABEL: &str = r#"{"TLXptpTimestamp":{"ptpTime":[1000,500]},"TLXuniqueSourceID":{"sourceID":"3ac760e0-e11b-11eb-ba80-0242ac130004"},"TLXmediaCount":{"count":1500,"rate":[30,1]},"TLXst12":{"timeAddress":[0,0,50,0],"modulus":"30"},"Other":1}"#;

    #[test]
    fn a_label_is_read_checked_and_converted() {
        let mut s = Session::default();
        let r = s.execute(CMD, json!({"json": LABEL, "fps": 30.0})).unwrap();
        let items = r["items"].as_array().unwrap();
        assert!(items.iter().any(|i| i == "TLXptpTimestamp") && items.iter().any(|i| i == "Other"), "{r}");
        let profiles = r["profiles"].as_array().unwrap();
        assert!(profiles.iter().any(|p| p == "ST12-1"), "{r}");
        assert_eq!(r["st12Frame"], 1500);
        assert!(r["st12Tick"].as_i64().is_some(), "{r}");
        assert!(r["problems"].as_object().is_some());
        assert_eq!(r["ptp"]["seconds"], 1000);
    }

    #[test]
    fn a_file_is_read_and_bad_input_is_an_error_and_never_a_panic() {
        let dir = std::env::temp_dir().join(format!("cfa4-tlx-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("label.json");
        std::fs::write(&file, LABEL).unwrap();
        let mut s = Session::default();
        let r = s.execute(CMD, json!({"path": file.display().to_string()})).unwrap();
        assert!(r["profiles"].is_array());
        let big = dir.join("big.json");
        std::fs::write(&big, " ".repeat(MAX_JSON_BYTES + 1)).unwrap();
        for p in [
            json!({}),
            json!({"json": ""}),
            json!({"json": "not json"}),
            json!({"json": "{\"TLXst12\":{\"timeAddress\":[1,2]}}"}),
            json!({"json": LABEL, "fps": 0.0}),
            json!({"json": LABEL, "fps": -3.0}),
            json!({"path": "/nonexistent/label.json"}),
            json!({"path": dir.display().to_string()}),
            json!({"path": big.display().to_string()}),
            json!({"json": 5}),
        ] {
            let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| s.execute(CMD, p.clone())));
            assert!(r.is_ok(), "{p}");
            assert!(r.unwrap().is_err(), "{p} must be refused");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
