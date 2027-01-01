//! `humanize.*` commands (CFA4-HUMANIZER-001 H1a, H2, H3): check a rewrite against its original,
//! plan how a narration is delivered, and check it against its captions. No language model is
//! involved; the rules are in `cfa4-humanize`.

use cfa4_humanize::{
    Change, CheckInput, DeliveryPlan, Hint, HumanizeError, Phrase, Refit, Say, Timed, Violation, extract_protected, hints, normalize, plan_delivery, verify,
};
use cfa4_project::ClipId;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, str_p, u64_p};
use crate::{EngineError, Result, Session, narration};
use cfa4_time::Tick;

fn bad(cmd: &str, msg: impl Into<String>) -> EngineError {
    EngineError::BadParams { cmd: cmd.into(), msg: msg.into() }
}

fn text_param<'a>(cmd: &str, p: &'a Value, key: &str) -> Result<&'a str> {
    str_p(p, key).ok_or_else(|| bad(cmd, format!("need `{key}`")))
}

fn terms(cmd: &str, p: &Value) -> Result<Vec<String>> {
    match p.get("terms") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(a)) => a.iter().map(|v| v.as_str().map(str::to_string).ok_or_else(|| bad(cmd, "`terms` must be strings"))).collect(),
        Some(_) => Err(bad(cmd, "`terms` must be a list")),
    }
}

fn violations_json(v: &[Violation]) -> Value {
    v.iter()
        .map(|v| json!({"change": match v.change { Change::Missing => "missing", Change::Added => "added" }, "kind": v.kind.id(), "value": v.value}))
        .collect()
}

fn hint_json(h: &Hint) -> Value {
    match h {
        Hint::Phrase(p) => json!({"kind": "phrase", "value": p}),
        Hint::RepeatedOpening { word, count } => json!({"kind": "repeatedOpening", "value": word, "count": count}),
        Hint::LongSentences { average_words } => json!({"kind": "longSentences", "count": average_words}),
        Hint::MixedRegister => json!({"kind": "mixedRegister"}),
    }
}

fn analyze(_: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "humanize.text.analyze";
    let text = text_param(cmd, p, "text")?;
    let lang = str_p(p, "lang").unwrap_or("hu-HU");
    let err = |e: HumanizeError| bad(cmd, e.to_string());
    let found = extract_protected(text, &terms(cmd, p)?).map_err(err)?;
    Ok(json!({
        "hints": hints(text, lang).map_err(err)?.iter().map(hint_json).collect::<Vec<_>>(),
        "normalized": normalize(text).map_err(err)?,
        "protected": found.iter().map(|s| json!({"kind": s.kind.id(), "value": s.value})).collect::<Vec<_>>(),
    }))
}

fn check(_: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "humanize.text.verify";
    let (source, candidate) = (text_param(cmd, p, "source")?, text_param(cmd, p, "candidate")?);
    match verify(source, candidate, &terms(cmd, p)?) {
        Ok(_) => Ok(json!({"ok": true, "violations": []})),
        Err(HumanizeError::Violations(v)) => Ok(json!({"ok": false, "violations": violations_json(&v)})),
        Err(e) => Err(bad(cmd, e.to_string())),
    }
}

/// Where an accepted rewrite goes, with the text it replaces.
fn target(s: &Session, p: &Value) -> Result<(&'static str, ClipId, String)> {
    let cmd = "humanize.text.apply";
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    match (u64_p(p, "caption"), u64_p(p, "clip")) {
        (Some(id), None) => {
            let c = seq.caption_tracks.iter().flat_map(|t| &t.captions).find(|c| c.id == ClipId(id)).ok_or_else(|| bad(cmd, "no such caption"))?;
            Ok(("captions.setText", c.id, c.text.clone()))
        }
        (None, Some(_)) => {
            let clip = narration::target_clip(s, p).ok_or_else(|| bad(cmd, "no such narration clip"))?;
            let (_, item) = seq.find_item(clip).ok_or_else(|| bad(cmd, "no such clip"))?;
            let n = narration::narration_of(s, item.item).ok_or_else(|| bad(cmd, "the clip is not a narration"))?;
            Ok(("tts.edit", clip, n.text.clone()))
        }
        _ => Err(bad(cmd, "pass exactly one of `caption` and `clip`")),
    }
}

/// Write `text` only if it passes the check against what is there now; one undo step.
fn apply(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "humanize.text.apply";
    let text = text_param(cmd, p, "text")?;
    let (command, id, current) = target(s, p)?;
    let accepted = verify(&current, text, &terms(cmd, p)?).map_err(|e| match e {
        HumanizeError::Violations(v) => bad(cmd, format!("the rewrite changed protected content: {}", violations_json(&v))),
        e => bad(cmd, e.to_string()),
    })?;
    let key = if command == "tts.edit" { "clip" } else { "caption" };
    s.execute(command, json!({key: id.0, "text": accepted.text()}))?;
    Ok(json!({ key: id.0 }))
}

fn plan_json(plan: &DeliveryPlan) -> Result<Value> {
    let script = plan.to_script().map_err(|e| bad("humanize.voice.script", e.to_string()))?;
    Ok(json!({
        "phrases": plan.phrases.iter().map(|p| json!({"text": p.text, "lengthScale": p.length_scale, "pauseMs": p.pause_ms})).collect::<Vec<_>>(),
        "lexicon": plan.lexicon.iter().map(|s| json!({"written": s.written, "spoken": s.spoken})).collect::<Vec<_>>(),
        "script": script,
    }))
}

/// The plan in `p.phrases` and `p.lexicon`; values out of range are refused.
fn plan_param(cmd: &str, p: &Value) -> Result<DeliveryPlan> {
    let list = |key: &str| -> Result<Vec<Value>> {
        match p.get(key) {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Array(a)) => Ok(a.clone()),
            Some(_) => Err(bad(cmd, format!("`{key}` must be a list"))),
        }
    };
    let string = |v: &Value, key: &str| v.get(key).and_then(Value::as_str).map(str::to_string).ok_or_else(|| bad(cmd, format!("need `{key}`")));
    let mut plan = DeliveryPlan::default();
    for v in list("phrases")? {
        let length_scale = match v.get("lengthScale") {
            None => 1.0,
            Some(x) => x.as_f64().ok_or_else(|| bad(cmd, "`lengthScale` must be a number"))?,
        };
        let pause_ms = match v.get("pauseMs") {
            None => 0,
            Some(x) => x.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| bad(cmd, "`pauseMs` must be a whole number"))?,
        };
        plan.phrases.push(Phrase { text: string(&v, "text")?, length_scale, pause_ms });
    }
    for v in list("lexicon")? {
        plan.lexicon.push(Say { written: string(&v, "written")?, spoken: string(&v, "spoken")? });
    }
    if plan.phrases.is_empty() {
        return Err(bad(cmd, "the plan has no phrases"));
    }
    plan.check().map_err(|e| bad(cmd, e.to_string()))?;
    Ok(plan)
}

fn voice_plan(_: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "humanize.voice.plan";
    plan_json(&plan_delivery(text_param(cmd, p, "text")?).map_err(|e| bad(cmd, e.to_string()))?)
}

fn voice_script(_: &mut Session, p: &Value) -> Result<Value> {
    plan_json(&plan_param("humanize.voice.script", p)?)
}

/// Synthesize the plan, and change its tempo until it is as long as `target` (in ticks).
fn voice_fit(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "humanize.voice.fit";
    let target = p.get("target").and_then(Value::as_i64).filter(|t| *t > 0).ok_or_else(|| bad(cmd, "need a positive `target` in ticks"))?;
    let target_ms = Tick(target).to_units_floor(1000).max(1).unsigned_abs();
    let mut plan = plan_param(cmd, p)?;
    let measure = |s: &Session, plan: &DeliveryPlan| -> Result<Tick> {
        let mut q = p.clone();
        q["text"] = json!(plan.to_script().map_err(|e| bad(cmd, e.to_string()))?);
        narration::speech_length(s, cmd, &narration::settings(cmd, &q, None)?)
    };
    let mut measured = measure(s, &plan)?;
    let mut status = "fits";
    // a voice is not exactly linear in the tempo, so correct a few times
    for _ in 0..3 {
        match plan.refit(measured.to_units_floor(1000).max(1).unsigned_abs(), target_ms).map_err(|e| bad(cmd, e.to_string()))? {
            Refit::Fits => break,
            Refit::Adjusted(next) => {
                plan = next;
                measured = measure(s, &plan)?;
                status = "adjusted";
            }
            Refit::NeedsShorterText => {
                status = "needsShorterText";
                break;
            }
            Refit::NeedsLongerText => {
                status = "needsLongerText";
                break;
            }
        }
    }
    let mut out = plan_json(&plan)?;
    out["status"] = json!(status);
    out["measured"] = json!(measured.0);
    Ok(out)
}

/// Speak the plan: into narration `clip`, or a new narration clip at `at`.
fn voice_render(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "humanize.voice.render";
    let mut q = p.clone();
    q["text"] = json!(plan_param(cmd, p)?.to_script().map_err(|e| bad(cmd, e.to_string()))?);
    let command = if u64_p(p, "clip").is_some() { "tts.edit" } else { "tts.create" };
    s.execute(command, q)
}

/// Check the narration clips of the active sequence (or only `clip`) against their captions.
fn consistency(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "humanize.check";
    let only = match u64_p(p, "clip") {
        Some(_) => Some(narration::target_clip(s, p).ok_or_else(|| bad(cmd, "no such narration clip"))?),
        None => None,
    };
    let target = match p.get("target") {
        None | Some(Value::Null) => None,
        Some(v) => Some(Tick(v.as_i64().filter(|t| *t > 0).ok_or_else(|| bad(cmd, "`target` must be a positive number of ticks"))?)),
    };
    if target.is_some() && only.is_none() {
        return Err(bad(cmd, "`target` needs `clip`"));
    }
    let terms = terms(cmd, p)?;
    let seq = s.active_sequence().ok_or(EngineError::NoSequence)?;
    let mut clips: Vec<_> = seq
        .audio_tracks
        .iter()
        .flat_map(|t| &t.items)
        .filter(|it| only.is_none_or(|c| c == it.id))
        .filter_map(|it| Some((it, s.project.narrations.get(&it.item)?)))
        .collect();
    clips.sort_by_key(|(it, _)| it.start);
    let mut out = Vec::new();
    for (it, n) in clips {
        // a reversed, held or unreadable speed has no word places: the checks then say so
        let forward = !it.reverse && it.frame_hold.is_none() && it.speed.is_finite() && it.speed > 0.0;
        let words = if forward { narration::timeline_words(n, it) } else { Vec::new() };
        let mut captions: Vec<Timed> = seq
            .caption_tracks
            .first()
            .into_iter()
            .flat_map(|t| &t.captions)
            .filter(|c| {
                let middle = Tick(c.start.0.saturating_add(c.duration.0 / 2));
                middle >= it.start && middle < it.end()
            })
            .map(|c| Timed { text: c.text.clone(), start: c.start, end: c.start + c.duration })
            .collect();
        captions.sort_by_key(|c| c.start);
        let input = CheckInput {
            words: words.into_iter().map(|w| Timed { text: w.text, start: w.start, end: w.end }).collect(),
            captions,
            script: n.text.clone(),
            speech: if forward { Tick((n.speech_duration.0 as f64 / it.speed).round() as i64) } else { Tick::ZERO },
            target,
            heard: s.project.transcripts.get(&it.item).map(|t| t.words.iter().map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")),
            terms: terms.clone(),
        };
        let findings = cfa4_humanize::check(&input).map_err(|e| bad(cmd, e.to_string()))?;
        out.push(json!({
            "clip": it.id.0,
            "start": it.start.0,
            "findings": findings.iter().map(|f| json!({
                "check": f.check,
                "verdict": f.verdict.id(),
                "message": f.message_key,
                "start": f.at.map(|a| a.0.0),
            })).collect::<Vec<_>>(),
        }));
    }
    Ok(json!({"clips": out}))
}

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run, journal| CommandSpec {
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
        spec("humanize.text.analyze", "Analyze Text", r#"{"text":str,"lang":str="hu-HU","terms":[str]?}"#, analyze, false),
        spec("humanize.text.verify", "Verify Rewrite", r#"{"source":str,"candidate":str,"terms":[str]?}"#, check, false),
        spec("humanize.text.apply", "Apply Rewrite", r#"{"text":str,"caption":id?,"clip":id?,"terms":[str]?}"#, apply, true),
        spec("humanize.check", "Check Consistency", r#"{"clip":id?,"target":ticks?,"terms":[str]?}"#, consistency, false),
        spec("humanize.voice.plan", "Plan Delivery", r#"{"text":str}"#, voice_plan, false),
        spec(
            "humanize.voice.script",
            "Delivery Script",
            r#"{"phrases":[{"text":str,"lengthScale":f64?,"pauseMs":int?}],"lexicon":[{"written":str,"spoken":str}]?}"#,
            voice_script,
            false,
        ),
        spec(
            "humanize.voice.fit",
            "Fit Delivery",
            r#"{"phrases":[obj],"lexicon":[obj]?,"target":ticks,"voice":str?,"pitch":str?,"pace":f64?}"#,
            voice_fit,
            false,
        ),
        spec(
            "humanize.voice.render",
            "Speak Delivery",
            r#"{"phrases":[obj],"lexicon":[obj]?,"clip":id?,"at":ticks?,"voice":str?,"pitch":str?,"pace":f64?}"#,
            voice_render,
            true,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rewrite_that_changes_a_number_is_not_written() {
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let id = s.execute("captions.add", json!({"text": "Ez 50% volt."})).unwrap()["caption"].as_u64().unwrap();
        let err = s.execute("humanize.text.apply", json!({"caption": id, "text": "Ez 50 volt."})).unwrap_err().to_string();
        assert!(err.contains("protected"), "{err}");
        s.execute("humanize.text.apply", json!({"caption": id, "text": "Ez bizony 50% volt."})).unwrap();
        assert_eq!(s.execute("captions.list", json!({})).unwrap().to_string().matches("bizony").count(), 1);
        s.execute("edit.undo", json!({})).unwrap();
        assert!(!s.execute("captions.list", json!({})).unwrap().to_string().contains("bizony"));
    }

    #[test]
    fn a_delivery_plan_is_spoken_fitted_and_reloaded() {
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let mut plan = s.execute("humanize.voice.plan", json!({"text": "Hello there, my friend. This is a test."})).unwrap();
        assert_eq!(plan["phrases"].as_array().unwrap().len(), 3);
        plan["phrases"][0]["lengthScale"] = json!(1.2);
        plan["phrases"][1]["pauseMs"] = json!(400);
        let made = s.execute("humanize.voice.render", json!({"phrases": plan["phrases"], "at": 0})).unwrap();
        let saved = s.execute("tts.inspect", json!({"clip": made["clip"]})).unwrap();
        let again = s.execute("humanize.voice.plan", json!({"text": saved["narration"]["text"]})).unwrap();
        assert_eq!(again["phrases"], plan["phrases"]);

        let length = made["speechDuration"].as_i64().unwrap();
        let fit = s.execute("humanize.voice.fit", json!({"phrases": plan["phrases"], "target": length})).unwrap();
        assert_eq!(fit["status"], "fits");
        let fit = s.execute("humanize.voice.fit", json!({"phrases": plan["phrases"], "target": length / 3})).unwrap();
        assert_eq!(fit["status"], "needsShorterText");
        plan["phrases"][0]["lengthScale"] = json!(2.0);
        assert!(s.execute("humanize.voice.script", json!({"phrases": plan["phrases"]})).is_err());
    }

    #[test]
    fn a_narration_is_checked_against_its_captions() {
        let mut s = Session::default();
        s.execute("file.openDemoProject", json!({})).unwrap();
        let made = s.execute("tts.create", json!({"text": "Hello there, my friend.", "at": 0})).unwrap();
        let clip = made["clip"].clone();
        let report = |s: &mut Session, p: Value| s.execute("humanize.check", p).unwrap()["clips"][0]["findings"].clone();
        let r = report(&mut s, json!({"clip": clip}));
        assert_eq!(r.as_array().unwrap().len(), 5);
        assert_eq!(r[1]["verdict"], "notCheckable");
        let r = report(&mut s, json!({"clip": clip, "target": made["speechDuration"]}));
        assert_eq!(r[1]["verdict"], "pass");
        assert_eq!(r[4]["verdict"], "notCheckable");
        assert!(s.execute("humanize.check", json!({"target": 5})).is_err());
    }

    #[test]
    fn analyze_and_verify_are_queries() {
        let mut s = Session::default();
        let r = s.execute("humanize.text.analyze", json!({"text": "Továbbá 5 km."})).unwrap();
        assert_eq!(r["protected"][0]["value"], "5km");
        assert_eq!(r["hints"][0]["kind"], "phrase");
        let r = s.execute("humanize.text.verify", json!({"source": "5 km", "candidate": "5 m"})).unwrap();
        assert_eq!(r["ok"], false);
        assert!(s.execute("humanize.text.apply", json!({"text": "x"})).is_err());
    }
}
