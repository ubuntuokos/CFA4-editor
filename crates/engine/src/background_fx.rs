//! `ai.matting.background.blur` and `ai.matting.background.replace` (matting plan 1.1, BG-1):
//! one command that puts the Background Blur or Background Replace effect on a clip and sets its
//! parameters, so the Background tab, the CLI, the control channel and MCP do it the same way.
//! The matte comes from another video track (a key, a track matte, later an AI matte); this
//! needs no model. Both are the existing `effects.apply` and `effects.setParam` underneath, so
//! undo and the journal work as for any effect.

use cfa4_project::ClipId;
use serde_json::{Value, json};

use crate::commands::{CommandSpec, bad, bool_p, clips_p, has_seq, str_p};
use crate::{Result, Session};

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "ai.matting.background.blur",
            label: "Blur Background",
            menu: &[],
            shortcut: None,
            params: r#"{"clips":[id]? (default: the selection),"matteLayer":1..8 (the video track whose alpha or luminance is the foreground),"source":"alpha"|"luminance"?,"max":px?,"feather":px?,"stretch":bool?,"invert":bool?}; answers {"applied":[{"clip","index"}]}"#,
            enabled: has_seq,
            run: blur,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "ai.matting.background.replace",
            label: "Replace Background",
            menu: &[],
            shortcut: None,
            params: r#"{"clips":[id]? (default: the selection),"matteLayer":1..8,"replacement":1..8 (the video track shown behind the foreground),"source":"alpha"|"luminance"?,"feather":px?,"stretch":bool?,"invert":bool?}; answers {"applied":[{"clip","index"}]}"#,
            enabled: has_seq,
            run: replace,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}

fn blur(s: &mut Session, p: &Value) -> Result<Value> {
    run(s, p, "ai.matting.background.blur", "background_blur", &[])
}

fn replace(s: &mut Session, p: &Value) -> Result<Value> {
    run(s, p, "ai.matting.background.replace", "background_replace", &["replacement"])
}

/// A video track number 1..=8 (the effect's `Choice` index is that number).
fn track_p(p: &Value, cmd: &str, key: &str) -> Result<u64> {
    p.get(key).and_then(Value::as_u64).filter(|n| (1..=8).contains(n)).ok_or_else(|| bad(cmd, format!("need `{key}` as a video track number 1..8")))
}

fn run(s: &mut Session, p: &Value, cmd: &str, effect: &str, tracks: &[&str]) -> Result<Value> {
    let matte = track_p(p, cmd, "matteLayer")?;
    let mut sets: Vec<(&str, Value)> = vec![("layer", json!(matte))];
    for key in tracks {
        sets.push((key, json!(track_p(p, cmd, key)?)));
    }
    match str_p(p, "source") {
        None | Some("alpha") => {}
        Some("luminance") => sets.push(("source", json!(1))),
        Some(other) => return Err(bad(cmd, format!("`source` is `alpha` or `luminance`, not `{other}`"))),
    }
    let numbers: &[&str] = if effect == "background_blur" { &["max", "feather"] } else { &["feather"] };
    for key in numbers {
        if let Some(v) = p.get(*key).filter(|v| !v.is_null()) {
            let x = v.as_f64().filter(|x| x.is_finite() && *x >= 0.0).ok_or_else(|| bad(cmd, format!("`{key}` is a number of pixels, 0 or more")))?;
            sets.push((key, json!(x)));
        }
    }
    for key in ["stretch", "invert"] {
        if let Some(b) = bool_p(p, key) {
            sets.push((key, json!(b)));
        }
    }
    let clips: Vec<ClipId> = clips_p(s, p);
    if clips.is_empty() {
        return Err(bad(cmd, "select clips first (or pass `clips`)"));
    }
    let r = s.execute("effects.apply", json!({"clips": clips.iter().map(|c| c.0).collect::<Vec<_>>(), "effect": effect}))?;
    let applied = r.get("applied").and_then(Value::as_array).cloned().unwrap_or_default();
    for a in &applied {
        let (Some(clip), Some(index)) = (a.get("clip").and_then(Value::as_u64), a.get("index").and_then(Value::as_u64)) else { continue };
        for (i, (param, value)) in sets.iter().enumerate() {
            // one undo step per clip for all of its parameters: the later setParams merge into the first
            let merge = format!("{cmd}:{clip}");
            s.execute("effects.setParam", json!({"clip": clip, "effect": index, "param": param, "value": value, "merge": merge, "begin": i == 0}))?;
        }
    }
    Ok(json!({"applied": applied}))
}
