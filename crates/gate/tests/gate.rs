use cfa4_gate::*;
use cfa4_time::Tick;

fn h(c: char) -> String {
    c.to_string().repeat(64)
}

/// Pass every rule of a stage with `Pass` (or `Review` for subjective ones).
fn run_stage(p: &mut Production, stage: Stage) {
    let rules: Vec<_> = p.rules.iter().filter(|r| r.stage == stage).cloned().collect();
    for r in rules {
        let v = if r.kind == RuleKind::Subjective { Verdict::Review } else { Verdict::Pass };
        p.record_run(&r.id, v, "").unwrap();
    }
}

fn through(p: &mut Production, last: Stage) {
    for s in Stage::ALL.iter().copied().take_while(|s| *s <= last) {
        run_stage(p, s);
        if p.state(s) == StageState::ReviewPending {
            p.record_review(s, "István", true, "", Tick(0)).unwrap();
        }
    }
}

#[test]
fn stages_start_in_order() {
    let p = Production::new();
    assert_eq!(p.state(Stage::Ref), StageState::Ready);
    assert_eq!(p.state(Stage::Story), StageState::NotStarted);
    let mut p = p;
    assert_eq!(p.record_run("keyframes.contact_sheet", Verdict::Pass, ""), Err(GateError::NotReached(Stage::Keyframes)));
}

#[test]
fn a_stage_without_rules_waits_for_a_person() {
    let mut p = Production::new();
    through(&mut p, Stage::Ref);
    assert_eq!(p.state(Stage::Ref), StageState::Pass);
    // a stage with no rule has no machine check: a person decides it
    assert_eq!(p.state(Stage::Story), StageState::ReviewPending);
}

#[test]
fn observe_mode_turns_block_into_a_recorded_warning() {
    let mut p = Production::new();
    through(&mut p, Stage::Ref);
    p.mark_not_applicable(Stage::Story, "no story: a loop").unwrap();
    p.mark_not_applicable(Stage::Character, "no character").unwrap();
    p.record_run("keyframes.contact_sheet", Verdict::Block, "missing").unwrap();
    assert!(p.runs.last().unwrap().observed_block);
    assert_eq!(p.runs.last().unwrap().verdict, Verdict::Warn);
    p.promote_rule("keyframes.contact_sheet").unwrap();
    p.record_run("keyframes.contact_sheet", Verdict::Block, "missing").unwrap();
    assert_eq!(p.state(Stage::Keyframes), StageState::Blocked);
}

#[test]
fn a_changed_artifact_kills_the_old_result_and_a_fix_rechecks() {
    let mut p = Production::new();
    through(&mut p, Stage::Ref);
    p.mark_not_applicable(Stage::Story, "x").unwrap();
    p.mark_not_applicable(Stage::Character, "x").unwrap();
    p.promote_rule("keyframes.contact_sheet").unwrap();
    p.set_artifact(Stage::Keyframes, "kf1", &h('a')).unwrap();
    p.record_run("keyframes.contact_sheet", Verdict::Block, "bad").unwrap();
    p.record_run("keyframes.repeated_variant", Verdict::Pass, "").unwrap();
    assert_eq!(p.state(Stage::Keyframes), StageState::Blocked);
    assert_eq!(p.set_artifact(Stage::Keyframes, "kf1", &h('b')).unwrap(), 2);
    assert_eq!(p.state(Stage::Keyframes), StageState::Ready);
    p.record_run("keyframes.contact_sheet", Verdict::Pass, "").unwrap();
    p.record_run("keyframes.repeated_variant", Verdict::Pass, "").unwrap();
    assert_eq!(p.state(Stage::Keyframes), StageState::Pass);
    // an upstream change invalidates later results too
    p.set_artifact(Stage::Ref, "ref", &h('c')).unwrap();
    assert_eq!(p.state(Stage::Ref), StageState::Ready);
    assert_eq!(p.state(Stage::Keyframes), StageState::NotStarted);
}

#[test]
fn tack_is_offered_after_three_blocked_rounds() {
    let mut p = Production::new();
    through(&mut p, Stage::Ref);
    p.mark_not_applicable(Stage::Story, "x").unwrap();
    p.mark_not_applicable(Stage::Character, "x").unwrap();
    p.promote_rule("keyframes.contact_sheet").unwrap();
    for i in 0..3u8 {
        p.set_artifact(Stage::Keyframes, "kf", &h((b'a' + i) as char)).unwrap();
        assert!(!p.needs_tack(Stage::Keyframes));
        p.record_run("keyframes.contact_sheet", Verdict::Block, "").unwrap();
    }
    assert!(p.needs_tack(Stage::Keyframes));
}

#[test]
fn subjective_rules_only_ask_and_measured_rules_never_ask() {
    let mut p = Production::new();
    through(&mut p, Stage::Ref);
    p.mark_not_applicable(Stage::Story, "x").unwrap();
    p.mark_not_applicable(Stage::Character, "x").unwrap();
    through_keyframes(&mut p);
    assert!(matches!(p.record_run("clips.source_media", Verdict::Pass, ""), Err(GateError::SubjectiveRule(_))));
    assert!(matches!(p.record_run("clips.slideshow_risk", Verdict::Review, ""), Err(GateError::MeasuredRule(_))));
}

fn through_keyframes(p: &mut Production) {
    run_stage(p, Stage::Keyframes);
}

#[test]
fn missing_media_waits_and_is_never_a_pass() {
    let mut p = Production::new();
    p.set_media_missing(Stage::Ref, true);
    assert_eq!(p.state(Stage::Ref), StageState::WaitingForMedia);
    assert!(p.approval_input().is_err());
}

#[test]
fn final_needs_a_human_review_and_a_changed_artifact_voids_it() {
    let mut p = Production::new();
    for s in [Stage::Story, Stage::Character, Stage::Audio] {
        p.mark_not_applicable(s, "not used").unwrap();
    }
    through(&mut p, Stage::Final);
    assert_eq!(p.state(Stage::Final), StageState::ReviewPass);
    let input = p.approval_input().unwrap();
    assert_eq!(input.states.len(), 7);
    p.set_artifact(Stage::Final, "render", &h('d')).unwrap();
    assert_eq!(p.state(Stage::Final), StageState::Ready);
    run_stage(&mut p, Stage::Final);
    assert_eq!(p.state(Stage::Final), StageState::ReviewPending);
    assert!(p.approval_input().is_err());
    p.record_review(Stage::Final, "István", false, "dull", Tick(1)).unwrap();
    assert_eq!(p.state(Stage::Final), StageState::ReviewFail);
}

#[test]
fn not_applicable_needs_a_reason_and_final_cannot_be_skipped() {
    let mut p = Production::new();
    assert!(p.mark_not_applicable(Stage::Story, "  ").is_err());
    for s in Stage::ALL {
        p.mark_not_applicable(s, "all").unwrap();
    }
    assert!(p.approval_input().is_err());
}

#[test]
fn beat_grid_is_validated_and_hostile_input_is_refused() {
    let mut p = Production::new();
    assert!(p.set_beat_grid(vec![]).is_err());
    assert!(p.set_beat_grid(vec![Tick(5), Tick(5)]).is_err());
    assert!(p.set_beat_grid(vec![Tick(-1)]).is_err());
    p.set_beat_grid(vec![Tick(0), Tick(10)]).unwrap();
    assert!(p.set_artifact(Stage::Ref, "", &h('a')).is_err());
    assert!(p.set_artifact(Stage::Ref, "a", "xyz").is_err());
    assert!(p.record_run("nope", Verdict::Pass, "").is_err());
    assert!(p.record_review(Stage::Ref, " ", true, "", Tick(0)).is_err());
}

#[test]
fn audit_table_lists_measured_rules() {
    let t = audit_table(&default_rules());
    assert!(t.iter().any(|(id, m)| id == "clips.source_media" && !*m));
    assert!(t.iter().any(|(id, m)| id == "clips.slideshow_risk" && *m));
    for s in Stage::ALL {
        assert_eq!(Stage::from_name(s.name()), Some(s));
    }
}

#[test]
fn production_roundtrips_through_serde() {
    // serde derive only: Production is stored in the project file
    fn is_serde<T: serde::Serialize + for<'a> serde::Deserialize<'a>>() {}
    is_serde::<Production>();
}

#[test]
fn a_review_of_a_stage_not_reached_is_refused() {
    let mut p = Production::new();
    assert_eq!(p.record_review(Stage::Audio, "István", true, "", Tick(0)), Err(GateError::NotReached(Stage::Audio)));
}

fn shot(item: u64, src: i64, dur: i64, still: bool) -> Shot {
    Shot { item, source_in: src, duration: dur, still }
}

#[test]
fn the_measured_checks_have_correct_answers() {
    let even: Vec<Shot> = (0..6).map(|i| shot(i, 0, 100, false)).collect();
    assert_eq!(measure("clips.tempo_distribution", &even).unwrap().0, Verdict::Block);
    let varied: Vec<Shot> = [50, 200, 80, 400, 120].iter().enumerate().map(|(i, d)| shot(i as u64, 0, *d, false)).collect();
    assert_eq!(measure("clips.tempo_distribution", &varied).unwrap().0, Verdict::Pass);
    assert_eq!(measure("clips.tempo_distribution", &even[..3]).unwrap().0, Verdict::Pass, "too few shots to judge");
    let stills: Vec<Shot> = (0..5).map(|i| shot(i, 0, 100 + i as i64, true)).collect();
    assert_eq!(measure("clips.slideshow_risk", &stills).unwrap().0, Verdict::Block);
    assert_eq!(measure("clips.slideshow_risk", &varied).unwrap().0, Verdict::Pass);
    let mut rep = varied.clone();
    rep.push(rep[0]);
    assert_eq!(measure("keyframes.repeated_variant", &rep).unwrap().0, Verdict::Block);
    assert_eq!(measure("keyframes.repeated_variant", &varied).unwrap().0, Verdict::Pass);
    assert!(measure("final.look", &varied).is_none());
    assert_eq!(measure("clips.tempo_distribution", &[]).unwrap().0, Verdict::Pass, "no shots: nothing to block");
    assert_eq!(measure("clips.tempo_distribution", &[shot(1, 0, 0, false); 5]).unwrap().0, Verdict::Block, "zero-length shots do not divide by zero");
}
