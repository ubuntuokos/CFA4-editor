use std::collections::BTreeMap;

use cfa4_time::Tick;
use serde::{Deserialize, Serialize};

use crate::error::GateError;
use crate::rules::{Rule, RuleKind, RuleMode, Verdict, default_rules};
use crate::stage::{Stage, StageState};

const MAX_ARTIFACTS: usize = 2000;
const MAX_RUNS: usize = 20_000;
const MAX_BEATS: usize = 100_000;
/// After this many blocked rounds on one stage the editor offers a Tack (W-4).
pub const TACK_AFTER_ROUNDS: u32 = 3;

/// A thing a stage produced. Its `revision` goes up each time its `hash` changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Artifact {
    pub id: String,
    pub stage: Stage,
    pub revision: u32,
    pub hash: String,
}

/// One answer of one rule. It is only valid while the artefacts it saw (this stage and earlier ones) are unchanged.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct GateRun {
    pub id: u32,
    pub stage: Stage,
    pub rule: String,
    pub verdict: Verdict,
    /// An OBSERVE-mode rule that would have blocked: recorded as a warning with this flag.
    pub observed_block: bool,
    pub note: String,
    pub snapshot: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HumanReview {
    pub stage: Stage,
    pub reviewer: String,
    pub pass: bool,
    pub note: String,
    pub at: Tick,
    pub snapshot: BTreeMap<String, String>,
}

/// Beat grid as metadata (optional input, e.g. from the audio analysis).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeatGrid {
    pub beats: Vec<Tick>,
}

/// What the approval record (S1) receives from the gate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApprovalInput {
    pub states: Vec<(Stage, StageState)>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Production {
    pub rules: Vec<Rule>,
    pub artifacts: Vec<Artifact>,
    pub runs: Vec<GateRun>,
    pub reviews: Vec<HumanReview>,
    pub not_applicable: BTreeMap<Stage, String>,
    pub missing_media: Vec<Stage>,
    pub beat_grid: Option<BeatGrid>,
    next_run: u32,
    block_rounds: BTreeMap<Stage, u32>,
    last_block: BTreeMap<Stage, BTreeMap<String, String>>,
}

impl Default for Production {
    fn default() -> Self {
        Production {
            rules: default_rules(),
            artifacts: Vec::new(),
            runs: Vec::new(),
            reviews: Vec::new(),
            not_applicable: BTreeMap::new(),
            missing_media: Vec::new(),
            beat_grid: None,
            next_run: 1,
            block_rounds: BTreeMap::new(),
            last_block: BTreeMap::new(),
        }
    }
}

impl Production {
    pub fn new() -> Production {
        Production::default()
    }

    /// Artefact id -> hash for `stage` and every earlier stage.
    fn snapshot(&self, stage: Stage) -> BTreeMap<String, String> {
        self.artifacts.iter().filter(|a| a.stage <= stage).map(|a| (a.id.clone(), a.hash.clone())).collect()
    }

    /// Register or update an artefact. A changed hash bumps the revision; every older result for this and
    /// later stages is thereby invalid (BLOCK -> FIX -> RECHECK).
    pub fn set_artifact(&mut self, stage: Stage, id: &str, hash: &str) -> Result<u32, GateError> {
        if id.is_empty() || id.len() > 128 {
            return Err(GateError::BadArtifactId(id.chars().take(32).collect()));
        }
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(GateError::BadHash);
        }
        if let Some(a) = self.artifacts.iter_mut().find(|a| a.id == id) {
            if a.hash != hash {
                a.hash = hash.to_ascii_lowercase();
                a.revision = a.revision.saturating_add(1);
            }
            a.stage = stage;
            return Ok(a.revision);
        }
        if self.artifacts.len() >= MAX_ARTIFACTS {
            return Err(GateError::TooMany(MAX_ARTIFACTS));
        }
        self.artifacts.push(Artifact { id: id.into(), stage, revision: 1, hash: hash.to_ascii_lowercase() });
        Ok(1)
    }

    pub fn set_media_missing(&mut self, stage: Stage, missing: bool) {
        self.missing_media.retain(|s| *s != stage);
        if missing {
            self.missing_media.push(stage);
        }
    }

    pub fn mark_not_applicable(&mut self, stage: Stage, justification: &str) -> Result<(), GateError> {
        if justification.trim().is_empty() {
            return Err(GateError::NoJustification(stage));
        }
        self.not_applicable.insert(stage, justification.trim().into());
        Ok(())
    }

    pub fn promote_rule(&mut self, rule: &str) -> Result<(), GateError> {
        let r = self.rules.iter_mut().find(|r| r.id == rule).ok_or_else(|| GateError::UnknownRule(rule.into()))?;
        r.mode = RuleMode::Enforce;
        Ok(())
    }

    /// Record one rule's answer. A stage that is not reached refuses runs; a measured rule cannot ask a
    /// review question and a subjective rule can only ask one.
    pub fn record_run(&mut self, rule: &str, verdict: Verdict, note: &str) -> Result<u32, GateError> {
        let r = self.rules.iter().find(|r| r.id == rule).ok_or_else(|| GateError::UnknownRule(rule.into()))?.clone();
        match (r.kind, verdict) {
            (RuleKind::Subjective, v) if v != Verdict::Review => return Err(GateError::SubjectiveRule(r.id)),
            (RuleKind::Measured, Verdict::Review) => return Err(GateError::MeasuredRule(r.id)),
            _ => {}
        }
        if !self.prev_ok(r.stage) {
            return Err(GateError::NotReached(r.stage));
        }
        if self.runs.len() >= MAX_RUNS {
            return Err(GateError::TooMany(MAX_RUNS));
        }
        let observed_block = verdict == Verdict::Block && r.mode == RuleMode::Observe;
        let stored = if observed_block { Verdict::Warn } else { verdict };
        let snapshot = self.snapshot(r.stage);
        if stored == Verdict::Block && self.last_block.get(&r.stage) != Some(&snapshot) {
            *self.block_rounds.entry(r.stage).or_insert(0) += 1;
            self.last_block.insert(r.stage, snapshot.clone());
        }
        let id = self.next_run;
        self.next_run = self.next_run.saturating_add(1);
        self.runs.push(GateRun { id, stage: r.stage, rule: r.id, verdict: stored, observed_block, note: note.into(), snapshot });
        Ok(id)
    }

    pub fn record_review(&mut self, stage: Stage, reviewer: &str, pass: bool, note: &str, at: Tick) -> Result<(), GateError> {
        if reviewer.trim().is_empty() {
            return Err(GateError::NoReviewer);
        }
        if !self.prev_ok(stage) {
            return Err(GateError::NotReached(stage));
        }
        if !self.needs_review(stage) || !self.machine_part_done(stage) {
            return Err(GateError::NothingToReview(stage));
        }
        let snapshot = self.snapshot(stage);
        self.reviews.retain(|r| r.stage != stage);
        self.reviews.push(HumanReview { stage, reviewer: reviewer.trim().into(), pass, note: note.into(), at, snapshot });
        Ok(())
    }

    pub fn set_beat_grid(&mut self, beats: Vec<Tick>) -> Result<(), GateError> {
        if beats.is_empty() {
            return Err(GateError::BadBeatGrid("empty"));
        }
        if beats.len() > MAX_BEATS {
            return Err(GateError::BadBeatGrid("too many beats"));
        }
        if beats.windows(2).any(|w| w[0] >= w[1]) || beats.iter().any(|b| b.0 < 0) {
            return Err(GateError::BadBeatGrid("beats must be non-negative and strictly increasing"));
        }
        self.beat_grid = Some(BeatGrid { beats });
        Ok(())
    }

    /// Latest valid run per rule of `stage`.
    fn valid_runs(&self, stage: Stage) -> Vec<&GateRun> {
        let snap = self.snapshot(stage);
        let mut latest: BTreeMap<&str, &GateRun> = BTreeMap::new();
        for r in self.runs.iter().filter(|r| r.stage == stage && r.snapshot == snap) {
            latest.insert(r.rule.as_str(), r);
        }
        latest.into_values().collect()
    }

    fn needs_review(&self, stage: Stage) -> bool {
        stage == Stage::Final || !self.rules.iter().any(|r| r.stage == stage) || self.rules.iter().any(|r| r.stage == stage && r.kind == RuleKind::Subjective)
    }

    /// Every rule of the stage has a valid answer and none blocks.
    fn machine_part_done(&self, stage: Stage) -> bool {
        let runs = self.valid_runs(stage);
        self.rules.iter().filter(|r| r.stage == stage).all(|r| runs.iter().any(|x| x.rule == r.id)) && !runs.iter().any(|x| x.verdict == Verdict::Block)
    }

    fn prev_ok(&self, stage: Stage) -> bool {
        Stage::ALL.iter().take_while(|s| **s < stage).all(|s| self.state(*s).lets_next_start())
    }

    pub fn state(&self, stage: Stage) -> StageState {
        if self.not_applicable.contains_key(&stage) {
            return StageState::NotApplicable;
        }
        if !self.prev_ok(stage) {
            return StageState::NotStarted;
        }
        if self.missing_media.contains(&stage) {
            return StageState::WaitingForMedia;
        }
        let runs = self.valid_runs(stage);
        if runs.is_empty() && !self.rules.iter().all(|r| r.stage != stage) {
            return StageState::Ready;
        }
        if runs.iter().any(|r| r.verdict == Verdict::Block) {
            return StageState::Blocked;
        }
        let all_ran = self.rules.iter().filter(|r| r.stage == stage).all(|r| runs.iter().any(|x| x.rule == r.id));
        if !all_ran {
            return StageState::Running;
        }
        if self.needs_review(stage) {
            let snap = self.snapshot(stage);
            return match self.reviews.iter().find(|r| r.stage == stage && r.snapshot == snap) {
                Some(r) if r.pass => StageState::ReviewPass,
                Some(_) => StageState::ReviewFail,
                None => StageState::ReviewPending,
            };
        }
        if runs.iter().any(|r| r.verdict == Verdict::Warn) { StageState::PassWithWarnings } else { StageState::Pass }
    }

    /// Three blocked rounds on one stage: time to offer a Tack (W-4).
    pub fn needs_tack(&self, stage: Stage) -> bool {
        self.block_rounds.get(&stage).copied().unwrap_or(0) >= TACK_AFTER_ROUNDS
    }

    /// The gate result for the approval record. FINAL is never a full pass without a human review.
    pub fn approval_input(&self) -> Result<ApprovalInput, GateError> {
        let states: Vec<(Stage, StageState)> = Stage::ALL.iter().map(|s| (*s, self.state(*s))).collect();
        if let Some((s, st)) = states.iter().find(|(_, st)| !st.lets_next_start()) {
            return Err(GateError::NotReadyForApproval(format!("{} is {}", s.name(), st.name())));
        }
        if self.state(Stage::Final) == StageState::NotApplicable {
            return Err(GateError::NotReadyForApproval("FINAL cannot be not applicable".into()));
        }
        let warnings = self
            .runs
            .iter()
            .filter(|r| r.verdict == Verdict::Warn && r.snapshot == self.snapshot(r.stage))
            .map(|r| format!("{}: {}", r.rule, r.note))
            .collect();
        Ok(ApprovalInput { states, warnings })
    }
}
