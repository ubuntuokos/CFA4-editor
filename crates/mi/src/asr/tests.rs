use super::*;

fn t(s: f64) -> Tick {
    Tick((s * 254_016_000_000.0) as i64)
}

fn w(text: &str, a: f64, b: f64, lang: Option<&str>, speaker: Option<u32>) -> AsrWord {
    AsrWord { text: text.into(), start: t(a), end: t(b), speaker, language: lang.map(str::to_owned) }
}

#[test]
fn a_language_change_ends_the_line_and_each_line_has_its_own_language() {
    let words = [
        w("Jó", 0.0, 0.3, Some("hu"), None),
        w("napot", 0.3, 0.7, Some("hu"), None),
        w("hello", 0.8, 1.1, Some("en"), None),
        w("there", 1.1, 1.5, Some("en"), None),
    ];
    let out = group_words(&words, "hu", &Limits::default()).expect("lines");
    assert_eq!(out.skipped, 0);
    let got: Vec<(&str, &str)> = out.lines.iter().map(|l| (l.text.as_str(), l.lang.as_str())).collect();
    assert_eq!(got, [("Jó napot", "hu"), ("hello there", "en")]);
    assert_eq!(out.lines[0].anchor.start(), t(0.0));
    assert_eq!(out.lines[0].anchor.end(), t(0.7));
}

#[test]
fn words_without_a_language_take_the_transcripts_and_codes_are_lower_cased() {
    let out = group_words(&[w("szia", 0.0, 0.4, None, None), w("hi", 0.4, 0.6, Some("EN"), None)], "HU", &Limits::default()).expect("lines");
    let langs: Vec<&str> = out.lines.iter().map(|l| l.lang.as_str()).collect();
    assert_eq!(langs, ["hu", "en"]);
}

#[test]
fn speaker_pause_duration_and_word_limits_end_a_line() {
    let l = Limits { max_pause: t(1.0), max_duration: t(2.0), max_words: 3 };
    let s = group_words(&[w("a", 0.0, 0.2, None, Some(0)), w("b", 0.2, 0.4, None, Some(1))], "hu", &l).expect("speaker");
    assert_eq!(s.lines.len(), 2);
    let p = group_words(&[w("a", 0.0, 0.2, None, None), w("b", 1.5, 1.7, None, None)], "hu", &l).expect("pause");
    assert_eq!(p.lines.len(), 2);
    let d = group_words(&[w("a", 0.0, 1.0, None, None), w("b", 1.0, 1.9, None, None), w("c", 1.9, 2.5, None, None)], "hu", &l).expect("duration");
    assert_eq!(d.lines.iter().map(|x| x.words).collect::<Vec<_>>(), [2, 1]);
    let n: Vec<AsrWord> = (0..7).map(|i| w("x", f64::from(i) * 0.1, f64::from(i) * 0.1 + 0.1, None, None)).collect();
    let words = group_words(&n, "hu", &l).expect("words");
    assert_eq!(words.lines.iter().map(|x| x.words).collect::<Vec<_>>(), [3, 3, 1]);
}

#[test]
fn hostile_words_are_skipped_and_hostile_limits_refused() {
    let words = [
        w("   ", 0.0, 1.0, None, None),
        w("back", 2.0, 1.0, None, None),
        AsrWord { text: "neg".into(), start: Tick(-5), end: Tick(5), speaker: None, language: None },
        AsrWord { text: "huge".into(), start: Tick(i64::MAX - 1), end: Tick(i64::MAX), speaker: None, language: None },
        AsrWord { text: "after".into(), start: Tick(i64::MAX), end: Tick(i64::MAX), speaker: None, language: None },
        w("ok", 3.0, 3.2, Some("  "), None),
    ];
    let out = group_words(&words, "hu", &Limits::default()).expect("lines");
    assert!(out.skipped >= 3, "{out:?}");
    assert!(out.lines.iter().any(|l| l.text == "ok" && l.lang == "hu"), "{out:?}");
    for bad in [
        Limits { max_words: 0, ..Limits::default() },
        Limits { max_pause: Tick(-1), ..Limits::default() },
        Limits { max_duration: Tick(0), ..Limits::default() },
    ] {
        assert!(group_words(&words, "hu", &bad).is_err());
    }
    assert!(group_words(&[], "hu", &Limits::default()).expect("empty").lines.is_empty());
}
