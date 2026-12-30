//! Hungarian Translation Engine commands (CFA4-HUNGARIAN-TRANSLATION-ENGINE-001, phase P1).
//!
//! `translate.text`, `translate.result`, `translate.cancel` and `hte.models.list` are thin
//! wrappers over [`cfa4_hte`]: every entry point (UI, CLI, control channel, MCP) reaches the same
//! code by command id. None of them changes the project (not journaled).
//!
//! **Translation is a task-queue job** (plan §4.2: the HTE work is a `cfa4-tasks` task, the HTE an
//! ACS client). `translate.text` validates the request on the spot (a bad request is a
//! [`crate::EngineError::BadParams`], never a queued job), then runs the engine as a background job
//! through [`crate::background::start`]: it waits when the machine has no room and shows up in
//! `jobs.list`. `wait: true` runs it at once. The finished text is kept by job id for
//! `translate.result` (bounded, [`MAX_RESULTS`]). No engine is registered yet (the model
//! adapters arrive in phase P2), so `translate.text` answers "no engine supports ..." and the
//! source text stays with the caller (plan §4.1).

use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};

use cfa4_hte::{LangCode, Orchestrator, TranslateRequest};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::{Result, Session};

/// Finished translations kept for `translate.result` (oldest dropped first).
pub const MAX_RESULTS: usize = 64;

type Outcome = std::result::Result<cfa4_hte::Translation, String>;

/// The session's engines and finished translations.
pub struct HteState {
    /// The engines available in this build (none until phase P2).
    pub orchestrator: Arc<Orchestrator>,
    results: Arc<Mutex<Vec<(u64, Outcome)>>>,
}

impl Default for HteState {
    fn default() -> Self {
        Self { orchestrator: Arc::new(Orchestrator::new()), results: Arc::default() }
    }
}

fn store(results: &Mutex<Vec<(u64, Outcome)>>, job: u64, r: Outcome) {
    let mut v = results.lock().unwrap_or_else(PoisonError::into_inner);
    v.retain(|(j, _)| *j != job);
    v.push((job, r));
    if v.len() > MAX_RESULTS {
        let extra = v.len() - MAX_RESULTS;
        v.drain(..extra);
    }
}

fn lang(cmd: &str, p: &Value, key: &str) -> Result<LangCode> {
    let s = str_p(p, key).ok_or_else(|| bad(cmd, format!("`{key}` (language code) is required")))?;
    LangCode::parse(s).map_err(|e| bad(cmd, e.to_string()))
}

fn models_list(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(json!({ "engines": s.hte.orchestrator.engine_infos() }))
}

fn translate_text(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "translate.text";
    let req = TranslateRequest {
        source: lang(CMD, p, "source")?,
        target: lang(CMD, p, "target")?,
        text: str_p(p, "text").ok_or_else(|| bad(CMD, "`text` is required"))?.to_string(),
        engine: str_p(p, "engine").map(str::to_string),
    };
    let orch = s.hte.orchestrator.clone();
    // Refuse what cannot work before it takes a place in the queue; the source text stays with the caller.
    if let Err(f) = orch.check(&req) {
        return Err(bad(CMD, format!("{}; the source text is unchanged", f.error)));
    }
    let id = s.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
    let job = crate::Job { id, label: "Translating text".into(), progress: Default::default(), result: Default::default() };
    let (prog, res, results) = (job.progress.clone(), job.result.clone(), s.hte.results.clone());
    let run = crate::export_tools::guard_job(prog.clone(), res.clone(), move || {
        use std::sync::atomic::Ordering;
        let t0 = web_time::Instant::now();
        let r = if prog.cancel.load(Ordering::Relaxed) { Err("cancelled".to_string()) } else { orch.translate(&req).map_err(|f| f.to_string()) };
        let report = |secs| cfa4_export::Report { path: String::new(), frames: 0, seconds: secs, bytes: 0, render_fps: 0.0, extra_files: Vec::new() };
        let out = match &r {
            Ok(t) => {
                *prog.status.lock().unwrap_or_else(PoisonError::into_inner) = format!("translated by {}", t.engine);
                Ok(report(t0.elapsed().as_secs_f64()))
            }
            Err(e) => {
                *prog.status.lock().unwrap_or_else(PoisonError::into_inner) = e.clone();
                *prog.error.lock().unwrap_or_else(PoisonError::into_inner) = Some(e.clone());
                Err(e.clone())
            }
        };
        store(&results, id, r);
        prog.finished.store(true, Ordering::Relaxed);
        *res.lock().unwrap_or_else(PoisonError::into_inner) = Some(out);
    });
    s.jobs.push(job);
    if p.get("wait").and_then(Value::as_bool).unwrap_or(false) || cfg!(target_arch = "wasm32") {
        run();
        return result_json(s, id);
    }
    crate::background::start(s, id, crate::background::Need::background(512, 1), "cfa4-hte", run)?;
    Ok(json!({ "job": id }))
}

fn result_json(s: &Session, job: u64) -> Result<Value> {
    let r = s.hte.results.lock().unwrap_or_else(PoisonError::into_inner).iter().find(|(j, _)| *j == job).map(|(_, r)| r.clone());
    Ok(match r {
        Some(Ok(t)) => json!({"job": job, "state": "done", "text": t.text, "engine": t.engine}),
        Some(Err(e)) => json!({"job": job, "state": "failed", "error": e}),
        None if s.jobs.iter().any(|j| j.id == job) => json!({"job": job, "state": "running"}),
        None => return Err(bad("translate.result", "no such translation job")),
    })
}

fn translate_result(s: &mut Session, p: &Value) -> Result<Value> {
    result_json(s, u64_p(p, "job").ok_or_else(|| bad("translate.result", "need `job`"))?)
}

fn translate_cancel(s: &mut Session, p: &Value) -> Result<Value> {
    let id = u64_p(p, "job").ok_or_else(|| bad("translate.cancel", "need `job`"))?;
    if !s.hte.results.lock().unwrap_or_else(PoisonError::into_inner).iter().any(|(j, _)| *j == id) && !s.jobs.iter().any(|j| j.id == id) {
        return Err(bad("translate.cancel", "no such translation job"));
    }
    s.execute("jobs.cancel", json!({"job": id}))
}

fn spec(id: &'static str, label: &'static str, params: &'static str, run: fn(&mut Session, &Value) -> Result<Value>) -> CommandSpec {
    CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal: false, named: crate::commands::NamedKeys::NONE }
}

pub fn commands() -> Vec<CommandSpec> {
    vec![
        spec("hte.models.list", "List Translation Engines", "{}", models_list),
        spec("translate.text", "Translate Text", r#"{"source":"en","target":"hu","text":str,"engine":str?,"wait":bool?}"#, translate_text),
        spec("translate.result", "Translation Result", r#"{"job":id}"#, translate_result),
        spec("translate.cancel", "Cancel Translation", r#"{"job":id}"#, translate_cancel),
    ]
}

#[cfg(test)]
mod tests {
    use cfa4_hte::{LangPair, TranslateError, TranslationEngine};

    use super::*;
    use crate::EngineError;

    struct Fake;
    impl TranslationEngine for Fake {
        fn id(&self) -> &str {
            "fake"
        }
        fn pairs(&self) -> Vec<LangPair> {
            vec![LangPair { source: LangCode::parse("en").unwrap(), target: LangCode::parse("hu").unwrap() }]
        }
        fn translate(&self, req: &TranslateRequest) -> std::result::Result<String, TranslateError> {
            if req.text.contains("boom") {
                return Err(TranslateError::Engine { engine: "fake".into(), message: "worker crashed".into() });
            }
            Ok(format!("HU:{}", req.text))
        }
    }

    fn session_with_fake() -> Session {
        let mut s = Session::default();
        let mut o = Orchestrator::new();
        o.register(Box::new(Fake)).unwrap();
        s.hte.orchestrator = Arc::new(o);
        s
    }

    fn run(s: &mut Session, id: &str, p: Value) -> Result<Value> {
        s.execute(id, p)
    }

    #[test]
    fn models_list_is_empty_until_the_adapters_exist() {
        assert_eq!(run(&mut Session::default(), "hte.models.list", json!({})).unwrap(), json!({"engines": []}));
    }

    #[test]
    fn hostile_parameters_are_errors_not_panics() {
        let big = "x".repeat(cfa4_hte::MAX_TEXT_BYTES + 1);
        let mut s = session_with_fake();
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
            assert!(matches!(run(&mut s, "translate.text", p.clone()), Err(EngineError::BadParams { .. })), "{p}");
        }
        assert!(s.jobs.is_empty(), "a bad request never becomes a job");
    }

    #[test]
    fn without_an_engine_the_command_says_so() {
        let e = run(&mut Session::default(), "translate.text", json!({"source": "en", "target": "hu", "text": "keyframe"})).unwrap_err().to_string();
        assert!(e.contains("no engine supports en -> hu") && e.contains("source text is unchanged"), "{e}");
    }

    #[test]
    fn a_translation_runs_as_a_job_and_the_result_is_kept() {
        let mut s = session_with_fake();
        let r = run(&mut s, "translate.text", json!({"source": "en", "target": "hu", "text": "keyframe", "wait": true})).unwrap();
        assert_eq!(r["state"], "done");
        assert_eq!(r["text"], "HU:keyframe");
        assert_eq!(r["engine"], "fake");
        let job = r["job"].as_u64().unwrap();
        assert_eq!(run(&mut s, "translate.result", json!({"job": job})).unwrap()["text"], "HU:keyframe");
        assert!(s.jobs.iter().any(|j| j.id == job), "it is listed in jobs.list");
    }

    #[test]
    fn an_engine_failure_is_a_failed_job_not_a_crash() {
        let mut s = session_with_fake();
        let r = run(&mut s, "translate.text", json!({"source": "en", "target": "hu", "text": "boom", "wait": true})).unwrap();
        assert_eq!(r["state"], "failed");
        assert!(r["error"].as_str().unwrap().contains("worker crashed"));
    }

    #[test]
    fn a_queued_translation_can_be_cancelled_and_always_ends() {
        let mut s = session_with_fake();
        let req = json!({"source": "en", "target": "hu", "text": "keyframe"});
        // Queue it without waiting, cancel at once; pump drives the queue.
        let r = run(&mut s, "translate.text", req).unwrap();
        let job = r["job"].as_u64().unwrap();
        run(&mut s, "translate.cancel", json!({"job": job})).unwrap();
        for _ in 0..200 {
            crate::background::pump(&mut s);
            if !matches!(run(&mut s, "translate.result", json!({"job": job})).unwrap()["state"].as_str(), Some("running")) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let st = run(&mut s, "translate.result", json!({"job": job})).unwrap();
        // Cancelled in time: failed ("cancelled"); started first: done. Either way it ended.
        assert!(st["state"] == "failed" || st["state"] == "done", "{st}");
    }

    #[test]
    fn unknown_jobs_are_errors() {
        let mut s = Session::default();
        assert!(run(&mut s, "translate.result", json!({"job": 99})).is_err());
        assert!(run(&mut s, "translate.cancel", json!({"job": 99})).is_err());
        assert!(run(&mut s, "translate.result", json!({})).is_err());
    }

    #[test]
    fn kept_results_are_bounded() {
        let r = Mutex::new(Vec::new());
        for i in 0..(MAX_RESULTS as u64 + 10) {
            store(&r, i, Err("x".into()));
        }
        assert_eq!(r.lock().unwrap().len(), MAX_RESULTS);
    }
}
