//! The store-backed Plan Review backend of the engine's `human_only` commands (CFA4-DEV-PLANNOTATOR-001 F3).
//! `serve` installs it at start; the engine calls it only on the GUI's own path. The rules and the
//! transactions are in `cfa4_store::plan_decision`; this is the thin glue the layering needs (the engine does
//! not depend on the store).

use cfa4_engine::Session;
use cfa4_engine::plan_review::{BackendError, HumanContext, PlanBackend};
use cfa4_store::plan_decision::{Human, human_call, refused_call};
use serde_json::Value;

struct StoreBackend;

impl PlanBackend for StoreBackend {
    fn call(&self, command: &str, params: &Value, human: &HumanContext) -> Result<Value, BackendError> {
        let human = Human { name: human.name.clone(), uid: human.uid, gui_session_id: human.gui_session_id.clone() };
        human_call(command, params, &human).map_err(|e| BackendError { code: e.code.to_owned(), message: e.message })
    }

    fn refused(&self, command: &str, channel: &str) {
        // a failure to record leaves the refusal itself untouched
        let _ = refused_call(command, channel);
    }
}

/// Install the backend, the GUI session id and the gate key the GUI process put in the environment of this
/// engine process. Without a key the `engine.executeHuman` gate stays closed.
pub fn install(s: &mut Session) {
    s.set_plan_backend(std::sync::Arc::new(StoreBackend));
    if let Ok(id) = std::env::var("CFA4_GUI_SESSION_ID") {
        s.set_gui_session_id(id);
    }
    if let Ok(key) = std::env::var("CFA4_GUI_GATE_KEY") {
        s.set_human_gate_key(&key);
    }
}
