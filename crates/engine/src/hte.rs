//! Hungarian Translation Engine commands (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001, phase P1).
//!
//! `translate.text` and `hte.models.list` are thin wrappers over [`cfa4_hte`]: every entry point
//! (UI, CLI, control channel, MCP) reaches the same code by command id. Both are read-only
//! queries (no project change, not journaled). All parameters are hostile; `cfa4-hte` bounds and
//! validates them, so a bad language code or a huge text is a [`EngineError::BadParams`], never a
//! panic. No engine is registered yet (the model adapters arrive in phase P2), so `translate.text`
//! answers "no engine supports …" and the source text stays with the caller.

use serde_json::{Value, json};

use cfa4_hte::{LangCode, Orchestrator, TranslateError, TranslateRequest};

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{Result, Session};

/// The orchestrator with the engines available in this build (none until phase P2).
fn orchestrator() -> Orchestrator {
    Orchestrator::new()
}

fn lang(cmd: &str, p: &Value, key: &str) -> Result<LangCode> {
    let s = str_p(p, key).ok_or_else(|| bad(cmd, format!("`{key}` (language code) is required")))?;
    LangCode::parse(s).map_err(|e| bad(cmd, e.to_string()))
}

fn models_list(_: &mut Session, _: &Value) -> Result<Value> {
    let o = orchestrator();
    Ok(json!({ "engines": o.engine_infos() }))
}

fn translate_text(_: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "translate.text";
    let req = TranslateRequest {
        source: lang(CMD, p, "source")?,
        target: lang(CMD, p, "target")?,
        text: str_p(p, "text").ok_or_else(|| bad(CMD, "`text` is required"))?.to_string(),
        engine: str_p(p, "engine").map(str::to_string),
    };
    match orchestrator().translate(&req) {
        Ok(t) => Ok(json!({ "text": t.text, "engine": t.engine })),
        Err(f) => Err(match f.error {
            e @ (TranslateError::BadLanguage(_)
            | TranslateError::EmptyText
            | TranslateError::TextTooLong(_)
            | TranslateError::SameLanguage(_)
            | TranslateError::BadEngineId) => bad(CMD, e.to_string()),
            // The engine side failed: say why, and keep the source text with the caller (plan §4.1).
            e => bad(CMD, format!("{e}; the source text is unchanged")),
        }),
    }
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        CommandSpec {
            id: "hte.models.list",
            label: "List Translation Engines",
            menu: &[],
            shortcut: None,
            params: "{}",
            enabled: always,
            run: models_list,
            journal: false,
        },
        CommandSpec {
            id: "translate.text",
            label: "Translate Text",
            menu: &[],
            shortcut: None,
            params: r#"{"source":"en","target":"hu","text":str,"engine":str?}"#,
            enabled: always,
            run: translate_text,
            journal: false,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(id: &str, p: Value) -> Result<Value> {
        Session::default().execute(id, p)
    }

    #[test]
    fn models_list_is_empty_until_the_adapters_exist() {
        assert_eq!(run("hte.models.list", json!({})).unwrap(), json!({"engines": []}));
    }

    #[test]
    fn hostile_parameters_are_errors_not_panics() {
        let big = "x".repeat(cfa4_hte::MAX_TEXT_BYTES + 1);
        for p in [
            json!({}),
            json!({"source": "en", "target": "hu"}),
            json!({"source": "english", "target": "hu", "text": "hi"}),
            json!({"source": "en", "target": "en", "text": "hi"}),
            json!({"source": "en", "target": "hu", "text": "  "}),
            json!({"source": "en", "target": "hu", "text": big}),
            json!({"source": "en", "target": "hu", "text": "hi", "engine": "../x"}),
            json!({"source": 1, "target": null, "text": 5}),
        ] {
            assert!(matches!(run("translate.text", p.clone()), Err(crate::EngineError::BadParams { .. })), "{p}");
        }
    }

    #[test]
    fn without_an_engine_the_command_says_so() {
        let e = run("translate.text", json!({"source": "en", "target": "hu", "text": "keyframe"})).unwrap_err().to_string();
        assert!(e.contains("no engine supports en -> hu") && e.contains("source text is unchanged"), "{e}");
    }
}
