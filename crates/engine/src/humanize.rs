//! `humanize.text.*` commands (CFA4-HUMANIZER-001 H1a): look at a text, check a rewrite against
//! its original, and write an accepted rewrite to a caption or a narration. No model is involved;
//! the rules are in `cfa4-humanize`.

use cfa4_humanize::{Change, Hint, HumanizeError, Violation, extract_protected, hints, normalize, verify};
use cfa4_project::ClipId;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, str_p, u64_p};
use crate::{EngineError, Result, Session, narration};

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

pub fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run, journal| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal };
    vec![
        spec("humanize.text.analyze", "Analyze Text", r#"{"text":str,"lang":str="hu-HU","terms":[str]?}"#, analyze, false),
        spec("humanize.text.verify", "Verify Rewrite", r#"{"source":str,"candidate":str,"terms":[str]?}"#, check, false),
        spec("humanize.text.apply", "Apply Rewrite", r#"{"text":str,"caption":id?,"clip":id?,"terms":[str]?}"#, apply, true),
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
