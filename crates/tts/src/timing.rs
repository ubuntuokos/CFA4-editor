//! Word times and named cue points of a synthesized narration (CFA4-EXPLAINER-VIDEO-001 EX-2).
//!
//! Times are sample positions in the [`crate::Audio`]. A word's text is the script's own
//! whitespace-separated word (`$5`, `Dr.`), never the normalized spoken form, so captions made
//! from it equal the script.

use std::ops::Range;

use crate::script::{self, Segment};

/// A script word and when it is heard.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WordTime {
    pub text: String,
    /// First sample.
    pub start: usize,
    /// One past the last sample.
    pub end: usize,
}

/// A `[cue name]` marker and the sample it points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CueTime {
    pub name: String,
    pub at: usize,
}

/// Samples in which the script bytes `source` are spoken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spoken {
    pub source: Range<usize>,
    pub samples: Range<usize>,
}

/// The script's words (byte ranges), pause markers left out.
fn script_words(text: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut cursor = 0;
    for segment in script::parse(text) {
        let Segment::Speech(speech) = segment else { continue };
        let Some(base) = text.get(cursor..).and_then(|rest| rest.find(speech.as_str())).map(|i| cursor + i) else { continue };
        cursor = base + speech.len();
        for word in speech.split_whitespace() {
            // `split_whitespace` yields subslices of `speech`
            let at = base + (word.as_ptr() as usize).saturating_sub(speech.as_ptr() as usize);
            out.push(at..at + word.len());
        }
    }
    out
}

/// Give every script word the time of what was spoken for it. Spoken text covering several words
/// is shared between them by length. A word with nothing to say (a lone dash) is joined to the
/// word before it (or after it, at the start), so no script text is lost.
pub fn align(text: &str, spoken: &[Spoken]) -> Vec<WordTime> {
    let words = script_words(text);
    let mut times: Vec<Option<Range<usize>>> = vec![None; words.len()];
    for s in spoken {
        let first = words.partition_point(|w| w.end <= s.source.start);
        let hit: Vec<usize> = (first..words.len()).take_while(|&i| words.get(i).is_some_and(|w| w.start < s.source.end)).collect();
        let total: usize = hit.iter().filter_map(|&i| words.get(i)).map(Range::len).sum();
        let span = s.samples.end.saturating_sub(s.samples.start);
        let mut done = 0usize;
        for i in hit {
            let len = words.get(i).map_or(0, Range::len);
            let at = |n: usize| s.samples.start + (span as u128 * n as u128 / total.max(1) as u128) as usize;
            let part = at(done)..at(done + len);
            done += len;
            if let Some(t) = times.get_mut(i) {
                *t = Some(match t.take() {
                    Some(old) => old.start.min(part.start)..old.end.max(part.end),
                    None => part,
                });
            }
        }
    }
    let mut out: Vec<WordTime> = Vec::new();
    let mut leading = String::new();
    for (word, time) in words.into_iter().zip(times) {
        let piece = text.get(word).unwrap_or_default();
        match (time, out.last_mut()) {
            (Some(t), _) => {
                let joined = std::mem::take(&mut leading) + piece;
                out.push(WordTime { text: joined, start: t.start, end: t.end });
            }
            (None, Some(last)) => {
                last.text.push(' ');
                last.text.push_str(piece);
            }
            (None, None) => {
                leading.push_str(piece);
                leading.push(' ');
            }
        }
    }
    out
}

/// Quieter than this is silence (peak of a 5 ms window).
const SILENCE: f32 = 0.02;
/// How far before its predicted start a word may be found to begin, ms.
const LEAD_MS: u32 = 150;

/// Pull word times onto the sound. The voice's durations give a word's trailing silence to its
/// last phoneme, and the sound can start a little before the predicted time: so a word ends where
/// its sound ends, and one that follows silence starts where its sound starts.
pub fn snap_to_sound(words: &mut [WordTime], samples: &[f32], rate: u32) {
    let window = (rate as usize / 200).max(1);
    let lead = (u64::from(rate) * u64::from(LEAD_MS) / 1000) as usize;
    let loud = |at: usize| samples.get(at..at.saturating_add(window).min(samples.len())).is_some_and(|w| w.iter().any(|x| x.abs() > SILENCE));
    let mut floor = 0;
    for w in words {
        let (start, end) = (w.start.min(samples.len()), w.end.min(samples.len()));
        // the first sound of the predicted span; a span without any sound is left alone
        let Some(mut first) = (start..end).step_by(window).find(|&at| loud(at)) else {
            floor = w.end;
            continue;
        };
        if first == start {
            // still sounding before the start: walk back to the silence, if one is near
            let limit = start.saturating_sub(lead).max(floor);
            let mut at = start;
            while at >= limit.saturating_add(window) && loud(at - window) {
                at -= window;
            }
            if at >= limit.saturating_add(window) {
                first = at;
            }
        }
        let mut last = end;
        while last > first.saturating_add(window) && !loud(last.saturating_sub(window)) {
            last -= window;
        }
        (w.start, w.end) = (first, last);
        floor = last;
    }
}

/// Place cues (byte positions in `text`) on the next word after them; a cue after the last word
/// goes to `end`.
pub fn place_cues(text: &str, cues: &[script::Cue], words: &[WordTime], end: usize) -> Vec<CueTime> {
    let ranges = script_words(text);
    // the script words each timed word holds (more than one when a silent word was joined)
    let mut starts = Vec::with_capacity(ranges.len());
    for w in words {
        starts.extend(w.text.split_whitespace().map(|_| w.start));
    }
    cues.iter().map(|c| CueTime { name: c.name.clone(), at: starts.get(ranges.partition_point(|r| r.start < c.at)).copied().unwrap_or(end) }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spoken(text: &str, part: &str, samples: Range<usize>) -> Spoken {
        let at = text.find(part).unwrap();
        Spoken { source: at..at + part.len(), samples }
    }

    #[test]
    fn words_keep_the_script_text() {
        let t = "It costs $5 [pause 1s] — today.";
        let w = align(t, &[spoken(t, "It", 0..10), spoken(t, "costs", 10..20), spoken(t, "$5", 20..30), spoken(t, "$5", 30..40), spoken(t, "today", 50..60)]);
        assert_eq!(w.iter().map(|w| w.text.as_str()).collect::<Vec<_>>(), ["It", "costs", "$5 —", "today."]);
        assert_eq!((w[2].start, w[2].end), (20, 40));
    }

    #[test]
    fn one_spoken_stretch_is_shared_between_words() {
        let t = "New York";
        let w = align(t, &[spoken(t, "New York", 0..700)]);
        assert_eq!(w.iter().map(|w| (w.start, w.end)).collect::<Vec<_>>(), [(0, 300), (300, 700)]);
    }

    #[test]
    fn a_silent_first_word_joins_the_next_one() {
        let t = "— Go";
        assert_eq!(align(t, &[spoken(t, "Go", 5..9)]), [WordTime { text: "— Go".into(), start: 5, end: 9 }]);
    }

    #[test]
    fn words_are_pulled_onto_the_sound() {
        // 1 kHz rate: windows of 5 samples; sound at 100..200 and 400..500
        let mut samples = vec![0.0f32; 600];
        for i in (100..200).chain(400..500) {
            samples[i] = 0.5;
        }
        let w = |start, end| WordTime { text: "w".into(), start, end };
        // late start and trailing silence; a predicted start inside silence; a silent span
        let mut words = vec![w(125, 300), w(350, 500), w(520, 600)];
        snap_to_sound(&mut words, &samples, 1000);
        assert_eq!(words.iter().map(|w| (w.start, w.end)).collect::<Vec<_>>(), [(100, 200), (400, 500), (520, 600)]);
        // hostile ranges never panic
        snap_to_sound(&mut [w(usize::MAX, usize::MAX), w(10, 0)], &samples, u32::MAX);
        snap_to_sound(&mut [w(0, 10)], &[], 0);
    }

    #[test]
    fn cues_point_at_the_next_word() {
        let (clean, cues) = script::strip_cues("[cue a]One two [cue b] three [cue c]").unwrap();
        let w = align(&clean, &[spoken(&clean, "One", 0..5), spoken(&clean, "two", 5..9), spoken(&clean, "three", 20..30)]);
        let at: Vec<_> = place_cues(&clean, &cues, &w, 40).into_iter().map(|c| (c.name, c.at)).collect();
        assert_eq!(at, [("a".to_string(), 0), ("b".to_string(), 20), ("c".to_string(), 40)]);
    }
}
