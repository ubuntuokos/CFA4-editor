//! `hardware.*` of the preferences: the per-card "usable for AI tasks" switch
//! (CFA4-ADAPTIVE-CAPABILITY-001 §8).
//!
//! `hardware.aiGpus.<PCI address>/<vendor:device>` is `true` (on) or `false` (off); no entry (or
//! `null`) is "not set", where a card that drives no display takes AI work and one that drives a
//! display, or whose display use is unknown, does not. The key names the card and its slot, so a
//! replaced card starts as "not set".
//!
//! Writing it is `human_only` (R5.12, ADR 0017): the shared entry point (control channel, MCP, CLI,
//! automation) refuses a `prefs.set` that names it; only the GUI's own user-gesture path sets it.
//! `prefs.reset` keeps it, so no other caller can turn a switched-off card back on.

use std::collections::BTreeMap;

use cfa4_tasks::gpumem::PciAddress;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The preference path of the map.
pub const AI_GPUS_KEY: &str = "hardware.aiGpus";
/// The most cards whose switch is stored.
pub const MAX_AI_GPUS: usize = 64;

/// `hardware.*`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct HardwarePrefs {
    /// By card key (`0000:07:00.0/10de:24b0`).
    pub ai_gpus: BTreeMap<String, bool>,
}

impl HardwarePrefs {
    /// Drops entries with a malformed key and keeps at most [`MAX_AI_GPUS`].
    pub fn clamp(&mut self) {
        self.ai_gpus.retain(|k, _| valid_card_key(k));
        while self.ai_gpus.len() > MAX_AI_GPUS {
            self.ai_gpus.pop_last();
        }
    }

    /// `hardware.aiGpus.<card>` = `true`, `false`, or `null` (not set).
    pub fn set(&mut self, card: &str, value: &Value) -> Result<(), String> {
        let key = format!("{AI_GPUS_KEY}.{card}");
        if !valid_card_key(card) {
            return Err(format!("`{key}`: `{card}` is not a card (PCI address and device id, `0000:07:00.0/10de:24b0`)"));
        }
        match value {
            Value::Null => {
                self.ai_gpus.remove(card);
            }
            Value::Bool(on) => {
                if self.ai_gpus.len() >= MAX_AI_GPUS && !self.ai_gpus.contains_key(card) {
                    return Err(format!("`{key}`: too many cards"));
                }
                self.ai_gpus.insert(card.to_string(), *on);
            }
            _ => return Err(format!("`{key}` must be true, false or null")),
        }
        Ok(())
    }
}

/// `<canonical PCI address>/<4 hex>:<4 hex>`, all lower case.
pub fn valid_card_key(card: &str) -> bool {
    let id = |t: &str| t.len() == 4 && t.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    card.split_once('/').is_some_and(|(pci, device)| {
        PciAddress::parse(pci).is_some_and(|a| a.to_string() == pci) && device.split_once(':').is_some_and(|(v, d)| id(v) && id(d))
    })
}

/// The card of `hardware.aiGpus.<card>`.
pub fn card_of(key: &str) -> Option<&str> {
    key.strip_prefix(AI_GPUS_KEY)?.strip_prefix('.')
}

/// Whether writing `key` changes a card's switch (the whole group included).
fn is_ai_gpu_key(key: &str) -> bool {
    key == "hardware" || key == AI_GPUS_KEY || card_of(key).is_some()
}

/// The first `human_only` card switch a `prefs.set` parameter object names (`key` or `values`).
pub fn switch_key_in(params: &Value) -> Option<String> {
    let single = params.get("key").and_then(Value::as_str).filter(|k| is_ai_gpu_key(k));
    let many = params.get("values").and_then(Value::as_object).and_then(|m| m.keys().find(|k| is_ai_gpu_key(k)).map(String::as_str));
    single.or(many).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::autosave::Preferences;
    use crate::{EngineError, Session};

    const CARD: &str = "0000:07:00.0/10de:24b0";

    fn key() -> String {
        format!("{AI_GPUS_KEY}.{CARD}")
    }

    #[test]
    fn a_card_is_on_off_or_not_set() {
        let mut p = Preferences::default();
        assert_eq!(p.get(&key()), None);
        p.set(&key(), json!(true)).unwrap();
        assert_eq!(p.get(&key()), Some(json!(true)));
        p.set(&key(), json!(false)).unwrap();
        assert_eq!(p.get(AI_GPUS_KEY), Some(json!({CARD: false})));
        let back = Preferences::from_value(p.to_value());
        assert_eq!(back.hardware, p.hardware);
        p.set(&key(), Value::Null).unwrap();
        assert!(p.hardware.ai_gpus.is_empty());
    }

    #[test]
    fn only_real_cards_and_booleans_are_stored() {
        let mut p = Preferences::default();
        for bad in ["renderD128", "0000:07:00.0", "7:0.0/10de:24b0", "0000:07:00.0/10DE:24B0", "0000:07:00.0/10de:24b0.x", ""] {
            assert!(p.set(&format!("{AI_GPUS_KEY}.{bad}"), json!(true)).is_err(), "{bad}");
        }
        assert!(p.set(&key(), json!("yes")).is_err());
        assert!(p.set(AI_GPUS_KEY, json!({})).is_err());
        let damaged = Preferences::from_value(json!({"hardware": {"aiGpus": {CARD: true, "bad": true}}}));
        assert_eq!(damaged.hardware.ai_gpus.keys().collect::<Vec<_>>(), [CARD]);
    }

    #[test]
    fn only_the_gui_gesture_path_writes_a_switch_and_reset_keeps_it() {
        let mut s = Session::default();
        for params in [
            json!({"key": key(), "value": true}),
            json!({"key": key(), "value": null}),
            json!({"values": {"autoSave.maxVersions": 7, key(): false}}),
            json!({"key": AI_GPUS_KEY, "value": {}}),
            json!({"key": "hardware", "value": {}}),
        ] {
            let err = s.execute("prefs.set", params.clone()).unwrap_err();
            assert!(matches!(err, EngineError::HumanOnlyPrefRefused(_)), "{params}: {err}");
        }
        assert!(s.prefs.hardware.ai_gpus.is_empty());
        s.execute_human("prefs.set", json!({"key": key(), "value": false})).unwrap();
        s.execute("prefs.reset", json!({})).unwrap();
        assert_eq!(s.prefs.hardware.ai_gpus.get(CARD), Some(&false));
        assert!(s.execute("prefs.reset", json!({"category": "hardware"})).is_err());
    }
}
