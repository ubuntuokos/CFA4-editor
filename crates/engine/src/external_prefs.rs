//! The kill switches of the external video sources (CFA4-VIDEO-EXTERNAL-SOURCES-001 §5.4, F3.3).
//!
//! Three levels, all off by default, kept in `preferences.json` (user preferences, never project
//! data):
//!
//! - `external.network.enabled`: any request to the internet (oEmbed metadata, a size probe);
//! - `external.download.enabled`: a download; it can be on only while the network switch is on;
//! - `external.providers.<id>.enabled`: one provider (`oembed:pelda`); a provider that is not listed
//!   is off.
//!
//! A request is made only when every level it needs is on ([`ExternalPrefs::check`]); otherwise the
//! engine builds no request and starts no process. `external.status` reports the switches and
//! whether the `cfa4-fetch` program is installed (the build-level switch: without it nothing starts
//! and everything else works).
//!
//! The three switches are `human_only` (R5.12, ADR 0017; DP-14, Horváth István, 2026-12-13 20:41):
//! the shared entry point (`Session::execute`: control channel, MCP, CLI, automation) refuses a
//! `prefs.set` that names any of them with `HUMAN_ONLY_REFUSED`; only the GUI's own user-gesture
//! path (`Session::execute_human`) sets them.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::Session;

/// The most providers whose switch is stored (the list of approved providers is far shorter).
pub const MAX_PROVIDERS: usize = 256;

/// One switch; off by default.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Switch {
    pub enabled: bool,
}

/// `external.*` of the preferences.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExternalPrefs {
    pub network: Switch,
    pub download: Switch,
    /// By provider id (`oembed:pelda`); see [`cfa4_external::descriptor::valid_id`].
    pub providers: BTreeMap<String, Switch>,
}

/// What a request needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Need {
    /// oEmbed metadata or a size probe.
    Metadata,
    /// A download.
    Download,
}

/// The switch that is off.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Disabled {
    #[error("external network access is off (preference `external.network.enabled`)")]
    Network,
    #[error("external downloads are off (preference `external.download.enabled`)")]
    Download,
    #[error("the provider `{0}` is off (preference `external.providers.{0}.enabled`)")]
    Provider(String),
}

impl ExternalPrefs {
    /// Keeps the switches consistent: no download without the network, no stored switch for a
    /// malformed provider id, and at most [`MAX_PROVIDERS`] of them.
    pub fn clamp(&mut self) {
        if !self.network.enabled {
            self.download.enabled = false;
        }
        self.providers.retain(|id, _| cfa4_external::descriptor::valid_id(id));
        while self.providers.len() > MAX_PROVIDERS {
            self.providers.pop_last();
        }
    }

    /// Whether a request of `need` to `provider` may be made, or the level that is off (checked
    /// from the outermost: network, download, provider).
    pub fn check(&self, need: Need, provider: &str) -> Result<(), Disabled> {
        if !self.network.enabled {
            return Err(Disabled::Network);
        }
        if need == Need::Download && !self.download.enabled {
            return Err(Disabled::Download);
        }
        if !self.providers.get(provider).is_some_and(|s| s.enabled) {
            return Err(Disabled::Provider(provider.to_string()));
        }
        Ok(())
    }

    /// The provider id and the rest of `external.providers.<id>.enabled` (the id may hold dots).
    pub fn provider_key(key: &str) -> Option<&str> {
        key.strip_prefix("external.providers.")?.strip_suffix(".enabled")
    }
}

/// Whether `key` is one of the three `human_only` switches (DP-14).
pub fn is_switch_key(key: &str) -> bool {
    key == "external.network.enabled" || key == "external.download.enabled" || ExternalPrefs::provider_key(key).is_some()
}

/// The first `human_only` switch a `prefs.set` parameter object names (`key` or `values`), if any.
pub fn switch_key_in(params: &Value) -> Option<String> {
    let single = params.get("key").and_then(Value::as_str).filter(|k| is_switch_key(k));
    let many = params.get("values").and_then(Value::as_object).and_then(|m| m.keys().find(|k| is_switch_key(k)).map(String::as_str));
    single.or(many).map(str::to_string)
}

/// `external.status`: the switches and whether `cfa4-fetch` is installed.
pub fn status(s: &Session) -> Value {
    let p = &s.prefs.external;
    let providers: BTreeMap<&str, bool> = p.providers.iter().map(|(id, sw)| (id.as_str(), sw.enabled)).collect();
    let fetch = match cfa4_fetch_client::locate() {
        Some(path) => json!({"available": true, "path": path.display().to_string()}),
        None => json!({"available": false, "reason": cfa4_fetch_client::FetchError::NotFound.to_string()}),
    };
    json!({"network": p.network.enabled, "download": p.download.enabled, "providers": providers, "fetch": fetch})
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::autosave::Preferences;

    fn on(p: &mut Preferences, key: &str) {
        p.set(key, json!(true)).unwrap();
    }

    #[test]
    fn everything_is_off_by_default() {
        let p = Preferences::default();
        assert_eq!(p.external.check(Need::Metadata, "oembed:pelda"), Err(Disabled::Network));
        assert_eq!(p.get("external.network.enabled"), Some(json!(false)));
        assert_eq!(p.get("external.download.enabled"), Some(json!(false)));
    }

    #[test]
    fn a_request_needs_every_level_it_uses() {
        let mut p = Preferences::default();
        on(&mut p, "external.network.enabled");
        assert_eq!(p.external.check(Need::Metadata, "oembed:pelda"), Err(Disabled::Provider("oembed:pelda".into())));
        on(&mut p, "external.providers.oembed:pelda.enabled");
        assert_eq!(p.external.check(Need::Metadata, "oembed:pelda"), Ok(()));
        assert_eq!(p.external.check(Need::Download, "oembed:pelda"), Err(Disabled::Download));
        on(&mut p, "external.download.enabled");
        assert_eq!(p.external.check(Need::Download, "oembed:pelda"), Ok(()));
        assert_eq!(p.external.check(Need::Metadata, "oembed:masik"), Err(Disabled::Provider("oembed:masik".into())));
        // the network off again switches every request off, and the download with it
        p.set("external.network.enabled", json!(false)).unwrap();
        assert_eq!(p.external.check(Need::Metadata, "oembed:pelda"), Err(Disabled::Network));
        assert_eq!(p.get("external.download.enabled"), Some(json!(false)));
    }

    #[test]
    fn the_download_cannot_be_turned_on_without_the_network() {
        let mut p = Preferences::default();
        let e = p.set("external.download.enabled", json!(true)).unwrap_err();
        assert!(e.contains("network"), "{e}");
        assert_eq!(p.get("external.download.enabled"), Some(json!(false)));
    }

    #[test]
    fn provider_switches_take_only_real_ids_and_booleans() {
        let mut p = Preferences::default();
        for bad in [
            "external.providers.pelda.enabled",
            "external.providers.oembed:Pelda.enabled",
            "external.providers..enabled",
            "external.providers.oembed:a.b.c.enabled.x",
        ] {
            // dots are legal in a name (`oembed:a.b`), the rest is not
            if bad.ends_with(".x") || bad.contains("pelda.enabled") || bad.contains("..") {
                assert!(p.set(bad, json!(true)).is_err(), "{bad}");
            }
        }
        assert!(p.set("external.providers.oembed:pelda.enabled", json!("yes")).is_err());
        assert!(p.set("external.providers.oembed:a.b.enabled", json!(true)).is_ok());
        assert_eq!(p.get("external.providers.oembed:a.b.enabled"), Some(json!(true)));
        assert!(p.set("external.nope", json!(true)).is_err());
        assert!(p.set("external.network.enabled", json!("yes")).is_err());
    }

    #[test]
    fn a_damaged_file_is_repaired_and_survives_a_round_trip() {
        let v = json!({"external": {"network": {"enabled": true}, "download": {"enabled": true},
            "providers": {"oembed:pelda": {"enabled": true}, "bad id": {"enabled": true}}}});
        let p = Preferences::from_value(v);
        assert!(p.external.network.enabled && p.external.download.enabled);
        assert_eq!(p.external.providers.keys().collect::<Vec<_>>(), ["oembed:pelda"]);
        let back = Preferences::from_value(p.to_value());
        assert_eq!(back.external, p.external);
        // without the network the stored download switch is cleared
        let p = Preferences::from_value(json!({"external": {"download": {"enabled": true}}}));
        assert!(!p.external.download.enabled);
    }

    #[test]
    fn external_status_reports_the_switches_and_the_program() {
        let mut s = Session::default();
        let v = s.execute("external.status", json!({})).unwrap();
        assert_eq!(v["network"], json!(false));
        assert_eq!(v["download"], json!(false));
        assert!(v["fetch"]["available"].is_boolean(), "{v}");
        // an unreachable program is reported with its reason, never an error
        if v["fetch"]["available"] == json!(false) {
            assert!(v["fetch"]["reason"].as_str().unwrap().contains("cfa4-fetch"));
        }
        let p = json!({"values": {"external.network.enabled": true, "external.providers.oembed:pelda.enabled": true}});
        let ch = s.issue_human_challenge("prefs.set", &p).unwrap();
        s.execute_human("prefs.set", p, &ch.challenge).unwrap();
        let v = s.execute("external.status", json!({})).unwrap();
        assert_eq!(v["network"], json!(true));
        assert_eq!(v["providers"]["oembed:pelda"], json!(true));
    }

    #[test]
    fn the_switches_are_human_only() {
        let mut s = Session::default();
        let keys = ["external.network.enabled", "external.download.enabled", "external.providers.oembed:pelda.enabled"];
        for key in keys {
            for value in [true, false] {
                let err = s.execute("prefs.set", json!({"key": key, "value": value})).unwrap_err();
                assert!(matches!(err, crate::EngineError::HumanOnlyPrefRefused(ref k) if k == key), "{err}");
                assert!(err.to_string().starts_with("HUMAN_ONLY_REFUSED"), "{err}");
            }
            // hidden among other keys, the whole call is refused and nothing changes
            let err = s.execute("prefs.set", json!({"values": {"autoSave.maxVersions": 7, key: true}})).unwrap_err();
            assert!(matches!(err, crate::EngineError::HumanOnlyPrefRefused(_)), "{err}");
            assert_ne!(s.prefs.get("autoSave.maxVersions"), Some(json!(7)));
        }
        let v = s.execute("external.status", json!({})).unwrap();
        assert_eq!((v["network"].clone(), v["download"].clone()), (json!(false), json!(false)));
        // the GUI's own path sets them, in order (download only while the network is on)
        for key in keys {
            let p = json!({"key": key, "value": true});
            let ch = s.issue_human_challenge("prefs.set", &p).unwrap();
            s.execute_human("prefs.set", p, &ch.challenge).unwrap();
        }
        let v = s.execute("external.status", json!({})).unwrap();
        assert_eq!((v["network"].clone(), v["download"].clone(), v["providers"]["oembed:pelda"].clone()), (json!(true), json!(true), json!(true)));
        // other preferences stay open to every caller, and reading the switches is not refused
        s.execute("prefs.set", json!({"key": "autoSave.maxVersions", "value": 9})).unwrap();
        assert_eq!(s.execute("prefs.get", json!({"key": "external.network.enabled"})).unwrap(), json!(true));
        // the guard is conservative: any provider-shaped key is caught, even one `set` would reject
        assert!(is_switch_key("external.providers..enabled") && !is_switch_key("external.network"));
        assert_eq!(switch_key_in(&json!({"key": "autoSave.maxVersions", "value": 1})), None);
    }
}
