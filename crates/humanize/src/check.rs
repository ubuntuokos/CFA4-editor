// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Consistency checks between a narration's script, its voice and its captions
//! (`CFA4-HUMANIZER-001` H3, C1–C5). All times are [`Tick`]. A check that cannot measure says
//! [`Verdict::NotCheckable`]; it never passes by default.

use cfa4_time::Tick;

use crate::{Change, HumanizeError, plan_delivery, verify};

/// Longest caption start offset that still counts as in time.
const START_TOLERANCE: Tick = Tick(cfa4_time::TICKS_PER_SECOND / 5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    Pass,
    Partial,
    Drift,
    NotCheckable,
}

impl Verdict {
    pub fn id(self) -> &'static str {
        match self {
            Verdict::Pass => "pass",
            Verdict::Partial => "partial",
            Verdict::Drift => "drift",
            Verdict::NotCheckable => "notCheckable",
        }
    }
}

/// A word or a caption with its place on the timeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timed {
    pub text: String,
    pub start: Tick,
    pub end: Tick,
}

/// One narration clip, as the checks see it.
#[derive(Clone, Debug, Default)]
pub struct CheckInput {
    /// The words heard on the timeline, from the voice's own word times.
    pub words: Vec<Timed>,
    /// The captions over the clip, in time order.
    pub captions: Vec<Timed>,
    /// The narration script, with its markers.
    pub script: String,
    /// Length of the speech on the timeline.
    pub speech: Tick,
    /// The length the speech should have.
    pub target: Option<Tick>,
    /// Speech recognition of the generated audio, when there is one.
    pub heard: Option<String>,
    pub terms: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// `C1` … `C5`.
    pub check: &'static str,
    pub verdict: Verdict,
    pub at: Option<(Tick, Tick)>,
    /// English source string of the explanation; the UI translates it.
    pub message_key: &'static str,
}

fn finding(check: &'static str, verdict: Verdict, message_key: &'static str) -> Finding {
    Finding { check, verdict, at: None, message_key }
}

fn tokens(text: &str) -> impl Iterator<Item = String> + '_ {
    text.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase()).filter(|w| !w.is_empty())
}

/// C1: the captions say the spoken words, and each starts with its first word.
fn captions_match(input: &CheckInput) -> Finding {
    const C: &str = "C1";
    if input.words.is_empty() {
        return finding(C, Verdict::NotCheckable, "The voice gave no word times");
    }
    if input.captions.is_empty() {
        return finding(C, Verdict::NotCheckable, "There are no captions over the narration");
    }
    let spoken: Vec<(String, &Timed)> = input.words.iter().flat_map(|w| tokens(&w.text).map(move |t| (t, w))).collect();
    let mut next = 0;
    let mut late = None;
    for c in &input.captions {
        for (i, token) in tokens(&c.text).enumerate() {
            let Some((word, at)) = spoken.get(next) else {
                return Finding { at: Some((c.start, c.end)), ..finding(C, Verdict::Drift, "The captions and the speech say different words") };
            };
            if *word != token {
                return Finding { at: Some((c.start, c.end)), ..finding(C, Verdict::Drift, "The captions and the speech say different words") };
            }
            if i == 0 && c.start.0.saturating_sub(at.start.0).saturating_abs() > START_TOLERANCE.0 {
                late = late.or(Some((c.start, c.end)));
            }
            next += 1;
        }
    }
    if let Some((word, w)) = spoken.get(next) {
        debug_assert!(!word.is_empty());
        return Finding { at: Some((w.start, w.end)), ..finding(C, Verdict::Drift, "The captions and the speech say different words") };
    }
    match late {
        Some(at) => Finding { at: Some(at), ..finding(C, Verdict::Partial, "A caption starts more than 200 ms from its speech") },
        None => finding(C, Verdict::Pass, "The captions follow the speech"),
    }
}

/// C2: the speech is within 5 % of the target length.
fn length_match(input: &CheckInput) -> Finding {
    const C: &str = "C2";
    match input.target {
        Some(t) if t > Tick::ZERO && input.speech > Tick::ZERO => {
            if i128::from(input.speech.0.saturating_sub(t.0).saturating_abs()) * 20 <= i128::from(t.0) {
                finding(C, Verdict::Pass, "The speech is within 5% of the target length")
            } else {
                finding(C, Verdict::Drift, "The speech misses the target length by more than 5%")
            }
        }
        _ => finding(C, Verdict::NotCheckable, "No target length was given"),
    }
}

/// C3: numbers, names and terms of the script are recognised again in the audio. Speech
/// recognition can be wrong, so this only warns.
fn protected_heard(input: &CheckInput) -> Result<Finding, HumanizeError> {
    const C: &str = "C3";
    let Some(heard) = input.heard.as_deref() else {
        return Ok(finding(C, Verdict::NotCheckable, "The narration audio has no transcript"));
    };
    let script = plan_delivery(&input.script)?.phrases.into_iter().map(|p| p.text).collect::<Vec<_>>().join(" ");
    Ok(match verify(&script, heard, &input.terms) {
        Err(HumanizeError::Violations(v)) if v.iter().any(|v| v.change == Change::Missing) => {
            finding(C, Verdict::Partial, "Some protected content was not recognised in the audio")
        }
        Ok(_) | Err(HumanizeError::Violations(_)) => finding(C, Verdict::Pass, "The protected content is recognised in the audio"),
        Err(e) => return Err(e),
    })
}

/// Run C1–C5. Character voice and audio–picture offset are never measured here.
pub fn check(input: &CheckInput) -> Result<Vec<Finding>, HumanizeError> {
    Ok(vec![
        captions_match(input),
        length_match(input),
        protected_heard(input)?,
        finding("C4", Verdict::NotCheckable, "There are no character voice profiles"),
        finding("C5", Verdict::NotCheckable, "Audio and picture offset needs a person to review it"),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(ms: i64) -> Tick {
        Tick::from_units(ms, 1000)
    }

    fn timed(text: &str, start: i64, end: i64) -> Timed {
        Timed { text: text.into(), start: at(start), end: at(end) }
    }

    fn input() -> CheckInput {
        CheckInput {
            words: vec![timed("It", 0, 200), timed("costs", 200, 600), timed("50%", 600, 900), timed("more.", 900, 1200)],
            captions: vec![timed("It costs", 0, 600), timed("50% more.", 600, 1200)],
            script: "It costs 50% more. [pause 1s]".into(),
            speech: at(1200),
            target: Some(at(1200)),
            heard: Some("it costs 50% more".into()),
            terms: Vec::new(),
        }
    }

    fn verdicts(i: &CheckInput) -> Vec<Verdict> {
        check(i).map(|f| f.iter().map(|f| f.verdict).collect()).unwrap_or_default()
    }

    #[test]
    fn known_faults_get_their_verdict() {
        use Verdict::{Drift, NotCheckable as No, Partial, Pass};
        assert_eq!(verdicts(&input()), [Pass, Pass, Pass, No, No]);
        let mut bad = input();
        bad.captions = vec![timed("It costs", 0, 600), timed("15% more.", 600, 1200)];
        bad.target = Some(at(2000));
        bad.heard = Some("it costs more".into());
        assert_eq!(verdicts(&bad), [Drift, Drift, Partial, No, No]);
        let mut late = input();
        late.captions = vec![timed("It costs", 0, 600), timed("50% more.", 900, 1200)];
        assert_eq!(verdicts(&late).first(), Some(&Partial));
        let mut cut = input();
        cut.captions.pop();
        assert_eq!(verdicts(&cut).first(), Some(&Drift));
        assert_eq!(verdicts(&CheckInput::default()), [No, No, No, No, No], "nothing measured is never a pass");
    }

    #[test]
    fn audio_rates_map_to_ticks_exactly_without_drift() {
        for rate in [48_000i64, 22_050] {
            let hour = Tick::from_units(rate * 3600, rate);
            assert_eq!(hour, Tick(cfa4_time::TICKS_PER_SECOND * 3600));
            assert_eq!(cfa4_time::TICKS_PER_SECOND % rate, 0);
        }
    }
}
