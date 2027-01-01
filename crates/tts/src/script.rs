//! Script parsing: speech text and pause markers.
//!
//! A pause marker is `[pause <n>s]` or `[pause <n>ms]` (case-insensitive, `n` a decimal number,
//! spaces optional: `[pause 1.5s]`, `[Pause 500 ms]`). Pauses are capped at [`MAX_PAUSE_MS`]. A
//! bracket that is not a well-formed marker is ordinary text. The Text to Speech panel's
//! *Add pause* button inserts `[pause 1s]`.
//!
//! A cue marker `[cue name]` names a moment of the narration. It is not spoken: [`strip_cues`]
//! takes it out before synthesis. `name` is 1 to [`MAX_CUE_NAME`] letters, digits, `-` or `_`;
//! anything else is ordinary text, as with pauses.

/// Longest single pause.
pub const MAX_PAUSE_MS: u32 = 10_000;

/// Slowest and fastest local tempo a `[pace x]` marker may ask for, in thousandths.
pub const PACE_MILLI: std::ops::RangeInclusive<u32> = 500..=2000;
/// Most `[say written=spoken]` markers one script may have.
pub const MAX_SAYS: usize = 100;

/// Take the `[say written=spoken]` markers (pronunciation for the whole script) out of `text`,
/// each replaced by one space. Returns the clean script and `(written, spoken)` pairs.
pub fn strip_says(text: &str) -> Result<(String, Vec<(String, String)>), String> {
    let mut clean = String::with_capacity(text.len());
    let mut says = Vec::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let (before, from) = rest.split_at(open);
        clean.push_str(before);
        let close = from.char_indices().take(MAX_SAY_MARKER).find(|&(_, c)| c == ']').map(|(i, _)| i);
        match close.and_then(|c| Some((c, say_pair(from.get(..=c)?)?))) {
            Some((close, pair)) => {
                if says.len() >= MAX_SAYS {
                    return Err(format!("the script has more than {MAX_SAYS} pronunciations"));
                }
                says.push(pair);
                clean.push(' ');
                rest = from.get(close + 1..).unwrap_or("");
            }
            None => {
                clean.push('[');
                rest = from.get(1..).unwrap_or("");
            }
        }
    }
    clean.push_str(rest);
    Ok((clean, says))
}

/// Longest `[say …]` marker, in characters.
const MAX_SAY_MARKER: usize = 320;

/// `[say SQL=sequel]` → `("SQL", "sequel")`.
fn say_pair(marker: &str) -> Option<(String, String)> {
    let inner = marker.strip_prefix('[')?.strip_suffix(']')?.trim();
    let (head, tail) = inner.split_once(char::is_whitespace)?;
    let (written, spoken) = tail.split_once('=')?;
    let (written, spoken) = (written.trim(), spoken.trim());
    let ok = head.eq_ignore_ascii_case("say") && !written.is_empty() && !written.contains(char::is_whitespace) && !spoken.is_empty();
    ok.then(|| (written.to_string(), spoken.to_string()))
}

/// The thousandths of a `[pace 1.1]` marker, in range or not.
fn pace_marker(marker: &str) -> Option<u32> {
    let inner = marker.strip_prefix('[')?.strip_suffix(']')?.trim();
    let (head, tail) = inner.split_once(char::is_whitespace)?;
    let value: f64 = tail.trim().parse().ok()?;
    (head.eq_ignore_ascii_case("pace") && value.is_finite() && value >= 0.0).then(|| (value.min(1000.0) * 1000.0).round() as u32)
}

/// A piece of a script.
#[derive(Clone, Debug, PartialEq)]
pub enum Segment {
    Speech(String),
    Pause {
        millis: u32,
    },
    /// `[pace x]`: the speech after it is spoken at `x` times the narration's pace.
    Pace {
        milli: u32,
    },
}

/// The marker *Add pause* inserts.
pub const PAUSE_MARKER: &str = "[pause 1s]";

/// Longest cue name, in characters.
pub const MAX_CUE_NAME: usize = 64;
/// Most cues one script may have.
pub const MAX_CUES: usize = 256;

/// A cue marker: its name and the byte position it had in the stripped script.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub name: String,
    pub at: usize,
}

/// Take the cue markers out of `text`, each replaced by one space. Fails on a repeated name or
/// more than [`MAX_CUES`] cues.
pub fn strip_cues(text: &str) -> Result<(String, Vec<Cue>), String> {
    let mut clean = String::with_capacity(text.len());
    let mut cues: Vec<Cue> = Vec::new();
    let mut names = std::collections::HashSet::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let (before, from) = rest.split_at(open);
        clean.push_str(before);
        // a marker is short: don't scan the whole script for each `[`
        let close = from.char_indices().take(MAX_CUE_NAME + 16).find(|&(_, c)| c == ']').map(|(i, _)| i);
        match close.and_then(|c| Some((c, cue_name(from.get(..=c)?)?))) {
            Some((close, name)) => {
                if cues.len() >= MAX_CUES {
                    return Err(format!("the script has more than {MAX_CUES} cues"));
                }
                if !names.insert(name) {
                    return Err(format!("the cue `{name}` is used twice"));
                }
                clean.push(' ');
                cues.push(Cue { name: name.to_string(), at: clean.len() });
                rest = from.get(close + 1..).unwrap_or("");
            }
            None => {
                clean.push('[');
                rest = from.get(1..).unwrap_or("");
            }
        }
    }
    clean.push_str(rest);
    Ok((clean, cues))
}

/// `[cue intro]` → `intro`. None if `marker` is not a cue marker.
fn cue_name(marker: &str) -> Option<&str> {
    let inner = marker.strip_prefix('[')?.strip_suffix(']')?.trim();
    let (head, tail) = inner.split_once(char::is_whitespace)?;
    let name = tail.trim();
    let ok = head.eq_ignore_ascii_case("cue")
        && !name.is_empty()
        && name.chars().count() <= MAX_CUE_NAME
        && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    ok.then_some(name)
}

/// Longest `[pause …]` marker recognised, brackets included (`[pause 123456789012ms]` is 22).
const MAX_MARKER_CHARS: usize = 64;

/// Split `text` into speech and pauses, in order. Empty speech pieces are dropped.
pub fn parse(text: &str) -> Vec<Segment> {
    let mut out = Vec::new();
    let mut speech = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('[') {
        let (before, from) = rest.split_at(open);
        speech.push_str(before);
        // A marker is short; looking only that far keeps each `[` from rescanning (and
        // lowercasing) the rest of a long script.
        let close = from.char_indices().take(MAX_MARKER_CHARS).find(|&(_, c)| c == ']').map(|(i, _)| i);
        if let Some((close, milli)) = close.and_then(|c| Some((c, pace_marker(from.get(..=c)?)?))) {
            flush(&mut out, &mut speech);
            out.push(Segment::Pace { milli });
            rest = from.get(close + 1..).unwrap_or("");
            continue;
        }
        match (close, close.and_then(|c| from.get(..=c)).and_then(pause_millis)) {
            (Some(close), Some(millis)) => {
                flush(&mut out, &mut speech);
                out.push(Segment::Pause { millis });
                rest = from.get(close + 1..).unwrap_or("");
            }
            _ => {
                speech.push('[');
                rest = from.get(1..).unwrap_or("");
            }
        }
    }
    speech.push_str(rest);
    flush(&mut out, &mut speech);
    out
}

fn flush(out: &mut Vec<Segment>, speech: &mut String) {
    if !speech.trim().is_empty() {
        out.push(Segment::Speech(std::mem::take(speech)));
    }
    speech.clear();
}

/// `[pause 1.5s]` → 1500. None if `marker` is not a pause marker.
fn pause_millis(marker: &str) -> Option<u32> {
    let inner = marker.strip_prefix('[')?.strip_suffix(']')?.trim();
    let lower = inner.to_ascii_lowercase();
    let arg = lower.strip_prefix("pause")?.trim();
    let (num, scale) = if let Some(n) = arg.strip_suffix("ms") { (n.trim(), 1.0) } else { (arg.strip_suffix('s')?.trim(), 1000.0) };
    if num.is_empty() || num.len() > 12 || !num.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    let v: f64 = num.parse().ok()?;
    let ms = (v * scale).round();
    if !ms.is_finite() || ms < 0.0 {
        return None;
    }
    Some(ms.min(f64::from(MAX_PAUSE_MS)) as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sp(s: &str) -> Segment {
        Segment::Speech(s.into())
    }

    #[test]
    fn pace_and_say_markers_are_silent() {
        assert_eq!(parse("a [pace 1.25] b"), vec![Segment::Speech("a ".into()), Segment::Pace { milli: 1250 }, Segment::Speech(" b".into())]);
        assert_eq!(parse("[pace fast]"), vec![Segment::Speech("[pace fast]".into())]);
        let (clean, says) = strip_says("[say SQL=ess cue ell] Use SQL. [say x=]").unwrap();
        assert_eq!(clean, "  Use SQL. [say x=]");
        assert_eq!(says, vec![("SQL".to_string(), "ess cue ell".to_string())]);
        assert!(strip_says(&"[say a=b]".repeat(MAX_SAYS + 1)).is_err());
    }

    #[test]
    fn splits_speech_and_pauses() {
        assert_eq!(parse("Hello. [pause 1s] World"), vec![sp("Hello. "), Segment::Pause { millis: 1000 }, sp(" World")]);
        assert_eq!(parse("[Pause 500 ms]Go"), vec![Segment::Pause { millis: 500 }, sp("Go")]);
        assert_eq!(parse("a[pause 1.5s][pause 2s]b"), vec![sp("a"), Segment::Pause { millis: 1500 }, Segment::Pause { millis: 2000 }, sp("b")]);
        assert_eq!(parse(PAUSE_MARKER), vec![Segment::Pause { millis: 1000 }]);
    }

    #[test]
    fn malformed_markers_are_text() {
        assert_eq!(parse("[pause]"), vec![sp("[pause]")]);
        assert_eq!(parse("[pause 1x] a"), vec![sp("[pause 1x] a")]);
        assert_eq!(parse("[pause 1s"), vec![sp("[pause 1s")]);
        assert_eq!(parse("[note] [pause -1s]"), vec![sp("[note] [pause -1s]")]);
        assert_eq!(parse("[[pause 1s]]"), vec![sp("["), Segment::Pause { millis: 1000 }, sp("]")]);
    }

    #[test]
    fn cues_are_stripped() {
        let (clean, cues) = strip_cues("Hello [cue intro] world.[Cue Ábra_2]").unwrap();
        assert_eq!(clean, "Hello   world. ");
        assert_eq!(cues, [Cue { name: "intro".into(), at: 7 }, Cue { name: "Ábra_2".into(), at: clean.len() }]);
        assert_eq!(strip_cues("[cue] [cue a b] [cuex] [cue a").unwrap(), ("[cue] [cue a b] [cuex] [cue a".into(), Vec::new()));
        assert!(strip_cues("[cue a] x [cue a]").is_err());
        let many: String = (0..=MAX_CUES).map(|i| format!("[cue c{i}]")).collect();
        assert!(strip_cues(&many).is_err());
        assert!(strip_cues(&"[".repeat(100_000)).is_ok());
    }

    #[test]
    fn hostile_inputs_never_panic_and_pauses_are_capped() {
        assert_eq!(parse("[pause 999999999999s]"), vec![Segment::Pause { millis: MAX_PAUSE_MS }]);
        assert_eq!(parse("[pause 1e9s]"), vec![sp("[pause 1e9s]")]);
        for s in ["", "[", "]", "[[[[", "日本語[pause 1s]👍", "\u{301}[", "[pause 1.2.3s]", "\0[pause 0s]"] {
            let _ = parse(s);
        }
        assert_eq!(parse("  "), vec![]);
    }

    #[test]
    fn many_open_brackets_parse_in_linear_time() {
        // every `[` used to search (and copy) the whole remainder for its `]`
        let text = format!("{}]", "[".repeat(400_000));
        // a quadratic parse would not finish this input (a hang is the failure signal, not a wall-clock threshold)
        assert_eq!(parse(&text), vec![sp(&text)]);
    }
}
