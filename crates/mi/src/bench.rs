//! The measurement frame of the Hungarian benchmark (CFA4-MEDIA-INTELLIGENCE-001, F0.6).
//!
//! Pure arithmetic and records, no I/O: the Recall@K of ranked search results, the nearest-rank
//! percentile of latencies, the micro-averaged word error rate, a Wilson 95% confidence interval
//! for every proportion, the sample size a target needs, the corpus manifest (pinned source and
//! SHA-256, three separate splits, no corpus in the repository) and the report that carries the
//! command, the commit, the model hash and the machine.
//!
//! A target from the plan (FINAL 2.0 §13) is a **goal until measured**: [`Outcome`] says
//! `NotMeasured`, `Inconclusive` (the sample is too small to tell), `BelowTarget` or `MeetsTarget`,
//! and `MeetsTarget` needs the *lower* bound of the interval to reach the target, never the point
//! value. Every number from a caller is hostile: no panic, no division by zero, bounded input.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::MiError;

/// The most cases, utterances, latencies or corpus entries one measurement takes (bounded allocation).
pub const MAX_ITEMS: usize = 1_000_000;
/// The largest `K` of a Recall@K.
pub const MAX_K: usize = 1_000;
/// The 97.5th percentile of the standard normal distribution: a two-sided 95% interval.
const Z95: f64 = 1.959_963_984_540_054;

fn invalid(msg: &str) -> MiError {
    MiError::InvalidRequest(msg.to_owned())
}

/// A proportion with its sample: `hits` of `total`, and the Wilson 95% interval around it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Proportion {
    pub hits: u64,
    pub total: u64,
    pub value: f64,
    pub low: f64,
    pub high: f64,
}

impl Proportion {
    /// `hits` of `total` (`total > 0`, `hits <= total`).
    pub fn new(hits: u64, total: u64) -> Result<Self, MiError> {
        if total == 0 {
            return Err(invalid("a proportion needs at least one sample"));
        }
        if hits > total {
            return Err(invalid("more hits than samples"));
        }
        let n = total as f64;
        let p = hits as f64 / n;
        let z2 = Z95 * Z95;
        let denom = 1.0 + z2 / n;
        let centre = (p + z2 / (2.0 * n)) / denom;
        let half = Z95 * (p * (1.0 - p) / n + z2 / (4.0 * n * n)).sqrt() / denom;
        Ok(Self { hits, total, value: p, low: (centre - half).max(0.0), high: (centre + half).min(1.0) })
    }
}

/// How a measured proportion stands against a target (a lower-is-better target uses [`Outcome::of_at_most`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// No measurement exists yet: the target is only a goal.
    NotMeasured,
    /// The interval contains the target: the sample cannot tell.
    Inconclusive,
    /// The whole interval is on the wrong side of the target.
    BelowTarget,
    /// The whole interval is on the right side of the target.
    MeetsTarget,
}

impl Outcome {
    /// A higher-is-better target (Recall@K): met only when the interval's lower bound reaches it.
    pub fn of_at_least(measured: Option<&Proportion>, target: f64) -> Self {
        match measured {
            None => Self::NotMeasured,
            Some(p) if p.low >= target => Self::MeetsTarget,
            Some(p) if p.high < target => Self::BelowTarget,
            Some(_) => Self::Inconclusive,
        }
    }

    /// A lower-is-better target (WER): met only when the interval's upper bound stays under it.
    pub fn of_at_most(measured: Option<&Proportion>, target: f64) -> Self {
        match measured {
            None => Self::NotMeasured,
            Some(p) if p.high <= target => Self::MeetsTarget,
            Some(p) if p.low > target => Self::BelowTarget,
            Some(_) => Self::Inconclusive,
        }
    }
}

/// The samples a proportion near `expected` needs for a 95% interval of at most ±`half_width`
/// (normal approximation, rounded up). The plan's first task of F0.6: the measurable sample size.
pub fn required_samples(expected: f64, half_width: f64) -> Result<u64, MiError> {
    if !(0.0..=1.0).contains(&expected) || !expected.is_finite() {
        return Err(invalid("the expected proportion must be within 0..=1"));
    }
    if !half_width.is_finite() || !(1e-6..=0.5).contains(&half_width) {
        return Err(invalid("the half width must be within 0.000001..=0.5"));
    }
    let n = Z95 * Z95 * expected * (1.0 - expected) / (half_width * half_width);
    // at the extremes the normal approximation gives 0; one sample is the floor
    Ok((n.ceil() as u64).max(1))
}

/// One search case: the ranked result ids and the ids that count as the right answer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankedCase {
    pub ranked: Vec<String>,
    pub expected: BTreeSet<String>,
}

/// Recall@K over fixed query–expected pairs: the share of cases with an expected id among the first `k` results.
pub fn recall_at_k(cases: &[RankedCase], k: usize) -> Result<Proportion, MiError> {
    if k == 0 || k > MAX_K {
        return Err(invalid("K must be within 1..=1000"));
    }
    if cases.is_empty() || cases.len() > MAX_ITEMS {
        return Err(invalid("the number of cases must be within 1..=1000000"));
    }
    let mut hits = 0u64;
    for case in cases {
        if case.expected.is_empty() {
            return Err(invalid("a case without an expected result cannot be measured"));
        }
        if case.ranked.iter().take(k).any(|id| case.expected.contains(id)) {
            hits += 1;
        }
    }
    Proportion::new(hits, cases.len() as u64)
}

/// The nearest-rank percentile (`pct` within 0..=100) of latencies in microseconds.
pub fn percentile_us(latencies_us: &[u64], pct: f64) -> Result<u64, MiError> {
    if !pct.is_finite() || !(0.0..=100.0).contains(&pct) {
        return Err(invalid("the percentile must be within 0..=100"));
    }
    if latencies_us.is_empty() || latencies_us.len() > MAX_ITEMS {
        return Err(invalid("the number of latencies must be within 1..=1000000"));
    }
    let mut sorted = latencies_us.to_vec();
    sorted.sort_unstable();
    let rank = ((pct / 100.0) * sorted.len() as f64).ceil() as usize;
    Ok(sorted.get(rank.saturating_sub(1)).or(sorted.last()).copied().unwrap_or(0))
}

/// One utterance's WER as `cfa4_speech::word_error_rate` returns it, with its reference word count.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Utterance {
    pub rate: f64,
    pub reference_words: u64,
}

/// The micro-averaged WER: all word errors over all reference words (so a long utterance counts
/// for what it is), with its Wilson interval. The error count is `rate × reference words`, an
/// integer by the definition of the rate, recovered by rounding. The normalisation (case,
/// punctuation, hyphen split) is the one of `cfa4_speech::word_error_rate` and belongs in the report.
pub fn micro_wer(utterances: &[Utterance]) -> Result<Proportion, MiError> {
    if utterances.is_empty() || utterances.len() > MAX_ITEMS {
        return Err(invalid("the number of utterances must be within 1..=1000000"));
    }
    let (mut errors, mut words) = (0u64, 0u64);
    for u in utterances {
        if u.reference_words == 0 || !u.rate.is_finite() || u.rate < 0.0 {
            return Err(invalid("an utterance needs reference words and a finite, non-negative rate"));
        }
        // insertions can push the rate above 1; the count stays an integer
        let e = (u.rate * u.reference_words as f64).round();
        if e > u64::MAX as f64 / 2.0 {
            return Err(invalid("the word error count is out of range"));
        }
        errors = errors.checked_add(e as u64).ok_or_else(|| invalid("the word error count overflows"))?;
        words = words.checked_add(u.reference_words).ok_or_else(|| invalid("the word count overflows"))?;
    }
    // insertions can make errors exceed the reference words: the interval needs hits <= total
    Proportion::new(errors.min(words), words)
}

/// The three data parts, kept apart (plan F0.6): the final test is not touched during model selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Split {
    Train,
    Selection,
    FinalTest,
}

/// One corpus entry of the manifest: where it comes from, under which licence, and its pinned bytes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CorpusEntry {
    /// The plan's data set (`H1`..`H5`).
    pub dataset: String,
    pub name: String,
    /// An `https://` address of the pinned download.
    pub url: String,
    /// The exact version or commit; never `latest`, a branch name or empty.
    pub pinned: String,
    /// Lower-case hex SHA-256 of the downloaded file.
    pub sha256: String,
    /// The licence as the F0.5 table records it; an unknown licence keeps the entry out (R4.3).
    pub licence: String,
    pub split: Split,
}

impl CorpusEntry {
    /// Refuses everything the plan forbids: an unpinned or unhashed source, an unknown licence.
    pub fn validate(&self) -> Result<(), MiError> {
        let text = |s: &str| !s.trim().is_empty() && s.len() <= 512;
        if !text(&self.dataset) || !text(&self.name) {
            return Err(invalid("a corpus entry needs a data set and a name"));
        }
        if !self.url.starts_with("https://") || !text(&self.url) {
            return Err(invalid("the corpus source must be an https address"));
        }
        let pinned = self.pinned.trim().to_ascii_lowercase();
        if !text(&self.pinned) || matches!(pinned.as_str(), "latest" | "main" | "master" | "head") {
            return Err(invalid("the corpus source must be pinned to a version or commit"));
        }
        if self.sha256.len() != 64 || !self.sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(invalid("the corpus SHA-256 must be 64 lower-case hex digits"));
        }
        let licence = self.licence.trim().to_ascii_lowercase();
        if !text(&self.licence) || matches!(licence.as_str(), "unknown" | "?" | "tbd") {
            return Err(invalid("an unknown licence keeps the corpus out"));
        }
        Ok(())
    }
}

/// The corpus manifest: validated entries, and the same file never in two splits.
pub fn validate_manifest(entries: &[CorpusEntry]) -> Result<(), MiError> {
    if entries.is_empty() || entries.len() > MAX_ITEMS {
        return Err(invalid("the manifest must have 1..=1000000 entries"));
    }
    let mut seen: Vec<(&str, Split)> = Vec::new();
    for e in entries {
        e.validate()?;
        match seen.iter().find(|(h, _)| *h == e.sha256) {
            Some((_, split)) if *split != e.split => return Err(invalid("the same file is in two splits")),
            _ => seen.push((&e.sha256, e.split)),
        }
    }
    Ok(())
}

/// The machine of a measurement: CPU-only and GPU runs are reported separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hardware {
    CpuOnly,
    Gpu,
}

/// One measured line of the report.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measurement {
    /// For example `hu_wer`, `lexical_recall_at_10`, `search_p95_us`, `whisper_rtf`.
    pub metric: String,
    pub split: Split,
    pub value: f64,
    /// The interval, where the metric is a proportion.
    pub interval: Option<(f64, f64)>,
    pub samples: u64,
    /// The plan's starting target; `None` where the plan names none (the Whisper speed).
    pub target: Option<f64>,
    pub outcome: Outcome,
}

/// The report: a result without the command, the data version and the commit is not verified (VISION 2.5).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Report {
    pub plan: String,
    pub command: String,
    pub commit: String,
    pub hardware: Hardware,
    /// The model identity: file name and SHA-256 of the weights.
    pub model: String,
    pub model_sha256: String,
    /// The text normalisation of the WER, stated in words.
    pub normalisation: String,
    pub corpus: Vec<CorpusEntry>,
    pub measurements: Vec<Measurement>,
}

impl Report {
    /// A report is acceptable only when it can be reproduced and every measurement is consistent.
    pub fn validate(&self) -> Result<(), MiError> {
        let filled = |s: &str| !s.trim().is_empty();
        if ![&self.command, &self.commit, &self.model, &self.normalisation].iter().all(|s| filled(s)) {
            return Err(invalid("the report needs the command, the commit, the model and the normalisation"));
        }
        if self.model_sha256.len() != 64 || !self.model_sha256.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(invalid("the model SHA-256 must be 64 lower-case hex digits"));
        }
        validate_manifest(&self.corpus)?;
        for m in &self.measurements {
            if !m.value.is_finite() || m.samples == 0 || m.samples > MAX_ITEMS as u64 {
                return Err(invalid("a measurement needs a finite value and a sample count"));
            }
            if let Some((lo, hi)) = m.interval
                && !(lo.is_finite() && hi.is_finite() && lo <= m.value && m.value <= hi)
            {
                return Err(invalid("the interval must contain the measured value"));
            }
            if m.outcome == Outcome::NotMeasured {
                return Err(invalid("a reported measurement cannot be `not_measured`"));
            }
        }
        Ok(())
    }
}

mod runner;
pub use runner::{LexicalCase, LexicalRun, MIN_LATENCY_SAMPLES, TARGET_LEXICAL_RECALL_AT_10, TARGET_SEARCH_P95_US, lexical_measurements, run_lexical};

#[cfg(test)]
mod tests;
