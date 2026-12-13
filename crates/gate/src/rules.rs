use serde::{Deserialize, Serialize};

use crate::stage::Stage;

/// What one check says. A measurement answers Pass / Warn / Block; a subjective question only Review.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum Verdict {
    Pass,
    Warn,
    Block,
    Review,
}

/// A rule with a correct answer is `Measured`; a matter of taste is `Subjective` and always goes to a person (W-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleKind {
    Measured,
    Subjective,
}

/// A new rule starts in `Observe`: its Block is recorded but only warns. Only a person promotes it to `Enforce`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RuleMode {
    Observe,
    Enforce,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub id: String,
    pub stage: Stage,
    pub kind: RuleKind,
    pub mode: RuleMode,
    pub signal: String,
    pub description: String,
}

fn rule(id: &str, stage: Stage, kind: RuleKind, signal: &str, description: &str) -> Rule {
    Rule { id: id.into(), stage, kind, mode: RuleMode::Observe, signal: signal.into(), description: description.into() }
}

/// The first rule set (G-2 contact sheet, G-7 quality checks); all in OBSERVE mode (H-17).
pub fn default_rules() -> Vec<Rule> {
    vec![
        rule("ref.present", Stage::Ref, RuleKind::Measured, "reference_present", "a reference is attached"),
        rule("keyframes.contact_sheet", Stage::Keyframes, RuleKind::Measured, "contact_sheet", "a contact sheet exists for the key frames (G-2)"),
        rule("keyframes.repeated_variant", Stage::Keyframes, RuleKind::Measured, "repeated_variant", "no variant is repeated (G-7)"),
        rule("clips.tempo_distribution", Stage::Clips, RuleKind::Measured, "tempo_distribution", "shot lengths are not all the same (G-7)"),
        rule("clips.slideshow_risk", Stage::Clips, RuleKind::Measured, "slideshow_risk", "not a slideshow of stills (G-7)"),
        rule("clips.source_media", Stage::Clips, RuleKind::Subjective, "source_media", "the source media has been looked at (G-7)"),
        rule("final.look", Stage::Final, RuleKind::Subjective, "human_review", "the finished piece looks and sounds right"),
    ]
}

/// The audit table (W-3): which rules have a correct answer, so a machine may decide them.
pub fn audit_table(rules: &[Rule]) -> Vec<(String, bool)> {
    rules.iter().map(|r| (r.id.clone(), r.kind == RuleKind::Measured)).collect()
}
