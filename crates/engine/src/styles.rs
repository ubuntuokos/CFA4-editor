//! Style commands (phase F6c): `style.loadDir`, `style.list`, `style.get`, `style.resolveTaste`, and
//! the `style` parameter of `recipe.apply`. The package format is `cfa4-style` (W-5, D-23): a folder
//! with a `STYLE.md`, one SHA-256 identity over every file, the project's `TASTE.md`.
//!
//! * A style's tokens (`<recipe-id>.<parameter>`) only ever set parameters a loaded recipe has, and
//!   a value the parameter cannot take is dropped with a note; an explicit `params` value always wins.
//! * A reference `id@hash` must match the loaded style's hash exactly: a style that changed is
//!   another style, and the call is refused rather than applying something else.
//! * Nothing here writes a file; the style's prose is described, never copied into a project.

use std::collections::BTreeMap;
use std::path::Path;

use cfa4_recipe::schema::ParamKind;
use cfa4_recipe::{Recipe, RecipeUse};
use cfa4_style::{Style, StyleError, TokenValue};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{Result, Session};

fn token_json(v: &TokenValue) -> Value {
    match v {
        TokenValue::Number(n) => json!(n),
        TokenValue::Bool(b) => json!(b),
        TokenValue::Text(t) => json!(t),
    }
}

fn summary(st: &Style) -> Value {
    json!({
        "id": st.id, "name": st.name, "summary": st.summary, "hash": st.hash, "license": st.license,
        "roles": st.roles, "motifs": st.motifs, "tokens": st.tokens.len(), "diagnostics": st.diagnostics.len(),
    })
}

fn diagnostics(st: &[cfa4_style::Diagnostic]) -> Vec<Value> {
    st.iter().map(|d| json!({"line": d.line, "message": d.message})).collect()
}

fn style_error(e: &StyleError) -> String {
    e.to_string()
}

fn load_dir(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "style.loadDir";
    let path = str_p(p, "path").ok_or_else(|| bad(CMD, "need `path` (a folder holding one folder per style)"))?;
    let (ok, mut rejected) = cfa4_style::read_library(Path::new(path)).map_err(|e| bad(CMD, style_error(&e)))?;
    let mut keep = Vec::new();
    for st in ok {
        // an unknown or closed licence does not enter the library (R4.3)
        if st.license.is_empty() || !cfa4_recipe::validate::ALLOWED_LICENSES.contains(&st.license.as_str()) {
            rejected.push((st.id.clone(), StyleError::Unreadable(format!("the licence `{}` is not on the open list", st.license))));
        } else if st.name.is_empty() {
            rejected.push((st.id.clone(), StyleError::Unreadable("the style has no `name`".into())));
        } else {
            keep.push(st);
        }
    }
    // replaced as a whole: a failed load (the `?` above) leaves the previous library
    s.styles = keep;
    Ok(json!({
        "accepted": s.styles.iter().map(summary).collect::<Vec<_>>(),
        "rejected": rejected.iter().map(|(f, e)| json!({"folder": f, "message": style_error(e)})).collect::<Vec<_>>(),
        "styles": s.styles.len(),
    }))
}

fn list(s: &mut Session, _p: &Value) -> Result<Value> {
    Ok(json!({"styles": s.styles.iter().map(summary).collect::<Vec<_>>(), "total": s.styles.len()}))
}

/// `id` or `id@hash`: the loaded style, refusing a hash that is not the loaded one.
pub(crate) fn find_style<'a>(s: &'a Session, cmd: &str, reference: &str) -> Result<&'a Style> {
    let (id, hash) = match reference.split_once('@') {
        Some((i, h)) => (i, Some(h)),
        None => (reference, None),
    };
    let st = s.styles.iter().find(|x| x.id == id).ok_or_else(|| bad(cmd, format!("no style `{id}` (load a folder with style.loadDir)")))?;
    if let Some(h) = hash
        && h != st.hash
    {
        return Err(bad(cmd, format!("the style `{id}` is not the one `{reference}` names: its hash is {} (the style changed)", st.hash)));
    }
    Ok(st)
}

fn get(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "style.get";
    let r = str_p(p, "style").ok_or_else(|| bad(CMD, "need `style` (id or id@hash)"))?;
    let st = find_style(s, CMD, r)?;
    Ok(json!({
        "style": summary(st),
        "tokens": st.tokens.iter().map(|(k, v)| (k.clone(), token_json(v))).collect::<serde_json::Map<_, _>>(),
        "prose": st.prose,
        "diagnostics": diagnostics(&st.diagnostics),
    }))
}

/// The tokens of `tokens` that belong to `recipe` and can be applied, as a JSON `params` object,
/// and a note for each one that cannot.
fn tokens_for(recipe: &Recipe, tokens: &BTreeMap<String, TokenValue>, notes: &mut Vec<String>) -> serde_json::Map<String, Value> {
    let mut out = serde_json::Map::new();
    let prefix = format!("{}.", recipe.id);
    for (k, v) in tokens.iter().filter(|(k, _)| k.starts_with(&prefix)) {
        let name = &k[prefix.len()..];
        let Some(param) = recipe.parameters.iter().find(|p| p.name == name) else {
            notes.push(format!("the recipe `{}` has no parameter `{name}`; the token `{k}` was not applied", recipe.id));
            continue;
        };
        let mut j = token_json(v);
        // a duration parameter is in ticks: a style writes whole ticks as a number
        if matches!(param.kind, ParamKind::Duration { .. })
            && let Some(n) = j.as_f64().filter(|n| n.fract() == 0.0 && n.abs() < 9.0e15)
        {
            j = json!(n as i64);
        }
        let mut probe = serde_json::Map::new();
        probe.insert(name.to_string(), j.clone());
        match crate::recipes::resolve_params("style", recipe, &Value::Object(probe)) {
            Ok(_) => {
                out.insert(name.to_string(), j);
            }
            Err(e) => notes.push(format!("the token `{k}` was not applied: {e}")),
        }
    }
    out
}

/// What `recipe.apply` uses for the parameters: the style's tokens for this recipe (when the call
/// names a `style`), under the explicit `params`. Returns the merged object and the notes.
pub(crate) fn merged_params(s: &Session, cmd: &str, p: &Value, recipe: &Recipe) -> Result<(Value, Vec<String>)> {
    let explicit = p.get("params").cloned().unwrap_or(Value::Null);
    let Some(reference) = p.get("style").filter(|v| !v.is_null()) else { return Ok((explicit, Vec::new())) };
    let reference = reference.as_str().ok_or_else(|| bad(cmd, "`style` must be a style id or id@hash"))?;
    let st = find_style(s, cmd, reference)?;
    let mut notes = Vec::new();
    let mut merged = tokens_for(recipe, &st.tokens, &mut notes);
    match explicit {
        Value::Null => {}
        Value::Object(o) => merged.extend(o),
        other => return Ok((other, notes)), // resolve_params refuses a non-object
    }
    Ok((Value::Object(merged), notes))
}

pub(crate) fn note(out: &mut Value, notes: Vec<String>) {
    if !notes.is_empty() {
        out["styleNotes"] = json!(notes);
    }
}

/// `style.resolveTaste {source | path}`: what a project's `TASTE.md` follows. A style named by
/// `extends` is found only when its hash is the loaded one; the project's own tokens win over the
/// style's. Never fails on a bad field.
fn resolve_taste(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "style.resolveTaste";
    let text = match (str_p(p, "source"), str_p(p, "path")) {
        (Some(t), None) => t.to_string(),
        (None, Some(path)) => {
            let m = std::fs::symlink_metadata(path).map_err(|e| bad(CMD, e.to_string()))?;
            if !m.is_file() || m.len() > cfa4_style::limits::MAX_FILE_BYTES as u64 {
                return Err(bad(CMD, "`path` must be a regular TASTE.md file of at most 256 KiB"));
            }
            String::from_utf8(std::fs::read(path).map_err(|e| bad(CMD, e.to_string()))?).map_err(|_| bad(CMD, "TASTE.md is not UTF-8 text"))?
        }
        _ => return Err(bad(CMD, "give exactly one of `source` (the text) and `path`")),
    };
    let taste = cfa4_style::parse_taste(&text);
    let mut tokens: BTreeMap<String, TokenValue> = BTreeMap::new();
    let mut status = json!("none");
    let mut style_json = Value::Null;
    if let Some((id, hash)) = &taste.extends {
        match s.styles.iter().find(|x| &x.id == id) {
            None => status = json!("missing"),
            Some(st) if &st.hash != hash => {
                status = json!("changed");
                style_json = json!({"id": st.id, "hash": st.hash});
            }
            Some(st) => {
                status = json!("found");
                tokens = st.tokens.clone();
                style_json = summary(st);
            }
        }
    }
    tokens.extend(taste.tokens.clone());
    let mut notes = Vec::new();
    let mut applicable = serde_json::Map::new();
    let ids: Vec<String> = s.recipes.ids().map(str::to_string).collect();
    for id in ids {
        let Some(e) = s.recipes.latest(&id).filter(|e| e.meta.approval.usable()) else { continue };
        let r = tokens_for(&e.recipe, &tokens, &mut notes);
        if !r.is_empty() {
            applicable.insert(id, Value::Object(r));
        }
    }
    Ok(json!({
        "extends": taste.extends.as_ref().map(|(i, h)| json!({"id": i, "hash": h})),
        "status": status,
        "style": style_json,
        "tokens": tokens.iter().map(|(k, v)| (k.clone(), token_json(v))).collect::<serde_json::Map<_, _>>(),
        "params": applicable,
        "notes": notes,
        "prose": taste.prose,
        "diagnostics": diagnostics(&taste.diagnostics),
    }))
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "style.loadDir",
            label: "Load Style Folder",
            menu: &[],
            shortcut: None,
            params: r#"{"path":str (a folder with one folder per style, each with a STYLE.md; no symbolic link)}"#,
            enabled: always,
            run: load_dir,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "style.list",
            label: "List Styles",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: list,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "style.get",
            label: "Style Details",
            menu: &[],
            shortcut: None,
            params: r#"{"style":"id"|"id@hash"}"#,
            enabled: always,
            run: get,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
        CommandSpec {
            id: "style.resolveTaste",
            label: "Resolve Project Taste",
            menu: &[],
            shortcut: None,
            params: r#"{"source":str (TASTE.md text)|"path":str (a TASTE.md file)}"#,
            enabled: always,
            run: resolve_taste,
            journal: false,
            named: crate::commands::NamedKeys::NONE,
        },
    ]
}
