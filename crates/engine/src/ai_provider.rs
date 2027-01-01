//! `ai.provider.*` commands (CFA4-AG-UI-INTEGRATION-001 F5): the user's local AI servers.
//!
//! The endpoint list is kept in `preferences.json` (`aiProviders.endpoints`, never project data);
//! only these commands write it. What a model can do is asked when it is needed and not stored
//! (owner decision, 2026-12-30). The engine opens no connection itself: every question goes to a
//! short-lived, confined `cfa4-provider-host` (next to this program, or `CFA4_PROVIDER_HOST`),
//! which connects to loopback only. Nothing of the project is sent.
//!
//! An endpoint is added as "undeclared". That the server runs its models on this computer is a
//! person's statement (`ai.provider.declareLocal`, `human_only`): CFA4 cannot check it, and only
//! such an endpoint may later receive the user's text.

use std::path::PathBuf;

use cfa4_provider::{Declaration, Endpoint, EndpointSet, LocalAddress};
use cfa4_provider_host::{HostConfig, HostProcess, ProviderHost};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bool_p, str_p};
use crate::{EngineError, Result, Session};

/// `aiProviders.*` of the preferences.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiProviderPrefs {
    /// [`Endpoint`] records. Kept as JSON values so that one damaged entry drops itself and not
    /// the whole preferences file.
    pub endpoints: Vec<Value>,
}

impl AiProviderPrefs {
    /// The valid endpoints.
    pub fn set_of(&self) -> EndpointSet {
        let mut set = EndpointSet::default();
        for endpoint in self.endpoints.iter().filter_map(|v| serde_json::from_value::<Endpoint>(v.clone()).ok()) {
            // an invalid or duplicate entry is left out
            let _ = set.add(endpoint);
        }
        set
    }

    /// Drops entries that are not valid endpoints.
    pub fn clamp(&mut self) {
        self.store(self.set_of().all());
    }

    fn store(&mut self, endpoints: &[Endpoint]) {
        self.endpoints = endpoints.iter().filter_map(|e| serde_json::to_value(e).ok()).collect();
    }
}

fn bad(cmd: &str, msg: impl std::fmt::Display) -> EngineError {
    EngineError::BadParams { cmd: cmd.to_owned(), msg: msg.to_string() }
}

/// A failure with a stable code for the GUI: `AI_PROVIDER_<KIND>: <English text>`.
fn coded(kind: &str, message: impl std::fmt::Display) -> EngineError {
    EngineError::Other(format!("AI_PROVIDER_{kind}: {message}"))
}

fn endpoint_json(e: &Endpoint) -> Value {
    json!({"id": e.id, "name": e.display_name, "address": format!("http://{}", e.address), "runsHere": e.declaration == Declaration::LocalServer})
}

fn list(s: &mut Session) -> Value {
    let set = s.prefs.ai_providers.set_of();
    json!({"endpoints": set.all().iter().map(endpoint_json).collect::<Vec<_>>(), "hostInstalled": host_binary().is_some()})
}

fn save(s: &mut Session, endpoints: &[Endpoint]) -> Result<()> {
    let mut next = s.prefs.clone();
    next.ai_providers.store(endpoints);
    s.set_prefs(next).map_err(|e| EngineError::Other(format!("saving preferences: {e}")))
}

/// The first free id of the form `server`, `server-2`…
fn free_id(set: &EndpointSet) -> String {
    let taken = |id: &str| set.all().iter().any(|e| e.id == id);
    if !taken("server") {
        return "server".to_owned();
    }
    (2..).map(|n| format!("server-{n}")).find(|id| !taken(id)).unwrap_or_default()
}

fn add(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ai.provider.add";
    let name = str_p(p, "name").ok_or_else(|| bad(cmd, "need `name`"))?.trim();
    let url = str_p(p, "url").ok_or_else(|| bad(cmd, "need `url`"))?.trim();
    let mut set = s.prefs.ai_providers.set_of();
    let id = str_p(p, "id").map_or_else(|| free_id(&set), str::to_owned);
    let address = LocalAddress::parse(url).map_err(|e| coded("ADDRESS", e))?;
    let endpoint = Endpoint { id, display_name: name.to_owned(), address, declaration: Declaration::Undeclared };
    set.add(endpoint.clone()).map_err(|e| coded("INVALID", e))?;
    save(s, set.all())?;
    Ok(endpoint_json(&endpoint))
}

fn id_of<'a>(p: &'a Value, cmd: &str) -> Result<&'a str> {
    str_p(p, "id").ok_or_else(|| bad(cmd, "need `id`"))
}

fn declare_local(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ai.provider.declareLocal";
    let id = id_of(p, cmd)?;
    let runs_here = bool_p(p, "runsHere").ok_or_else(|| bad(cmd, "need `runsHere`"))?;
    let mut endpoints = s.prefs.ai_providers.set_of().all().to_vec();
    let endpoint = endpoints.iter_mut().find(|e| e.id == id).ok_or_else(|| coded("UNKNOWN", format!("unknown endpoint `{id}`")))?;
    endpoint.declaration = if runs_here { Declaration::LocalServer } else { Declaration::Undeclared };
    let answer = endpoint_json(endpoint);
    save(s, &endpoints)?;
    Ok(answer)
}

fn remove(s: &mut Session, p: &Value) -> Result<Value> {
    let id = id_of(p, "ai.provider.remove")?;
    let mut endpoints = s.prefs.ai_providers.set_of().all().to_vec();
    let before = endpoints.len();
    endpoints.retain(|e| e.id != id);
    if endpoints.len() == before {
        return Err(coded("UNKNOWN", format!("unknown endpoint `{id}`")));
    }
    save(s, &endpoints)?;
    Ok(list(s))
}

fn host_binary() -> Option<PathBuf> {
    std::env::var_os("CFA4_PROVIDER_HOST")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok()?.parent().map(|d| d.join("cfa4-provider-host")))
        .filter(|p| p.is_absolute() && p.is_file())
}

/// Starts the host for one question; it is stopped when the answer is dropped.
fn start_host(s: &Session) -> Result<(HostProcess, ProviderHost)> {
    let binary = host_binary().ok_or_else(|| coded("NOT_INSTALLED", "cfa4-provider-host is not installed"))?;
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).unwrap_or_else(std::env::temp_dir);
    let config = HostConfig { endpoints: s.prefs.ai_providers.set_of(), ..HostConfig::default() };
    let process = HostProcess::spawn(&binary, &config, &runtime).map_err(|e| coded("HOST", e))?;
    let client = ProviderHost::new(process.socket());
    Ok((process, client))
}

fn discover(s: &mut Session, _: &Value) -> Result<Value> {
    let (_process, host) = start_host(s)?;
    let known = s.prefs.ai_providers.set_of();
    let servers: Vec<Value> = host
        .discover()
        .map_err(|e| coded("HOST", e))?
        .into_iter()
        .map(|d| {
            json!({
                "url": format!("http://{}", d.address),
                "usualName": d.usual_name,
                "health": d.health,
                "models": d.models,
                "added": known.all().iter().any(|e| e.address == d.address),
            })
        })
        .collect();
    Ok(json!({ "servers": servers }))
}

fn status(s: &mut Session, p: &Value) -> Result<Value> {
    let id = id_of(p, "ai.provider.status")?;
    if s.prefs.ai_providers.set_of().get(id).is_err() {
        return Err(coded("UNKNOWN", format!("unknown endpoint `{id}`")));
    }
    let (_process, host) = start_host(s)?;
    let health = host.health(id).map_err(|e| coded("HOST", e))?;
    let models = if health == cfa4_provider_host::Health::Reachable { host.models(id).map_err(|e| coded("SERVER", e))? } else { Vec::new() };
    let models: Vec<Value> = models.into_iter().map(|m| json!({"id": m.id, "class": m.class, "capabilities": m.capabilities})).collect();
    Ok(json!({"health": health, "models": models}))
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    let spec = |id, label, params, journal, run| CommandSpec {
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
        spec("ai.provider.list", "Local AI Servers", "{}", false, |s: &mut Session, _: &Value| Ok(list(s))),
        spec("ai.provider.add", "Add Local AI Server", r#"{"name":str,"url":str,"id":str?}"#, true, add),
        spec("ai.provider.declareLocal", "Declare AI Server as Running on This Computer", r#"{"id":str,"runsHere":bool}"#, true, declare_local),
        spec("ai.provider.remove", "Remove Local AI Server", r#"{"id":str}"#, true, remove),
        spec("ai.provider.discover", "Search for Local AI Servers", "{}", false, discover),
        spec("ai.provider.status", "Local AI Server Status", r#"{"id":str}"#, false, status),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session() -> Session {
        Session::default()
    }

    #[test]
    fn a_server_is_added_undeclared_and_only_the_gui_declares_it_local() {
        let mut s = session();
        let added = s.execute("ai.provider.add", json!({"name": "Ollama", "url": "http://127.0.0.1:11434"})).unwrap();
        assert_eq!(added["id"], "server");
        assert_eq!(added["runsHere"], false);
        let refused = s.execute("ai.provider.declareLocal", json!({"id": "server", "runsHere": true})).unwrap_err();
        assert!(matches!(refused, EngineError::HumanOnlyRefused(_)), "{refused}");
        let declared = s.execute_human("ai.provider.declareLocal", json!({"id": "server", "runsHere": true})).unwrap();
        assert_eq!(declared["runsHere"], true);
        let second = s.execute("ai.provider.add", json!({"name": "LM Studio", "url": "http://localhost:1234/v1"})).unwrap();
        assert_eq!(second["id"], "server-2");
        let listed = s.execute("ai.provider.remove", json!({"id": "server"})).unwrap();
        assert_eq!(listed["endpoints"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn an_address_outside_this_computer_is_refused() {
        let mut s = session();
        for url in ["http://192.168.1.2:11434", "https://api.example.com/v1", "http://example.com:80", "http://127.0.0.1"] {
            let err = s.execute("ai.provider.add", json!({"name": "x", "url": url})).unwrap_err().to_string();
            assert!(err.contains("AI_PROVIDER_ADDRESS"), "{url}: {err}");
        }
    }

    #[test]
    fn the_list_is_not_writable_as_a_preference_and_a_damaged_entry_drops_only_itself() {
        let mut s = session();
        let forged = json!([{"id": "a", "display_name": "a", "address": {"host": "v4", "port": 1}, "declaration": "local_server"}]);
        assert!(s.execute("prefs.set", json!({"key": "aiProviders.endpoints", "value": forged})).is_err());
        assert!(s.execute("prefs.set", json!({"key": "aiProviders", "value": {}})).is_err());
        let mut prefs = AiProviderPrefs { endpoints: vec![json!({"id": "bad"}), forged[0].clone()] };
        prefs.clamp();
        assert_eq!(prefs.endpoints.len(), 1);
    }

    #[test]
    fn an_unknown_server_is_a_coded_error() {
        let mut s = session();
        for cmd in ["ai.provider.remove", "ai.provider.status"] {
            let err = s.execute(cmd, json!({"id": "nope"})).unwrap_err().to_string();
            assert!(err.contains("AI_PROVIDER_UNKNOWN"), "{cmd}: {err}");
        }
    }
}
