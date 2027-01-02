use super::*;
use cfa4_time::Tick;

const S: i64 = 254_016_000_000;

struct Fixed(Result<Recognised, fn() -> MiError>);

impl SpeechRecognizer for Fixed {
    fn recognise(&self, _: &str, _: &AtomicBool) -> Result<Recognised, MiError> {
        match &self.0 {
            Ok(r) => Ok(r.clone()),
            Err(e) => Err(e()),
        }
    }
}

fn word(text: &str, from: i64, to: i64) -> AsrWord {
    AsrWord { text: text.into(), start: Tick(from * S / 10), end: Tick(to * S / 10), speaker: None, language: None }
}

fn no_cancel() -> AtomicBool {
    AtomicBool::new(false)
}

#[test]
fn words_become_lines_in_the_recognised_language() {
    let r = Fixed(Ok(Recognised { language: "hu".into(), words: vec![word("jó", 0, 5), word("napot", 5, 10)] }));
    let lines = transcript_stage(&r, "a.mov", &Limits::default(), &no_cancel()).expect("lines");
    assert_eq!(lines.lines.len(), 1);
    assert_eq!(lines.lines[0].text, "jó napot");
    assert_eq!(lines.lines[0].lang, "hu");
}

#[test]
fn an_unusable_language_becomes_undetermined() {
    let r = Fixed(Ok(Recognised { language: "x".into(), words: vec![word("a", 0, 5)] }));
    let lines = transcript_stage(&r, "a.mov", &Limits::default(), &no_cancel()).expect("lines");
    assert_eq!(lines.lines[0].lang, "und");
}

#[test]
fn no_speech_is_no_lines() {
    let r = Fixed(Ok(Recognised::default()));
    let lines = transcript_stage(&r, "a.mov", &Limits::default(), &no_cancel()).expect("lines");
    assert!(lines.lines.is_empty());
}

#[test]
fn a_missing_recogniser_is_unavailable_and_a_cancel_is_a_cancel() {
    let r = Fixed(Err(|| MiError::Unavailable("no worker".into())));
    assert!(matches!(transcript_stage(&r, "a.mov", &Limits::default(), &no_cancel()), Err(MiError::Unavailable(_))));
    let r = Fixed(Ok(Recognised::default()));
    assert!(matches!(transcript_stage(&r, "a.mov", &Limits::default(), &AtomicBool::new(true)), Err(MiError::Cancelled)));
}

#[test]
fn hostile_words_are_skipped_not_fatal() {
    let r = Fixed(Ok(Recognised { language: "en".into(), words: vec![word("", 0, 5), word("back", 9, 3), word("ok", 10, 20)] }));
    let lines = transcript_stage(&r, "a.mov", &Limits::default(), &no_cancel()).expect("lines");
    assert_eq!(lines.lines.len(), 1);
    assert_eq!(lines.skipped, 2);
}
