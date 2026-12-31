//! Continuous gestures (a drag of a control, CFA4-BUI-ADAPTATION-001 N1). A command whose `merge`
//! parameter is a string belongs to the gesture of that key; `history.cancelGesture {key}` takes the
//! whole gesture back, leaving neither an undo nor a redo step. It works on [`Session::revert_to`],
//! so every command that writes through the undo history is covered.

use serde_json::Value;

use crate::{Session, UndoMark};

/// The last gesture that changed the project.
#[derive(Clone, Debug)]
pub(crate) struct Gesture {
    key: String,
    /// The history before its first edit.
    before: UndoMark,
    /// The history after its last edit: anything else since then moves the history on.
    after: UndoMark,
}

impl Session {
    /// The undo merge key a command's `merge` / `begin` parameters ask for: `merge` is true or the
    /// gesture's key string, `target` names what is dragged, `begin` starts a new step.
    pub(crate) fn merge_from(&mut self, params: &Value, target: impl FnOnce() -> String) -> Option<String> {
        let merge = match params.get("merge") {
            Some(Value::String(key)) if !key.is_empty() => Some(format!("{}:{key}", target())),
            Some(Value::Bool(true)) => Some(target()),
            _ => None,
        };
        if params.get("begin").and_then(Value::as_bool).unwrap_or(false) {
            self.history.merge_key = None;
        }
        merge
    }

    /// Record a finished top-level command; `mark` is where the history stood before it ran.
    pub(crate) fn track_gesture(&mut self, id: &str, params: &Value, mark: UndoMark) {
        // the history commands and a project switch end the gesture: nothing of it may be cancelled
        if id.starts_with("history.") || id.starts_with("file.") || matches!(id, "edit.undo" | "edit.redo") {
            self.gesture = None;
            return;
        }
        let Some(key) = params.get("merge").and_then(Value::as_str).filter(|k| !k.is_empty()) else { return };
        let now = self.undo_mark();
        let begin = params.get("begin").and_then(Value::as_bool).unwrap_or(false);
        match &mut self.gesture {
            Some(g) if !begin && g.key == key && g.after == mark => g.after = now,
            _ if now != mark => self.gesture = Some(Gesture { key: key.to_string(), before: mark, after: now }),
            // a new drag that changed nothing yet must not leave the previous one cancellable
            _ if begin => self.gesture = None,
            _ => {}
        }
    }

    /// Take back the gesture `key` if it is still the latest change. Returns the undo steps removed.
    pub(crate) fn cancel_gesture(&mut self, key: &str) -> usize {
        match self.gesture.take() {
            Some(g) if g.key == key && g.after == self.undo_mark() => self.revert_to(g.before),
            other => {
                self.gesture = other;
                0
            }
        }
    }
}
