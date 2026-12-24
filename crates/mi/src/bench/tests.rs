use super::*;

fn case(ranked: &[&str], expected: &[&str]) -> RankedCase {
    RankedCase { ranked: ranked.iter().map(|s| (*s).to_owned()).collect(), expected: expected.iter().map(|s| (*s).to_owned()).collect() }
}

fn entry(sha: &str, split: Split) -> CorpusEntry {
    CorpusEntry {
        dataset: "H1".into(),
        name: "fleurs-hu".into(),
        url: "https://example.org/fleurs-hu.tar".into(),
        pinned: "rev-1234".into(),
        sha256: sha.into(),
        licence: "CC-BY-4.0".into(),
        split,
    }
}

const SHA_A: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SHA_B: &str = "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn wilson_interval_matches_known_values_and_stays_in_range() {
    let p = Proportion::new(95, 100).expect("p");
    assert!((p.value - 0.95).abs() < 1e-12);
    assert!((p.low - 0.8882).abs() < 1e-3 && (p.high - 0.9785).abs() < 1e-3, "{p:?}");
    let all = Proportion::new(10, 10).expect("all");
    assert!(all.high <= 1.0 && all.low > 0.69 && all.low < 0.73, "{all:?}");
    let none = Proportion::new(0, 10).expect("none");
    assert!(none.low >= 0.0 && none.high > 0.27 && none.high < 0.31, "{none:?}");
    assert!(Proportion::new(0, 0).is_err() && Proportion::new(3, 2).is_err());
}

#[test]
fn a_target_is_met_only_when_the_whole_interval_clears_it() {
    let small = Proportion::new(19, 20).expect("small");
    assert_eq!(Outcome::of_at_least(Some(&small), 0.95), Outcome::Inconclusive, "95% of 20 cannot prove 95%");
    let big = Proportion::new(990, 1000).expect("big");
    assert_eq!(Outcome::of_at_least(Some(&big), 0.95), Outcome::MeetsTarget);
    let bad = Proportion::new(500, 1000).expect("bad");
    assert_eq!(Outcome::of_at_least(Some(&bad), 0.95), Outcome::BelowTarget);
    assert_eq!(Outcome::of_at_least(None, 0.95), Outcome::NotMeasured);
    let low_wer = Proportion::new(50, 1000).expect("wer");
    assert_eq!(Outcome::of_at_most(Some(&low_wer), 0.15), Outcome::MeetsTarget);
    let high_wer = Proportion::new(300, 1000).expect("wer");
    assert_eq!(Outcome::of_at_most(Some(&high_wer), 0.15), Outcome::BelowTarget);
    assert_eq!(Outcome::of_at_most(None, 0.15), Outcome::NotMeasured);
}

#[test]
fn the_required_sample_size_follows_the_normal_approximation_and_refuses_nonsense() {
    assert_eq!(required_samples(0.5, 0.05).expect("n"), 385);
    assert_eq!(required_samples(0.95, 0.03).expect("n"), 203);
    assert_eq!(required_samples(1.0, 0.03).expect("n"), 1, "no variance: the floor is one sample");
    for (p, h) in [(-0.1, 0.05), (1.1, 0.05), (f64::NAN, 0.05), (0.5, 0.0), (0.5, f64::NAN), (0.5, 0.9)] {
        assert!(required_samples(p, h).is_err(), "{p} {h}");
    }
}

#[test]
fn recall_at_k_counts_a_case_when_any_expected_id_is_among_the_first_k() {
    let cases = [case(&["a", "b", "c"], &["c"]), case(&["x", "y", "z"], &["a"]), case(&["q"], &["q", "r"])];
    assert_eq!(recall_at_k(&cases, 3).expect("r3").hits, 2);
    assert_eq!(recall_at_k(&cases, 2).expect("r2").hits, 1, "`c` is third");
    assert_eq!(recall_at_k(&cases, 1).expect("r1").total, 3);
    assert!(recall_at_k(&cases, 0).is_err() && recall_at_k(&cases, MAX_K + 1).is_err());
    assert!(recall_at_k(&[], 10).is_err());
    assert!(recall_at_k(&[case(&["a"], &[])], 10).is_err(), "no expected result: refused, not counted as a miss");
}

#[test]
fn the_nearest_rank_percentile_is_exact_and_bounded() {
    let v: Vec<u64> = (1..=100).collect();
    assert_eq!(percentile_us(&v, 95.0).expect("p95"), 95);
    assert_eq!(percentile_us(&v, 100.0).expect("p100"), 100);
    assert_eq!(percentile_us(&v, 0.0).expect("p0"), 1);
    assert_eq!(percentile_us(&[7], 95.0).expect("one"), 7);
    assert_eq!(percentile_us(&[9, 1, 5], 50.0).expect("unsorted"), 5);
    assert!(percentile_us(&[], 95.0).is_err() && percentile_us(&v, 101.0).is_err() && percentile_us(&v, f64::NAN).is_err());
}

#[test]
fn micro_wer_weights_by_reference_words_and_survives_hostile_rates() {
    // 1 error in 2 words, 1 error in 8 words: macro would be 0.3125, micro is 2/10
    let w = micro_wer(&[Utterance { rate: 0.5, reference_words: 2 }, Utterance { rate: 0.125, reference_words: 8 }]).expect("wer");
    assert_eq!((w.hits, w.total), (2, 10));
    assert!((w.value - 0.2).abs() < 1e-12);
    // insertions can push a rate over 1: the interval still has hits <= total
    assert!(micro_wer(&[Utterance { rate: 3.0, reference_words: 2 }]).is_ok());
    for bad in [
        Utterance { rate: f64::NAN, reference_words: 5 },
        Utterance { rate: -0.1, reference_words: 5 },
        Utterance { rate: 0.1, reference_words: 0 },
        Utterance { rate: f64::INFINITY, reference_words: 5 },
    ] {
        assert!(micro_wer(&[bad]).is_err(), "{bad:?}");
    }
    assert!(micro_wer(&[]).is_err());
    assert!(micro_wer(&[Utterance { rate: 1e30, reference_words: u64::MAX }]).is_err());
    assert!(
        micro_wer(&[Utterance { rate: 0.0, reference_words: u64::MAX }, Utterance { rate: 0.0, reference_words: 1 }]).is_err(),
        "word count overflow is an error"
    );
}

#[test]
fn the_manifest_refuses_unpinned_unhashed_unlicensed_and_leaking_entries() {
    assert!(validate_manifest(&[entry(SHA_A, Split::Train), entry(SHA_B, Split::FinalTest)]).is_ok());
    let mut e = entry(SHA_A, Split::Train);
    e.url = "http://example.org/x".into();
    assert!(e.validate().is_err(), "plain http");
    for pinned in ["latest", "main", "HEAD", "", "  "] {
        let mut e = entry(SHA_A, Split::Train);
        e.pinned = pinned.into();
        assert!(e.validate().is_err(), "{pinned:?}");
    }
    for sha in ["", "abc", &SHA_A.to_uppercase(), &SHA_A.replace('a', "g")] {
        assert!(entry(sha, Split::Train).validate().is_err(), "{sha:?}");
    }
    for licence in ["unknown", "TBD", "?", ""] {
        let mut e = entry(SHA_A, Split::Train);
        e.licence = licence.into();
        assert!(e.validate().is_err(), "{licence:?}");
    }
    assert!(validate_manifest(&[entry(SHA_A, Split::Selection), entry(SHA_A, Split::FinalTest)]).is_err(), "one file in two splits");
    assert!(validate_manifest(&[entry(SHA_A, Split::Train), entry(SHA_A, Split::Train)]).is_ok(), "a repeat in the same split is harmless");
    assert!(validate_manifest(&[]).is_err());
}

fn report() -> Report {
    let p = Proportion::new(990, 1000).expect("p");
    Report {
        plan: "CFA4-MEDIA-INTELLIGENCE-001".into(),
        command: "cfa4-cli mi bench --corpus manifest.json".into(),
        commit: "624460b7".into(),
        hardware: Hardware::CpuOnly,
        model: "ggml-small.bin".into(),
        model_sha256: SHA_B.into(),
        normalisation: "lower case, punctuation removed, hyphen split".into(),
        corpus: vec![entry(SHA_A, Split::FinalTest)],
        measurements: vec![Measurement {
            metric: "lexical_recall_at_10".into(),
            split: Split::FinalTest,
            value: p.value,
            interval: Some((p.low, p.high)),
            samples: p.total,
            target: Some(0.95),
            outcome: Outcome::of_at_least(Some(&p), 0.95),
        }],
    }
}

#[test]
fn a_report_must_be_reproducible_and_consistent() {
    let r = report();
    assert!(r.validate().is_ok());
    let json = serde_json::to_string(&r).expect("json");
    let back = serde_json::from_str::<Report>(&json).expect("back");
    assert!(back.validate().is_ok() && back.corpus == r.corpus && back.model_sha256 == r.model_sha256, "the report survives a round trip");
    assert!((back.measurements[0].value - r.measurements[0].value).abs() < 1e-12);
    assert!(json.contains("\"outcome\":\"meets_target\"") && json.contains("\"hardware\":\"cpu_only\""), "{json}");
    let mut no_cmd = report();
    no_cmd.command = " ".into();
    assert!(no_cmd.validate().is_err());
    let mut bad_model = report();
    bad_model.model_sha256 = "x".into();
    assert!(bad_model.validate().is_err());
    let mut outside = report();
    outside.measurements[0].interval = Some((0.1, 0.2));
    assert!(outside.validate().is_err(), "the interval must contain the value");
    let mut nan = report();
    nan.measurements[0].value = f64::NAN;
    assert!(nan.validate().is_err());
    let mut unmeasured = report();
    unmeasured.measurements[0].outcome = Outcome::NotMeasured;
    assert!(unmeasured.validate().is_err());
}

mod runner {
    use cfa4_time::Tick;

    use super::*;
    use crate::anchor::TimeAnchor;
    use crate::index::{IndexPriority, MAX_HITS, MediaIndex, MemoryIndex};
    use crate::provenance::Provenance;

    fn at(s: i64) -> TimeAnchor {
        let t = |x: i64| Tick(x * 254_016_000_000);
        TimeAnchor::new(t(s), t(s + 2)).expect("anchor")
    }

    fn index() -> MemoryIndex {
        let i = MemoryIndex::new();
        i.request_index("/m/a.mov", IndexPriority::Requested).expect("request");
        i.add_text("/m/a.mov", at(1), "Árvíztűrő tükörfúrógép a műhelyben", Provenance::SourceDerived).expect("line");
        i.add_text("/m/a.mov", at(5), "a kutya a parton fut", Provenance::SourceDerived).expect("line");
        i
    }

    fn case(query: &str, path: &str, second: i64) -> LexicalCase {
        LexicalCase { query: query.into(), expected: vec![(path.into(), at(second).start().0)] }
    }

    #[test]
    fn the_runner_finds_accentless_queries_and_counts_misses() {
        let idx = index();
        let cases = [case("arvizturo muhelyben", "/m/a.mov", 1), case("KUTYA parton", "/m/a.mov", 5), case("macska", "/m/a.mov", 5)];
        let run = run_lexical(&idx, &cases, 10).expect("run");
        assert_eq!((run.recall.hits, run.recall.total), (2, 3), "the third case is a real miss");
        assert_eq!(run.latencies_us.len(), 3);
        let lines = lexical_measurements(&run, Split::Selection).expect("lines");
        assert_eq!(lines[0].metric, "lexical_recall_at_10_path_time_order");
        assert_eq!(lines[0].outcome, Outcome::BelowTarget, "2 of 3: even the upper bound is under 95%");
        assert_eq!(lines[1].outcome, Outcome::Inconclusive, "three latencies cannot give a p95");
        assert!(lines.iter().all(|m| m.samples == 3 && m.value.is_finite()));
    }

    #[test]
    fn hostile_input_is_an_error_not_a_miss() {
        let idx = index();
        let good = case("kutya", "/m/a.mov", 5);
        assert!(run_lexical(&idx, &[], 10).is_err());
        assert!(run_lexical(&idx, std::slice::from_ref(&good), 0).is_err());
        assert!(run_lexical(&idx, std::slice::from_ref(&good), MAX_HITS + 1).is_err());
        assert!(run_lexical(&idx, &[LexicalCase { query: "kutya".into(), expected: vec![] }], 10).is_err());
        assert!(run_lexical(&idx, &[LexicalCase { query: "   ".into(), expected: good.expected.clone() }], 10).is_err(), "an empty query fails the run");
        assert!(run_lexical(&idx, &[LexicalCase { query: "a\0b".into(), expected: good.expected }], 10).is_err());
    }

    #[test]
    fn a_target_exists_only_for_recall_at_ten() {
        let idx = index();
        let run = run_lexical(&idx, &[case("kutya", "/m/a.mov", 5)], 5).expect("run");
        let lines = lexical_measurements(&run, Split::Train).expect("lines");
        assert_eq!(lines[0].target, None);
        assert_eq!(lines[1].target, Some(TARGET_SEARCH_P95_US));
    }

    #[test]
    fn twenty_fast_searches_meet_the_latency_target_and_enough_hits_meet_recall() {
        let idx = index();
        let cases: Vec<LexicalCase> = (0..MIN_LATENCY_SAMPLES.max(400)).map(|_| case("kutya", "/m/a.mov", 5)).collect();
        let run = run_lexical(&idx, &cases, 10).expect("run");
        let lines = lexical_measurements(&run, Split::FinalTest).expect("lines");
        assert_eq!(lines[0].outcome, Outcome::MeetsTarget, "400 of 400 clears 95%");
        assert_eq!(lines[1].outcome, Outcome::MeetsTarget);
        assert!(lines.iter().all(|m| m.outcome != Outcome::NotMeasured));
    }
}
