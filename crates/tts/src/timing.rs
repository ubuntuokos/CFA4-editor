//! Word times of a spoken script: the voice reports when the text it read was said, and this
//! gives those times to the words as they are written.

use std::ops::Range;

use crate::script::Cue;

/// A word of the script as written (punctuation included) and when it is spoken, in samples from
/// the start of the audio; `end` is exclusive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpokenWord {
    pub text: String,
    pub start: u64,
    pub end: u64,
}

/// A cue point and its sample.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpokenCue {
    pub name: String,
    pub sample: u64,
}

/// A stretch of audio and the bytes of the script it reads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub source: Range<usize>,
    pub start: u64,
    pub end: u64,
}

struct Group {
    runs: Range<usize>,
    start: u64,
    end: u64,
}

/// The words of `text`, timed by `pieces` (in script order). `markers` are the parts of `text`
/// that are not words (pause markers). Written words read as one stretch (`3 %`) become one word;
/// one that is not spoken (a lone dash) joins its neighbour, so the words say the whole script.
pub fn words(text: &str, markers: &[Range<usize>], pieces: &[Piece]) -> Vec<SpokenWord> {
    let runs = runs(text, markers);
    let mut groups: Vec<Group> = Vec::new();
    for p in pieces {
        let first = runs.partition_point(|r| r.end <= p.source.start);
        let last = runs.partition_point(|r| r.start < p.source.end);
        if first >= last {
            continue;
        }
        match groups.last_mut() {
            Some(g) if first < g.runs.end => {
                g.runs.end = g.runs.end.max(last);
                g.end = g.end.max(p.end);
            }
            _ => groups.push(Group { runs: first..last, start: p.start, end: p.end.max(p.start) }),
        }
    }
    // unspoken runs: to the word before, the leading ones to the first word
    let mut next = runs.len();
    for (i, g) in groups.iter_mut().enumerate().rev() {
        g.runs.end = next;
        next = g.runs.start;
        if i == 0 {
            g.runs.start = 0;
        }
    }
    let mut at = 0;
    groups
        .into_iter()
        .map(|g| {
            let text = runs.get(g.runs).unwrap_or_default().iter().filter_map(|r| text.get(r.clone())).collect::<Vec<_>>().join(" ");
            let start = g.start.max(at);
            let end = g.end.max(start);
            at = end;
            SpokenWord { text, start, end }
        })
        .collect()
}

/// When each cue happens: the start of the first word written after it, else `end`.
pub fn cues(text: &str, markers: &[Range<usize>], pieces: &[Piece], cues: Vec<Cue>, end: u64) -> Vec<SpokenCue> {
    let runs = runs(text, markers);
    cues.into_iter()
        .map(|c| {
            let word = runs.get(runs.partition_point(|r| r.start < c.at));
            let sample = word.and_then(|w| pieces.iter().find(|p| p.source.end > w.start)).map_or(end, |p| p.start);
            SpokenCue { name: c.name, sample }
        })
        .collect()
}

/// The byte ranges of the written words: separated by white space or a marker.
fn runs(text: &str, markers: &[Range<usize>]) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut open: Option<usize> = None;
    let mut marker = 0;
    for (i, c) in text.char_indices() {
        while markers.get(marker).is_some_and(|m| m.end <= i) {
            marker += 1;
        }
        if c.is_whitespace() || markers.get(marker).is_some_and(|m| m.contains(&i)) {
            if let Some(start) = open.take() {
                out.push(start..i);
            }
        } else if open.is_none() {
            open = Some(i);
        }
    }
    if let Some(start) = open {
        out.push(start..text.len());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(text: &str, part: &str, start: u64, end: u64) -> Piece {
        let at = text.find(part).unwrap_or(0);
        Piece { source: at..at + part.len(), start, end }
    }

    fn texts(w: &[SpokenWord]) -> Vec<&str> {
        w.iter().map(|w| w.text.as_str()).collect()
    }

    #[test]
    fn written_words_keep_their_text() {
        let t = "— It costs $5.50, about 3 % — really.";
        let p = [
            piece(t, "It", 10, 20),
            piece(t, "costs", 20, 30),
            piece(t, "$5.50", 30, 40),
            piece(t, "$5.50", 40, 70),
            piece(t, "about", 70, 80),
            piece(t, "3 %", 80, 90),
            piece(t, "3 %", 90, 99),
            piece(t, "really", 120, 140),
        ];
        let w = words(t, &[], &p);
        assert_eq!(texts(&w), ["— It", "costs", "$5.50,", "about", "3 % —", "really."]);
        assert_eq!((w[2].start, w[2].end), (30, 70));
        assert_eq!((w[4].start, w[4].end), (80, 99));
    }

    #[test]
    fn pause_markers_are_not_words_and_cues_take_the_next_word() {
        let t = "One[pause 1s]two  end";
        let marker = 3..13;
        let p = [piece(t, "One", 0, 5), piece(t, "two", 29, 35), piece(t, "end", 35, 40)];
        assert_eq!(texts(&words(t, std::slice::from_ref(&marker), &p)), ["One", "two", "end"]);
        let c = vec![Cue { name: "a".into(), at: 3 }, Cue { name: "b".into(), at: 18 }, Cue { name: "c".into(), at: t.len() }];
        let c = cues(t, std::slice::from_ref(&marker), &p, c, 50);
        assert_eq!(c.iter().map(|c| c.sample).collect::<Vec<_>>(), [29, 35, 50]);
    }

    #[test]
    fn hostile_pieces_never_panic() {
        let p = [Piece { source: 50..90, start: 9, end: 1 }, Piece { source: 0..0, start: 0, end: 0 }];
        assert_eq!(words("é", &[], &p), Vec::new());
        assert_eq!(words("", &[], &p), Vec::new());
    }
}
