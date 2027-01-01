//! F-OSC-4 (CFA4-CONTROL-SURFACE-001 F1b–F2 plan 1.1, D-5): the permission to receive OSC from the
//! local network.
//!
//! The OSC source listens on `127.0.0.1` only. Opening it to the LAN is a human decision (R5.12), so
//! `surface.osc.lan.set` is `human_only`: only the GUI's own gesture path runs it; the control channel,
//! MCP and CLI refuse it. The permission and the list of allowed senders live in
//! `<data dir>/Control Surfaces/osc-lan.json`, never in a project file and never in the preferences the
//! automation can write, so a project or a script cannot widen it. An empty list means no sender is allowed.
use std::net::IpAddr;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad};
use crate::{EngineError, Result, Session};

const FILE: &str = "osc-lan.json";
/// The most senders that can be allowed.
pub const MAX_SENDERS: usize = 16;

/// The stored permission.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct OscLan {
    pub enabled: bool,
    /// The senders that may reach the socket, as IP addresses in text form.
    pub allow: Vec<String>,
}

impl OscLan {
    /// The allowed senders, or `None` while the LAN is closed or no sender is allowed.
    #[must_use]
    pub fn senders(&self) -> Option<Vec<IpAddr>> {
        if !self.enabled {
            return None;
        }
        let list: Vec<IpAddr> = self.allow.iter().filter_map(|s| s.parse().ok()).filter(|ip| usable(*ip)).collect();
        (!list.is_empty()).then_some(list)
    }
}

/// A sender address that makes sense: not the unspecified address, not a multicast one.
fn usable(ip: IpAddr) -> bool {
    !ip.is_unspecified() && !ip.is_multicast()
}

fn path_of(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

/// The permission stored in `dir` (closed when the file is missing or unreadable).
#[must_use]
pub fn load(dir: &Path) -> OscLan {
    std::fs::read(path_of(dir)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The permission of the data folder `data_dir` (the folder holding `preferences.json`).
#[must_use]
pub fn load_for(data_dir: &Path) -> OscLan {
    load(&crate::surface_profile::dir_for(data_dir))
}

fn save(dir: &Path, c: &OscLan) -> std::result::Result<(), String> {
    let _ = std::fs::create_dir_all(dir);
    let bytes = serde_json::to_vec_pretty(c).map_err(|e| e.to_string())?;
    cfa4_format::atomic_write(&path_of(dir), &bytes).map_err(|e| e.to_string())
}

/// Check and normalise a permission before it is stored.
pub fn validate(c: &OscLan) -> std::result::Result<OscLan, String> {
    if c.allow.len() > MAX_SENDERS {
        return Err(format!("at most {MAX_SENDERS} senders can be allowed"));
    }
    let mut allow: Vec<String> = Vec::new();
    for s in &c.allow {
        let ip: IpAddr = s.trim().parse().map_err(|_| format!("`{s}` is not an IP address"))?;
        if !usable(ip) {
            return Err(format!("`{s}` cannot be an allowed sender"));
        }
        let t = ip.to_string();
        if !allow.contains(&t) {
            allow.push(t);
        }
    }
    if c.enabled && allow.is_empty() {
        return Err("allow at least one sender before opening the network".into());
    }
    Ok(OscLan { enabled: c.enabled, allow })
}

fn dir_of(s: &Session) -> Option<PathBuf> {
    s.prefs_path.as_ref().and_then(|p| p.parent()).map(crate::surface_profile::dir_for)
}

fn view(c: &OscLan) -> Value {
    json!({"enabled": c.enabled, "allow": c.allow, "maxSenders": MAX_SENDERS})
}

fn get(s: &mut Session, _: &Value) -> Result<Value> {
    Ok(view(&dir_of(s).map(|d| load(&d)).unwrap_or_default()))
}

/// `human_only` (R5.12, ADR 0026): opening the OSC socket to the network is a human decision.
fn set(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "surface.osc.lan.set";
    let c: OscLan = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, format!("expected {{enabled, allow}}: {e}")))?;
    let c = validate(&c).map_err(|e| bad(cmd, e))?;
    let dir = dir_of(s).ok_or_else(|| bad(cmd, "there is no data folder to keep it in"))?;
    save(&dir, &c).map_err(|e| EngineError::Other(format!("saving the OSC network permission: {e}")))?;
    Ok(view(&c))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run, journal| CommandSpec {
        id,
        label,
        menu: &[],
        shortcut: None,
        params,
        enabled: always,
        run,
        journal,
        named: crate::commands::NamedKeys::NONE,
    };
    vec![
        spec("surface.osc.lan.get", "OSC Network Permission", "{}", get, false),
        spec("surface.osc.lan.set", "Set OSC Network Permission", r#"{"enabled":bool,"allow":[ip]}"#, set, false),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lan(enabled: bool, allow: &[&str]) -> OscLan {
        OscLan { enabled, allow: allow.iter().map(|s| (*s).to_string()).collect() }
    }

    #[test]
    fn it_is_closed_by_default_and_needs_a_sender_to_open() {
        assert_eq!(OscLan::default().senders(), None);
        assert!(validate(&lan(true, &[])).is_err());
        assert_eq!(validate(&lan(false, &[])).unwrap(), lan(false, &[]));
        assert_eq!(lan(true, &["192.168.1.20"]).senders(), Some(vec!["192.168.1.20".parse().unwrap()]));
        assert_eq!(lan(false, &["192.168.1.20"]).senders(), None);
    }

    #[test]
    fn bad_addresses_and_too_many_senders_are_refused() {
        assert!(validate(&lan(true, &["nope"])).is_err());
        assert!(validate(&lan(true, &["0.0.0.0"])).is_err());
        assert!(validate(&lan(true, &["224.0.0.1"])).is_err());
        let many: Vec<String> = (0..=MAX_SENDERS).map(|i| format!("10.0.0.{}", i + 1)).collect();
        assert!(validate(&OscLan { enabled: true, allow: many }).is_err());
        assert_eq!(validate(&lan(true, &["10.0.0.5", " 10.0.0.5 ", "::1"])).unwrap().allow, ["10.0.0.5", "::1"]);
    }

    #[test]
    fn a_damaged_file_or_an_unusable_entry_keeps_the_network_closed() {
        let dir = std::env::temp_dir().join(format!("cfa4-osc-lan-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        std::fs::write(path_of(&dir), b"{not json").unwrap();
        assert_eq!(load(&dir), OscLan::default());
        std::fs::write(path_of(&dir), br#"{"enabled":true,"allow":["x","0.0.0.0"]}"#).unwrap();
        assert_eq!(load(&dir).senders(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_the_gesture_path_sets_it_and_it_survives_a_new_session() {
        let dir = std::env::temp_dir().join(format!("cfa4-osc-lan-s-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let mut s = crate::Session { prefs_path: Some(dir.join("preferences.json")), ..Default::default() };
        let set = json!({"enabled": true, "allow": ["192.168.1.20"]});
        let refused = s.execute("surface.osc.lan.set", set.clone()).unwrap_err().to_string();
        assert!(refused.contains("HUMAN_ONLY_REFUSED") || refused.to_lowercase().contains("human"), "{refused}");
        assert_eq!(s.execute("surface.osc.lan.get", json!({})).unwrap()["enabled"], false);
        assert!(s.execute_human("surface.osc.lan.set", json!({"enabled": true, "allow": []})).is_err());
        assert_eq!(s.execute_human("surface.osc.lan.set", set).unwrap()["allow"], json!(["192.168.1.20"]));
        assert_eq!(load_for(&dir).senders(), Some(vec!["192.168.1.20".parse().unwrap()]));
        let mut s2 = crate::Session { prefs_path: Some(dir.join("preferences.json")), ..Default::default() };
        assert_eq!(s2.execute("surface.osc.lan.get", json!({})).unwrap()["enabled"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
