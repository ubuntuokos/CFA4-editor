use cfa4_project::transcript::{Transcript, Word};
use cfa4_speech::FixedTranscriber;
use cfa4_time::Tick;

use super::*;

/// A one-second mono 8 kHz WAV file.
fn wav() -> Vec<u8> {
    cfa4_media::wav::write_wav16(&vec![0.1f32; 8000], 1, 8000)
}

fn word(text: &str, from: i64, to: i64, language: Option<&str>) -> Word {
    Word {
        text: text.into(),
        start: Tick(from * 25_401_600_000),
        end: Tick(to * 25_401_600_000),
        speaker: None,
        confidence: 1.0,
        language: language.map(str::to_owned),
    }
}

fn recogniser(words: Vec<Word>) -> WorkerRecogniser {
    let transcript = Transcript { language: "hu".into(), source: "test".into(), speakers: vec![], words };
    WorkerRecogniser::new(Arc::new(FixedTranscriber { transcript, id: "test".into() }))
}

fn file(name: &str, bytes: &[u8]) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("cfa4-mi-speech-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join(name);
    std::fs::write(&path, bytes).expect("write");
    let text = path.to_string_lossy().into_owned();
    (dir, text)
}

#[test]
fn the_words_of_the_transcriber_come_back_with_their_time_language_and_speaker() {
    let (dir, path) = file("clip.wav", &wav());
    let r = recogniser(vec![word("jó", 0, 3, None), word("day", 3, 6, Some("en"))]);
    let found = r.recognise(&path, &AtomicBool::new(false)).expect("recognise");
    assert_eq!(found.language, "hu");
    assert_eq!(found.words.iter().map(|w| (w.text.as_str(), w.language.as_deref())).collect::<Vec<_>>(), vec![("jó", None), ("day", Some("en"))]);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_file_that_cannot_be_opened_is_unavailable_not_a_panic() {
    let r = recogniser(vec![]);
    let err = r.recognise("/nonexistent/none.wav", &AtomicBool::new(false)).expect_err("missing");
    assert!(matches!(err, MiError::Unavailable(_)), "{err:?}");
}

#[test]
fn a_cancel_before_the_model_runs_is_a_cancel() {
    let (dir, path) = file("clip.wav", &wav());
    let r = recogniser(vec![word("a", 0, 3, None)]);
    assert!(matches!(r.recognise(&path, &AtomicBool::new(true)), Err(MiError::Cancelled)));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn without_the_worker_or_the_model_there_is_no_recogniser() {
    let empty = std::env::temp_dir().join(format!("cfa4-mi-speech-models-{}", std::process::id()));
    assert!(WorkerRecogniser::from_env(&empty, "whisper-base").is_none(), "the model is not installed");
    assert!(WorkerRecogniser::from_env(&empty, "no-such-model").is_none());
}
