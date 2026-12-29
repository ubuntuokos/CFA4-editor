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

use cfa4_tasks::budget::{Budget, BudgetSettings};
use cfa4_tasks::gpumem::PciAddress;
use cfa4_tasks::{Snapshot, resources::GpuNominal};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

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

/// Add to every GPU of a `hardware.inventory` report (`inventory.devices[]`) its `pciAddress`,
/// `drivesDisplay`, `vramBytes`, `computeCapability` and `aiUse`: the card's preference `key`,
/// whether it takes AI work now (`enabled`) and without a switch (`default`), the switch itself
/// (`setting`, `null` when not set) and why not (`reason`). A number that is not known is `null`.
pub fn annotate(report: &mut Value, snap: &Snapshot, ai_gpus: &BTreeMap<String, bool>, compute: &BTreeMap<String, (u32, u32)>) {
    let nominal = &snap.nominal;
    let budget = Budget::new(nominal, &BudgetSettings { ai_gpus: ai_gpus.clone(), ..BudgetSettings::default() });
    let unset = Budget::new(nominal, &BudgetSettings::default());
    let Some(devices) = report.pointer_mut("/inventory/devices").and_then(Value::as_array_mut) else { return };
    for device in devices {
        let Some(node) = device.get("node").and_then(Value::as_str).and_then(|id| id.strip_prefix("gpu:")) else { continue };
        let Some(gpu) = nominal.gpus.iter().find(|g| g.node.eq_ignore_ascii_case(node)) else { continue };
        let Some(fields) = device.as_object_mut() else { continue };
        fields.insert("pciAddress".into(), json!(gpu.pci));
        fields.insert("drivesDisplay".into(), json!(gpu.drives_display));
        fields.insert("vramBytes".into(), json!(gpu.vram_total_bytes));
        let capability = gpu.pci.as_ref().and_then(|p| compute.get(p)).map(|(major, minor)| format!("{major}.{minor}"));
        fields.insert("computeCapability".into(), json!(capability));
        fields.insert("aiUse".into(), ai_use(gpu, ai_gpus, &budget, &unset));
    }
}

fn ai_use(gpu: &GpuNominal, ai_gpus: &BTreeMap<String, bool>, budget: &Budget, unset: &Budget) -> Value {
    let key = gpu.ai_key();
    let setting = key.as_ref().and_then(|k| ai_gpus.get(k));
    let reason = budget
        .excluded
        .iter()
        .filter_map(|e| serde_json::to_value(e).ok())
        .find(|e| e.get("node").and_then(Value::as_str) == Some(gpu.node.as_str()))
        .and_then(|e| e.get("reason").cloned());
    json!({"key": key, "enabled": budget.gpu(&gpu.node).is_some(), "default": unset.gpu(&gpu.node).is_some(), "setting": setting, "reason": reason})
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
    fn the_inventory_says_what_each_card_may_do() {
        use cfa4_tasks::resources::Nominal;
        let gpu = |node: &str, display, pci: &str| GpuNominal {
            node: node.into(),
            vendor: cfa4_route::Vendor::Nvidia,
            driver: "nvidia".into(),
            vram_total_bytes: Some(8 << 30),
            drives_display: Some(display),
            pci: Some(pci.into()),
            pci_id: Some("10de:24b0".into()),
        };
        let snap = Snapshot {
            nominal: Nominal { gpus: vec![gpu("renderD128", true, "0000:07:00.0"), gpu("renderD129", false, "0000:41:00.0")], ..Nominal::default() },
            ..Snapshot::default()
        };
        let mut report = json!({"inventory": {"devices": [{"node": "gpu:renderd128"}, {"node": "gpu:renderd129"}, {"node": "npu:accel0"}]}});
        let switches = BTreeMap::from([(CARD.to_string(), true)]);
        annotate(&mut report, &snap, &switches, &BTreeMap::from([("0000:07:00.0".to_string(), (8, 6))]));
        let devices = &report["inventory"]["devices"];
        assert_eq!(devices[0]["aiUse"], json!({"key": CARD, "enabled": true, "default": false, "setting": true, "reason": null}));
        assert_eq!(
            (&devices[0]["pciAddress"], &devices[0]["computeCapability"], &devices[0]["drivesDisplay"]),
            (&json!("0000:07:00.0"), &json!("8.6"), &json!(true))
        );
        assert_eq!((&devices[1]["aiUse"]["enabled"], &devices[1]["aiUse"]["setting"]), (&json!(true), &json!(null)));
        assert!(devices[2].get("aiUse").is_none(), "no switch on an NPU");
        annotate(&mut report, &snap, &BTreeMap::new(), &BTreeMap::new());
        assert_eq!(report["inventory"]["devices"][0]["aiUse"]["reason"], json!("drivesDisplay"));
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

    #[test]
    fn a_switch_that_cannot_be_saved_is_not_applied() {
        let file = std::env::temp_dir().join(format!("cfa4-ai-gpu-unwritable-{}", std::process::id()));
        std::fs::write(&file, b"not a directory").unwrap();
        let mut s = Session { prefs_path: Some(file.join("preferences.json")), ..Session::default() };
        let mut p = s.prefs.clone();
        p.hardware.ai_gpus.insert(key(), true);
        assert!(s.set_prefs(p).is_err());
        assert!(s.prefs.hardware.ai_gpus.is_empty());
        assert!(s.tasks.settings().ai_gpus.is_empty());
        let _ = std::fs::remove_file(&file);
    }
}
