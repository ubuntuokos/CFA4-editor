//! The wire entry of the GUI's own `human_only` path (ADR 0017, plan CFA4-DEV-PLANNOTATOR-001 ch. 15.6, Q-F3-2):
//! `engine.executeHuman` of `cfa4-cli serve` calls [`Session::execute_human_with_key`].
//!
//! The GUI process makes a random **gate key** at start and hands it to the engine child process in its
//! environment (`CFA4_GUI_GATE_KEY`); only the GUI's single code path (`human_gate.py`) sends it back with a
//! call. `control.py` does not forward `engine.executeHuman` at all, and neither does the MCP bridge. **The key
//! is defence in depth, not a boundary**: a process of the same OS user can read the child's environment
//! (the boundary of ADR 0017 already says so). This entry is general: any `human_only` command can use it;
//! it never runs a command that is not `human_only`.

use serde_json::Value;

use crate::{EngineError, Result, Session};

/// Equal without an early exit on the first different byte.
fn ct_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The shortest key accepted (the GUI makes 64 hex digits): a short or empty key is no key.
const MIN_KEY: usize = 32;

impl Session {
    /// Install the gate key the GUI process generated. A key shorter than [`MIN_KEY`] characters is ignored,
    /// so a missing or empty environment variable leaves the gate closed.
    pub fn set_human_gate_key(&mut self, key: &str) {
        self.human_gate_key = (key.len() >= MIN_KEY).then(|| key.to_owned());
    }

    /// Run a `human_only` command for the GUI's own path, after the gate key matched. A wrong or missing key,
    /// or a command that is not `human_only`, is refused and (for the Plan Review ids) recorded.
    pub fn execute_human_with_key(&mut self, id: &str, params: Value, key: &str) -> Result<Value> {
        let ok = self.human_gate_key.as_deref().is_some_and(|k| ct_eq(k, key));
        if !ok {
            let e = EngineError::HumanOnlyRefused(id.to_string());
            self.log.push(crate::panels::Level::Warning, id, format!("{e} (engine.executeHuman: the gate key is missing or wrong)"));
            self.report_human_only_refused(id, "engine.executeHuman");
            return Err(e);
        }
        if !crate::commands::is_human_only(id) {
            return Err(EngineError::Other(format!("engine.executeHuman runs human_only commands only; `{id}` is not one (use engine.execute)")));
        }
        self.execute_human(id, params)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    const KEY: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    #[test]
    fn the_gate_is_closed_without_a_key_and_with_a_wrong_one() {
        let mut s = Session::default();
        let id = crate::commands::TEST_HUMAN_ONLY;
        // no key installed: closed, even for an empty key
        for key in ["", KEY] {
            let e = s.execute_human_with_key(id, json!({}), key).expect_err("closed");
            assert!(matches!(e, EngineError::HumanOnlyRefused(_)), "{e}");
        }
        // a short key is not installed
        s.set_human_gate_key("short");
        assert!(matches!(s.execute_human_with_key(id, json!({}), "short"), Err(EngineError::HumanOnlyRefused(_))));
        s.set_human_gate_key("");
        assert!(matches!(s.execute_human_with_key(id, json!({}), ""), Err(EngineError::HumanOnlyRefused(_))));
        // a key is installed: a wrong one, a longer one and a prefix are refused
        s.set_human_gate_key(KEY);
        for key in ["", "x", &KEY[..63], &format!("{KEY}0"), &KEY.replace('0', "1")] {
            assert!(matches!(s.execute_human_with_key(id, json!({}), key), Err(EngineError::HumanOnlyRefused(_))), "{key}");
        }
    }

    #[test]
    fn the_right_key_reaches_the_gui_path_and_only_for_human_only_commands() {
        let mut s = Session::default();
        s.set_human_gate_key(KEY);
        // the made-up human-only id is not registered, so the gui path gets as far as the registry lookup
        let e = s.execute_human_with_key(crate::commands::TEST_HUMAN_ONLY, json!({}), KEY).expect_err("unknown");
        assert!(matches!(e, EngineError::UnknownCommand(_)), "{e}");
        // an ordinary command does not go through this entry
        let e = s.execute_human_with_key("sequence.inspect", json!({}), KEY).expect_err("not human only");
        assert!(e.to_string().contains("human_only commands only"), "{e}");
    }

    #[test]
    fn the_comparison_has_no_shortcut() {
        assert!(ct_eq("abc", "abc"));
        assert!(!ct_eq("abc", "abd"));
        assert!(!ct_eq("abc", "ab"));
        assert!(!ct_eq("", "a"));
    }
}
