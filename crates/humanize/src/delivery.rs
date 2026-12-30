// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! Delivery plan of a narration (`CFA4-HUMANIZER-001` H2, HU-005 to HU-007): phrase by phrase
//! tempo and pause, and a pronunciation list. The plan round-trips through the narration script
//! as `[say written=spoken]`, `[pace x]` and `[pause Nms]` markers, so it is saved and reloaded
//! with the narration itself.

use crate::{HumanizeError, MAX_TEXT_BYTES};

/// Slowest and fastest phrase, as a length scale (more is slower).
pub const LENGTH_SCALE: std::ops::RangeInclusive<f64> = 0.8..=1.25;
/// Longest pause after a phrase, in milliseconds.
pub const MAX_PAUSE_MS: u32 = 10_000;
/// Most phrases in one plan.
pub const MAX_PHRASES: usize = 2_000;
/// Most pronunciation entries.
pub const MAX_LEXICON: usize = 100;
/// Longest respelling, in bytes.
pub const MAX_SPOKEN_BYTES: usize = 200;
/// A measured length within this share of the target fits it.
const FIT_TOLERANCE: f64 = 0.05;

#[derive(Clone, Debug, PartialEq)]
pub struct Phrase {
    pub text: String,
    pub length_scale: f64,
    pub pause_ms: u32,
}

/// How one word is to be said.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Say {
    pub written: String,
    pub spoken: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DeliveryPlan {
    pub phrases: Vec<Phrase>,
    pub lexicon: Vec<Say>,
}

/// What `refit` makes of a measured length.
#[derive(Clone, Debug, PartialEq)]
pub enum Refit {
    Fits,
    Adjusted(DeliveryPlan),
    NeedsShorterText,
    NeedsLongerText,
}

fn invalid(msg: impl Into<String>) -> HumanizeError {
    HumanizeError::Delivery(msg.into())
}

impl DeliveryPlan {
    /// Refuse values out of range; nothing is clipped.
    pub fn check(&self) -> Result<(), HumanizeError> {
        if self.phrases.len() > MAX_PHRASES || self.lexicon.len() > MAX_LEXICON {
            return Err(invalid("too many phrases or pronunciations"));
        }
        for p in &self.phrases {
            if !LENGTH_SCALE.contains(&p.length_scale) {
                return Err(invalid(format!("the tempo must be between {} and {}", LENGTH_SCALE.start(), LENGTH_SCALE.end())));
            }
            if p.pause_ms > MAX_PAUSE_MS {
                return Err(invalid(format!("a pause cannot be longer than {MAX_PAUSE_MS} ms")));
            }
        }
        for s in &self.lexicon {
            let word = !s.written.is_empty() && !s.written.contains(|c: char| c.is_whitespace() || "[]=".contains(c));
            let spoken = !s.spoken.trim().is_empty() && s.spoken.len() <= MAX_SPOKEN_BYTES && !s.spoken.contains(['[', ']', '\n']);
            if !word || !spoken {
                return Err(invalid(format!("not a usable pronunciation: `{}`", s.written)));
            }
        }
        Ok(())
    }

    /// The narration script that speaks this plan.
    pub fn to_script(&self) -> Result<String, HumanizeError> {
        self.check()?;
        let mut parts: Vec<String> = self.lexicon.iter().map(|s| format!("[say {}={}]", s.written, s.spoken.trim())).collect();
        let mut pace = 1000u32;
        for p in &self.phrases {
            // a length scale of 1.25 is 0.8 times the pace
            let wanted = (1000.0 / p.length_scale).round() as u32;
            if wanted != pace {
                pace = wanted;
                parts.push(format!("[pace {}]", f64::from(pace) / 1000.0));
            }
            if !p.text.is_empty() {
                parts.push(p.text.clone());
            }
            if p.pause_ms > 0 {
                parts.push(format!("[pause {}ms]", p.pause_ms));
            }
        }
        let script = parts.join(" ");
        if script.len() > MAX_TEXT_BYTES {
            return Err(HumanizeError::TooLarge);
        }
        Ok(script)
    }

    /// Change the tempo so that `measured_ms` of audio becomes `target_ms`; pauses stay.
    pub fn refit(&self, measured_ms: u64, target_ms: u64) -> Result<Refit, HumanizeError> {
        self.check()?;
        if target_ms == 0 || measured_ms == 0 {
            return Err(invalid("the lengths must be positive"));
        }
        let (measured, target) = (measured_ms as f64, target_ms as f64);
        if (measured - target).abs() <= target * FIT_TOLERANCE {
            return Ok(Refit::Fits);
        }
        let pauses: f64 = self.phrases.iter().map(|p| f64::from(p.pause_ms)).sum();
        if target <= pauses {
            return Ok(Refit::NeedsShorterText);
        }
        let factor = (target - pauses) / (measured - pauses).max(1.0);
        let mut plan = self.clone();
        for p in &mut plan.phrases {
            p.length_scale = (p.length_scale * factor * 100.0).round() / 100.0;
            if p.length_scale < *LENGTH_SCALE.start() {
                return Ok(Refit::NeedsShorterText);
            }
            if p.length_scale > *LENGTH_SCALE.end() {
                return Ok(Refit::NeedsLongerText);
            }
        }
        Ok(Refit::Adjusted(plan))
    }
}

/// Cut a script into phrases at sentence and clause ends. Markers already in it are read back
/// into the plan; other bracketed text stays in its phrase.
pub fn plan_delivery(script: &str) -> Result<DeliveryPlan, HumanizeError> {
    if script.len() > MAX_TEXT_BYTES {
        return Err(HumanizeError::TooLarge);
    }
    let mut plan = DeliveryPlan::default();
    let mut text = String::new();
    let mut scale = 1.0f64;
    let mut rest = script;
    while let Some(c) = rest.chars().next() {
        let after = rest.get(c.len_utf8()..).unwrap_or("");
        if c == '['
            && let Some((inner, tail)) = after.split_once(']')
        {
            let marker = inner.trim();
            let (head, arg) = marker.split_once(char::is_whitespace).unwrap_or((marker, ""));
            match (head.to_ascii_lowercase().as_str(), arg.trim()) {
                ("pause", arg) if pause_ms(arg).is_some() => {
                    close(&mut plan, &mut text, scale)?;
                    let ms = pause_ms(arg).unwrap_or(0);
                    match plan.phrases.last_mut() {
                        Some(p) => p.pause_ms = p.pause_ms.saturating_add(ms).min(MAX_PAUSE_MS),
                        None => plan.phrases.push(Phrase { text: String::new(), length_scale: scale, pause_ms: ms.min(MAX_PAUSE_MS) }),
                    }
                }
                ("pace", arg) if arg.parse::<f64>().is_ok_and(|v| v.is_finite() && v > 0.0) => {
                    close(&mut plan, &mut text, scale)?;
                    let pace = arg.parse::<f64>().unwrap_or(1.0);
                    scale = (100.0 / pace).round() / 100.0;
                }
                ("say", arg) if arg.contains('=') => {
                    let (w, s) = arg.split_once('=').unwrap_or((arg, ""));
                    plan.lexicon.push(Say { written: w.trim().into(), spoken: s.trim().into() });
                }
                _ => {
                    text.push('[');
                    text.push_str(inner);
                    text.push(']');
                }
            }
            rest = tail;
            continue;
        }
        if c == '\n' {
            close(&mut plan, &mut text, scale)?;
        } else {
            text.push(c);
            // "1,5" and "e.g.x" are not ends: an end is followed by a space or nothing
            if ".!?…;:,".contains(c) && after.chars().next().is_none_or(char::is_whitespace) {
                close(&mut plan, &mut text, scale)?;
            }
        }
        rest = after;
    }
    close(&mut plan, &mut text, scale)?;
    plan.check()?;
    Ok(plan)
}

fn close(plan: &mut DeliveryPlan, text: &mut String, scale: f64) -> Result<(), HumanizeError> {
    let phrase = text.trim();
    if !phrase.is_empty() {
        if plan.phrases.len() >= MAX_PHRASES {
            return Err(invalid("too many phrases"));
        }
        plan.phrases.push(Phrase { text: phrase.to_string(), length_scale: scale, pause_ms: 0 });
    }
    text.clear();
    Ok(())
}

/// `500ms` or `1.5s`.
fn pause_ms(arg: &str) -> Option<u32> {
    let a = arg.to_ascii_lowercase();
    let (number, scale) = a.strip_suffix("ms").map(|n| (n, 1.0)).or_else(|| a.strip_suffix('s').map(|n| (n, 1000.0)))?;
    let v: f64 = number.trim().parse().ok()?;
    (v.is_finite() && v >= 0.0).then(|| (v * scale).min(f64::from(MAX_PAUSE_MS)).round() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_plan_is_deterministic_and_round_trips() {
        let script = "[say SQL=ess cue ell] Use SQL, then 1,5 litres. [pause 1s] [pace 0.8] Slowly now.";
        let plan = plan_delivery(script).unwrap();
        assert_eq!(plan, plan_delivery(script).unwrap());
        let texts: Vec<&str> = plan.phrases.iter().map(|p| p.text.as_str()).collect();
        assert_eq!(texts, ["Use SQL,", "then 1,5 litres.", "Slowly now."]);
        assert_eq!(plan.phrases[1].pause_ms, 1000);
        assert!((plan.phrases[2].length_scale - 1.25).abs() < 1e-9);
        assert_eq!(plan_delivery(&plan.to_script().unwrap()).unwrap(), plan);
    }

    #[test]
    fn out_of_range_is_an_error_not_a_clip() {
        let mut plan = plan_delivery("Hello there.").unwrap();
        plan.phrases[0].length_scale = 1.3;
        assert!(plan.to_script().is_err());
        assert!(plan_delivery("[pace 3] Fast.").is_err());
    }

    #[test]
    fn refit_stays_in_range_or_asks_for_other_text() {
        let plan = plan_delivery("One. [pause 500ms] Two.").unwrap();
        assert_eq!(plan.refit(10_200, 10_000).unwrap(), Refit::Fits);
        let Refit::Adjusted(p) = plan.refit(10_500, 9_000).unwrap() else { panic!("not adjusted") };
        assert!((p.phrases[0].length_scale - 0.85).abs() < 1e-9, "{}", p.phrases[0].length_scale);
        assert_eq!(plan.refit(10_000, 5_000).unwrap(), Refit::NeedsShorterText);
        assert_eq!(plan.refit(5_000, 10_000).unwrap(), Refit::NeedsLongerText);
        assert!(plan.refit(5_000, 0).is_err());
    }
}
