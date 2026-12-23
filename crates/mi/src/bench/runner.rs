//! The lexical runner of the benchmark (F0.6, MI-F2.3): fixed query–expected-segment pairs go
//! through any [`MediaIndex`], and Recall@K and the search latency come out as measurements.
//!
//! The runner takes no corpus and loads no file: the caller hands in the cases and the index, so
//! the same code measures the in-memory index in tests and the database index on the reference
//! machine. The index returns hits in path and time order (not ranked by relevance), so the "first
//! K" of the plan is the first K hits of that order; the metric name says so.

use std::collections::BTreeSet;
use std::time::Instant;

use super::{MAX_ITEMS, Measurement, Outcome, Proportion, RankedCase, Split, percentile_us, recall_at_k};
use crate::error::MiError;
use crate::index::{MAX_HITS, MediaIndex, TextQuery};

/// The starting target of the lexical Recall@10 (FINAL 2.0 §13): a goal until it is measured.
pub const TARGET_LEXICAL_RECALL_AT_10: f64 = 0.95;
/// The starting target of the 95th-percentile search time: 2 s.
pub const TARGET_SEARCH_P95_US: f64 = 2_000_000.0;
/// Fewer latencies than this cannot say anything about a 95th percentile.
pub const MIN_LATENCY_SAMPLES: usize = 20;

/// One fixed case: the query and the segments that are the right answer, as `(path, start tick)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LexicalCase {
    pub query: String,
    pub expected: Vec<(String, i64)>,
}

/// The result of a run.
#[derive(Clone, Debug, PartialEq)]
pub struct LexicalRun {
    pub k: usize,
    pub recall: Proportion,
    pub latencies_us: Vec<u64>,
}

fn segment_id(path: &str, start_tick: i64) -> String {
    format!("{path}#{start_tick}")
}

/// Run every case: search with `limit = k`, time each search, count the cases whose expected segment is among the hits.
pub fn run_lexical(index: &dyn MediaIndex, cases: &[LexicalCase], k: usize) -> Result<LexicalRun, MiError> {
    if k == 0 || k > MAX_HITS {
        return Err(MiError::InvalidRequest(format!("K must be 1..={MAX_HITS}")));
    }
    if cases.is_empty() || cases.len() > MAX_ITEMS {
        return Err(MiError::InvalidRequest("the number of cases must be within 1..=1000000".into()));
    }
    let mut ranked = Vec::with_capacity(cases.len());
    let mut latencies_us = Vec::with_capacity(cases.len());
    for case in cases {
        if case.expected.is_empty() {
            return Err(MiError::InvalidRequest("a case without an expected segment cannot be measured".into()));
        }
        let query = TextQuery { text: case.query.clone(), limit: k, path: None };
        let started = Instant::now();
        // a failing search is an error of the run, never a silent miss
        let hits = index.search(&query)?;
        latencies_us.push(u64::try_from(started.elapsed().as_micros()).unwrap_or(u64::MAX));
        ranked.push(RankedCase {
            ranked: hits.iter().map(|h| segment_id(&h.path, h.anchor.start().0)).collect(),
            expected: case.expected.iter().map(|(p, t)| segment_id(p, *t)).collect::<BTreeSet<_>>(),
        });
    }
    Ok(LexicalRun { k, recall: recall_at_k(&ranked, k)?, latencies_us })
}

/// The report lines of a run: the lexical Recall@K (with its interval) and the p95 search time.
pub fn lexical_measurements(run: &LexicalRun, split: Split) -> Result<Vec<Measurement>, MiError> {
    let p95 = percentile_us(&run.latencies_us, 95.0)?;
    let samples = run.latencies_us.len() as u64;
    // Recall@10 is the plan's target; for another K the plan names none
    let target = (run.k == 10).then_some(TARGET_LEXICAL_RECALL_AT_10);
    let recall_outcome = match target {
        Some(t) => Outcome::of_at_least(Some(&run.recall), t),
        None => Outcome::Inconclusive,
    };
    let p95_outcome = if run.latencies_us.len() < MIN_LATENCY_SAMPLES {
        Outcome::Inconclusive
    } else if (p95 as f64) <= TARGET_SEARCH_P95_US {
        Outcome::MeetsTarget
    } else {
        Outcome::BelowTarget
    };
    Ok(vec![
        Measurement {
            metric: format!("lexical_recall_at_{}_path_time_order", run.k),
            split,
            value: run.recall.value,
            interval: Some((run.recall.low, run.recall.high)),
            samples: run.recall.total,
            target,
            outcome: recall_outcome,
        },
        Measurement {
            metric: "lexical_search_p95_us".into(),
            split,
            value: p95 as f64,
            interval: None,
            samples,
            target: Some(TARGET_SEARCH_P95_US),
            outcome: p95_outcome,
        },
    ])
}
