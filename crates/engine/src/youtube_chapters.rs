//! `markers.youtubeChapters` (Kdenlive plan KDN-15, step a): the sequence's Chapter markers as the
//! chapter list YouTube reads from a video description, one `M:SS Title` (or `H:MM:SS Title`) line each.
//!
//! The command only builds the text; it changes nothing. YouTube's rules are reported as warnings, not
//! errors, so the list can still be copied: the first chapter must start at 0:00, there must be at least
//! three chapters, and each must last at least 10 seconds.

use cfa4_project::MarkerKind;
use cfa4_time::TICKS_PER_SECOND;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, has_seq};
use crate::{EngineError, Result, Session};

const CMD: &str = "markers.youtubeChapters";
/// YouTube shows chapters only when there are at least this many.
const MIN_CHAPTERS: usize = 3;
/// Shortest chapter YouTube accepts, in seconds.
const MIN_SECONDS: i64 = 10;

/// `M:SS`, or `H:MM:SS` from one hour on.
pub(crate) fn stamp(secs: i64) -> String {
    let secs = secs.max(0);
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

fn youtube_chapters(s: &mut Session, p: &Value) -> Result<Value> {
    let seq = crate::export_tools::sequence_param(s, p, CMD)?;
    let q = s.project.sequence(seq).ok_or(EngineError::NoSequence)?;
    // whole seconds, rounded down: a chapter never starts after its marker
    let mut chapters: Vec<(i64, String)> =
        q.markers.iter().filter(|m| m.kind == MarkerKind::Chapter).map(|m| (m.start.0.div_euclid(TICKS_PER_SECOND), m.name.trim().to_string())).collect();
    if chapters.is_empty() {
        return Err(bad(CMD, "the sequence has no Chapter markers"));
    }
    chapters.sort_by_key(|c| c.0);
    let mut warnings: Vec<String> = Vec::new();
    if chapters.first().is_some_and(|c| c.0 > 0) {
        warnings.push("YouTube needs the first chapter at 0:00".into());
    }
    if chapters.len() < MIN_CHAPTERS {
        warnings.push(format!("YouTube shows chapters only from {MIN_CHAPTERS} of them"));
    }
    for w in chapters.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        if b.0 == a.0 {
            warnings.push(format!("two chapters start at {}", stamp(a.0)));
        } else if b.0 - a.0 < MIN_SECONDS {
            warnings.push(format!("the chapter at {} is shorter than {MIN_SECONDS} seconds", stamp(a.0)));
        }
    }
    // the last chapter runs to the end of the sequence
    let end = q.duration().0.div_euclid(TICKS_PER_SECOND);
    if let Some(last) = chapters.last()
        && end > last.0
        && end - last.0 < MIN_SECONDS
    {
        warnings.push(format!("the chapter at {} is shorter than {MIN_SECONDS} seconds", stamp(last.0)));
    }
    let text = chapters
        .iter()
        .enumerate()
        .map(|(i, (t, name))| if name.is_empty() { format!("{} Chapter {}", stamp(*t), i + 1) } else { format!("{} {name}", stamp(*t)) })
        .collect::<Vec<_>>()
        .join("\n");
    Ok(json!({"text": text, "chapters": chapters.len(), "warnings": warnings}))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: CMD,
        label: "Copy YouTube Chapter List",
        menu: &[],
        shortcut: None,
        params: r#"{"sequence":id?} -> {"text":str,"chapters":n,"warnings":[str]}"#,
        enabled: has_seq,
        run: youtube_chapters,
        journal: false,
        named: crate::commands::NamedKeys::NONE,
    }]
}
