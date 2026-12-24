//! `cfa4-cli mi-bench lexical` — the lexical measurement of the Media Intelligence plan (F0.6, MI-F2.5).
//!
//! Runs a fixed case file against the media index of the configured store and prints the measurements
//! (Recall@K with its 95 % interval, search p95) as JSON. It reads no corpus and no model: the cases
//! and the already indexed transcript lines are the input. The report that goes with a full
//! measurement (corpus manifest, model, hardware) is assembled from this output by the person
//! running it (`cfa4_mi::bench::Report::validate` checks it).

use std::time::Duration;

use cfa4_mi::bench::{LexicalCase, Split, lexical_measurements, run_lexical};
use cfa4_mi::index::MAX_HITS;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::args::Args;

const MAX_CASE_FILE: u64 = 64 * 1024 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CaseFile {
    query: String,
    expected: Vec<Expected>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Expected {
    path: String,
    /// The start of the right segment, in `Tick`s.
    start_tick: i64,
}

/// Parse the case file: a JSON array of `{"query", "expected": [{"path", "start_tick"}]}`.
fn parse_cases(text: &str) -> Result<Vec<LexicalCase>, String> {
    let raw: Vec<CaseFile> = serde_json::from_str(text).map_err(|e| format!("the case file: {e}"))?;
    Ok(raw.into_iter().map(|c| LexicalCase { query: c.query, expected: c.expected.into_iter().map(|e| (e.path, e.start_tick)).collect() }).collect())
}

fn parse_split(s: &str) -> Result<Split, String> {
    serde_json::from_value(Value::String(s.to_owned())).map_err(|_| "--split must be train, selection or final_test".to_owned())
}

/// `mi-bench lexical --cases FILE [--k 10] [--split selection]`
pub fn lexical_if(sub: Option<&str>, a: &Args) -> Option<Result<Value, String>> {
    (sub == Some("lexical")).then(|| lexical(a))
}

fn lexical(a: &Args) -> Result<Value, String> {
    let path = a.opt("--cases").ok_or("mi-bench lexical --cases cases.json [--k 10] [--split train|selection|final_test]")?;
    let k = match a.opt("--k") {
        Some(s) => s.parse::<usize>().map_err(|_| "--k must be a number".to_owned())?,
        None => 10,
    };
    if k == 0 || k > MAX_HITS {
        return Err(format!("--k must be 1..={MAX_HITS}"));
    }
    let split = parse_split(a.opt("--split").unwrap_or("selection"))?;
    let meta = std::fs::metadata(path).map_err(|e| format!("{path}: {e}"))?;
    if meta.len() > MAX_CASE_FILE {
        return Err(format!("{path}: larger than {MAX_CASE_FILE} bytes"));
    }
    let cases = parse_cases(&std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?)?;
    let config = cfa4_store::StoreConfig::load().map_err(|e| format!("store: {e}"))?;
    let index = cfa4_store::mi_engine::StoreIndex::start(config, Duration::from_secs(10)).map_err(|e| format!("store: {e}"))?;
    let run = run_lexical(&index, &cases, k).map_err(|e| e.to_string())?;
    let measurements = lexical_measurements(&run, split).map_err(|e| e.to_string())?;
    Ok(json!({ "cases": cases.len(), "k": k, "split": split, "measurements": measurements }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cases_parse_and_unknown_fields_are_refused() {
        let ok = parse_cases(r#"[{"query":"hello","expected":[{"path":"a.mp4","start_tick":0}]}]"#).unwrap_or_default();
        assert_eq!(ok.len(), 1);
        assert_eq!(ok[0].expected, vec![("a.mp4".to_owned(), 0)]);
        assert!(parse_cases(r#"[{"query":"x","expected":[],"extra":1}]"#).is_err());
        assert!(parse_cases("{").is_err());
    }

    #[test]
    fn split_names_are_the_plans() {
        assert_eq!(parse_split("final_test"), Ok(Split::FinalTest));
        assert!(parse_split("test").is_err());
    }
}
