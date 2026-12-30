//! Production gate commands (phase F8, decision B): `gate.get`, `gate.setArtifact`, `gate.run`,
//! `gate.mediaMissing`, `gate.beatGrid`. The state machine is `cfa4-gate`.
//!
//! * The production state is stored as JSON on the active sequence's project item (`gate.production`
//!   metadata), so it is saved with the project, undoable, and the timeline stays the source of truth.
//! * The decisions that belong to a person (`gate.review`, `gate.promote`, `gate.notApplicable`) are
//!   `human_only` (R5.12, ADR 0017; the owner approved the registry change): the shared entry point refuses
//!   them, only the GUI's own gesture path (`Session::execute_human`) runs them.
//! * Nothing runs a provider: a stage without its media reports WAITING_FOR_MEDIA, never a pass.

use cfa4_gate::{MEASURED, Production, Shot, Stage, Verdict};
use cfa4_time::Tick;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{Result, Session};

const KEY: &str = "gate.production";

fn sequence_id(s: &Session, cmd: &str) -> Result<cfa4_project::ItemId> {
    s.state.active_sequence.ok_or_else(|| bad(cmd, "no active sequence"))
}

fn load(s: &Session, cmd: &str) -> Result<Production> {
    let id = sequence_id(s, cmd)?;
    match s.project.item(id).and_then(|i| i.metadata.get(KEY)) {
        Some(j) => serde_json::from_str(j).map_err(|e| bad(cmd, format!("the stored production state is unreadable: {e}"))),
        None => Ok(Production::new()),
    }
}

/// Run `f` on the production and store the result as one undo step.
fn update<T>(s: &mut Session, cmd: &str, label: &str, f: impl FnOnce(&mut Production) -> std::result::Result<T, cfa4_gate::GateError>) -> Result<T> {
    let id = sequence_id(s, cmd)?;
    let mut p = load(s, cmd)?;
    let out = f(&mut p).map_err(|e| bad(cmd, e.to_string()))?;
    let json = serde_json::to_string(&p).map_err(|e| bad(cmd, e.to_string()))?;
    s.edit(label, |pr, _| {
        pr.item_mut(id).ok_or_else(|| bad(cmd, "the sequence is gone"))?.metadata.insert(KEY.into(), json);
        Ok(())
    })?;
    Ok(out)
}

fn stage_p(p: &Value, cmd: &str) -> Result<Stage> {
    let n = str_p(p, "stage").ok_or_else(|| bad(cmd, "need `stage` (REF, STORY, CHARACTER, KEYFRAMES, CLIPS, AUDIO, FINAL)"))?;
    Stage::from_name(n).ok_or_else(|| bad(cmd, format!("unknown stage `{n}`")))
}

fn view(p: &Production) -> Value {
    let stages: Vec<Value> = Stage::ALL
        .iter()
        .map(|st| json!({"stage": st.name(), "state": p.state(*st).name(), "needsTack": p.needs_tack(*st), "signals": st.signals()}))
        .collect();
    let rules: Vec<Value> =
        p.rules.iter().map(|r| json!({"id": r.id, "stage": r.stage.name(), "kind": r.kind, "mode": r.mode, "description": r.description})).collect();
    json!({
        "stages": stages, "rules": rules, "artifacts": p.artifacts, "beatGrid": p.beat_grid.as_ref().map(|b| b.beats.len()),
        "approval": match p.approval_input() { Ok(a) => json!({"ready": true, "warnings": a.warnings}), Err(e) => json!({"ready": false, "reason": e.to_string()}) },
    })
}

fn get(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(view(&load(s, "gate.get")?))
}

fn set_artifact(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gate.setArtifact";
    let stage = stage_p(p, CMD)?;
    let id = str_p(p, "id").ok_or_else(|| bad(CMD, "need `id` (the artefact's name)"))?.to_string();
    let hash = str_p(p, "sha256").ok_or_else(|| bad(CMD, "need `sha256` (64 hex characters)"))?.to_string();
    let rev = update(s, CMD, "Set Production Artifact", |g| g.set_artifact(stage, &id, &hash))?;
    Ok(json!({"id": id, "revision": rev, "stage": stage.name()}))
}

fn run(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gate.run";
    let rule = str_p(p, "rule").ok_or_else(|| bad(CMD, "need `rule` (a rule id from gate.get)"))?.to_string();
    let verdict = match str_p(p, "verdict").map(str::to_ascii_uppercase).as_deref() {
        Some("PASS") => Verdict::Pass,
        Some("WARN") => Verdict::Warn,
        Some("BLOCK") => Verdict::Block,
        Some("REVIEW") => Verdict::Review,
        _ => return Err(bad(CMD, "need `verdict`: PASS, WARN, BLOCK or REVIEW")),
    };
    let note = str_p(p, "note").unwrap_or("").chars().take(500).collect::<String>();
    let run = update(s, CMD, "Record Gate Run", |g| g.record_run(&rule, verdict, &note))?;
    Ok(json!({"run": run, "production": view(&load(s, CMD)?)}))
}

/// The shots on the active sequence's video tracks: enabled clips, in track order.
fn shots(s: &Session, cmd: &str) -> Result<Vec<Shot>> {
    let seq = s.active_sequence().ok_or_else(|| bad(cmd, "no active sequence"))?;
    let mut out = Vec::new();
    for t in &seq.video_tracks {
        for c in t.items.iter().filter(|c| c.enabled) {
            let still =
                matches!(s.project.item(c.item).map(|i| &i.kind), Some(cfa4_project::ItemKind::Media(m)) if m.info.kind == cfa4_media::MediaKind::Still);
            out.push(Shot { item: c.item.0, source_in: c.source_in.0, duration: c.duration.0, still });
        }
    }
    Ok(out)
}

fn measure_cmd(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gate.measure";
    let wanted: Vec<String> = match str_p(p, "rule") {
        Some(r) if MEASURED.contains(&r) => vec![r.to_string()],
        Some(r) => return Err(bad(CMD, format!("`{r}` has no measurement (measured: {})", MEASURED.join(", ")))),
        None => MEASURED.iter().map(|r| r.to_string()).collect(),
    };
    let shots = shots(s, CMD)?;
    let mut results = Vec::new();
    for rule in wanted {
        let Some((verdict, note)) = cfa4_gate::measure(&rule, &shots) else { continue };
        // a stage that is not reached yet refuses the run: say so, don't fail the others
        match update(s, CMD, "Measure Production", |g| g.record_run(&rule, verdict, &note)) {
            Ok(run) => results.push(json!({"rule": rule, "verdict": verdict, "note": note, "run": run})),
            Err(e) => results.push(json!({"rule": rule, "skipped": e.to_string()})),
        }
    }
    Ok(json!({"shots": shots.len(), "results": results}))
}

fn media_missing(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gate.mediaMissing";
    let stage = stage_p(p, CMD)?;
    let missing = crate::commands::bool_p(p, "missing").unwrap_or(true);
    update(s, CMD, "Set Production Media State", |g| {
        g.set_media_missing(stage, missing);
        Ok(())
    })?;
    Ok(json!({"stage": stage.name(), "missing": missing}))
}

fn beat_grid(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gate.beatGrid";
    let beats: Vec<Tick> = p
        .get("beats")
        .and_then(Value::as_array)
        .ok_or_else(|| bad(CMD, "need `beats` (an array of times in ticks)"))?
        .iter()
        .map(|b| b.as_i64().map(Tick).ok_or_else(|| bad(CMD, "every beat must be a time in ticks")))
        .collect::<Result<_>>()?;
    let n = beats.len();
    update(s, CMD, "Set Beat Grid", |g| g.set_beat_grid(beats))?;
    Ok(json!({"beats": n}))
}

fn review(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gate.review";
    let stage = stage_p(p, CMD)?;
    let reviewer = str_p(p, "reviewer").ok_or_else(|| bad(CMD, "need `reviewer` (the person's name)"))?.to_string();
    let pass = crate::commands::bool_p(p, "pass").ok_or_else(|| bad(CMD, "need `pass` (true or false)"))?;
    let note = str_p(p, "note").unwrap_or("").chars().take(500).collect::<String>();
    let at = Tick(p.get("at").and_then(Value::as_i64).unwrap_or(0));
    update(s, CMD, "Record Production Review", |g| g.record_review(stage, &reviewer, pass, &note, at))?;
    Ok(json!({"stage": stage.name(), "pass": pass, "production": view(&load(s, CMD)?)}))
}

fn promote(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gate.promote";
    let rule = str_p(p, "rule").ok_or_else(|| bad(CMD, "need `rule` (a rule id from gate.get)"))?.to_string();
    update(s, CMD, "Enforce Gate Rule", |g| g.promote_rule(&rule))?;
    Ok(json!({"rule": rule, "mode": "enforce"}))
}

fn not_applicable(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "gate.notApplicable";
    let stage = stage_p(p, CMD)?;
    let why = str_p(p, "justification").ok_or_else(|| bad(CMD, "need `justification` (why the stage does not apply)"))?.chars().take(500).collect::<String>();
    update(s, CMD, "Mark Stage Not Applicable", |g| g.mark_not_applicable(stage, &why))?;
    Ok(json!({"stage": stage.name()}))
}

pub fn commands() -> Vec<CommandSpec> {
    let c = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        c("gate.get", "Production Gate State", "{}", get, false),
        c("gate.setArtifact", "Set Production Artifact", r#"{"stage":s,"id":s,"sha256":s}"#, set_artifact, true),
        c("gate.run", "Record Gate Run", r#"{"rule":s,"verdict":"PASS|WARN|BLOCK|REVIEW","note":s?}"#, run, true),
        c("gate.measure", "Measure Production", r#"{"rule":s?}"#, measure_cmd, true),
        c("gate.mediaMissing", "Set Production Media State", r#"{"stage":s,"missing":b?}"#, media_missing, true),
        c("gate.beatGrid", "Set Beat Grid", r#"{"beats":[ticks]}"#, beat_grid, true),
        c("gate.review", "Record Production Review", r#"{"stage":s,"reviewer":s,"pass":b,"note":s?,"at":ticks?}"#, review, true),
        c("gate.promote", "Enforce Gate Rule", r#"{"rule":s}"#, promote, true),
        c("gate.notApplicable", "Mark Stage Not Applicable", r#"{"stage":s,"justification":s}"#, not_applicable, true),
    ]
}
