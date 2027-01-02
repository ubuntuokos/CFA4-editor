//! `ai.provider.*` commands (CFA4-AG-UI-INTEGRATION-001 F5, F6; ADR 0027): the user's AI servers
//! and providers.
//!
//! The endpoint list is kept in `preferences.json` (`aiProviders.endpoints`, never project data);
//! only these commands write it. What a model can do is asked when it is needed and not stored
//! (owner decision, 2026-12-30). The engine opens no connection itself: every question goes to a
//! short-lived, confined `cfa4-provider-host` (next to this program, or `CFA4_PROVIDER_HOST`),
//! which connects to loopback only until the user allows leaving the computer
//! (`ai.provider.allowExternal`, `human_only`). Nothing of the project is sent by these commands.
//!
//! An endpoint is added as "undeclared". That the server runs its models on this computer is a
//! person's statement (`ai.provider.declareLocal`, `human_only`): CFA4 cannot check it. Any other
//! destination gets text only with the user's consent for this project, endpoint, address and kind
//! of data (`ai.provider.consent.grant`, `human_only`). Keys are in the secret broker only.

use std::path::PathBuf;

use cfa4_approval::{Actor, ApprovalStatus};
use cfa4_provider::{Address, Consent, ConsentSet, DataClass, Declaration, Endpoint, EndpointSet, FallbackChain, MAX_ENDPOINTS, ProjectId};
use cfa4_provider_host::{HostConfig, HostProcess, ProviderHost};
use cfa4_secret_broker::SecretKey;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::commands::{CommandSpec, always, bool_p, str_p};
use crate::{EngineError, Result, Session};

/// `aiProviders.*` of the preferences.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiProviderPrefs {
    /// [`Endpoint`] records. Kept as JSON values so that one damaged entry drops itself and not
    /// the whole preferences file.
    pub endpoints: Vec<Value>,
    /// The provider host may leave the computer (off by default).
    pub allow_external: bool,
    /// The user's fallback order (off by default).
    pub fallback: FallbackChain,
}

/// The durable consents (PostgreSQL `ai` schema); given by the program that has the database
/// ([`Session::provider_records`]). Without it nothing can be consented to.
pub trait ProviderRecords: Send + Sync {
    /// Keeps a consent; false when it is already in force.
    fn grant(&self, consent: &Consent, granted_by: &str) -> std::result::Result<bool, String>;
    /// Withdraws one; true when it was in force.
    fn revoke(&self, consent: &Consent) -> std::result::Result<bool, String>;
    /// The consents in force of one project.
    fn consents(&self, project: &ProjectId) -> std::result::Result<Vec<Consent>, String>;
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
        self.fallback.order.truncate(MAX_ENDPOINTS);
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
    let https = matches!(e.address, Address::Https(_));
    let destination = e.address.to_string();
    json!({
        "id": e.id,
        "name": e.display_name,
        "address": if https { destination.clone() } else { format!("http://{destination}") },
        "runsHere": e.declaration == Declaration::LocalServer,
        "overInternet": https,
        "needsKey": e.needs_key,
        // the name under which the secret broker keeps this endpoint's key for this address
        "keyName": SecretKey::for_ai_provider(&e.id, &destination).ok().filter(|_| e.needs_key).map(|k| k.as_str().to_owned()),
    })
}

fn list(s: &mut Session) -> Value {
    let set = s.prefs.ai_providers.set_of();
    json!({
        "endpoints": set.all().iter().map(endpoint_json).collect::<Vec<_>>(),
        "hostInstalled": host_binary().is_some(),
        "allowExternal": s.prefs.ai_providers.allow_external,
        "fallback": s.prefs.ai_providers.fallback,
    })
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
    let address = Address::parse(url).map_err(|e| coded("ADDRESS", e))?;
    let needs_key = bool_p(p, "needsKey").unwrap_or(false);
    let endpoint = Endpoint { id, display_name: name.to_owned(), address, declaration: Declaration::Undeclared, needs_key };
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
    if runs_here && matches!(endpoint.address, Address::Https(_)) {
        return Err(coded("ADDRESS", "a server reached over the internet does not run on this computer"));
    }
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
    let prefs = &s.prefs.ai_providers;
    let config = HostConfig { endpoints: prefs.set_of(), external: prefs.allow_external, ..HostConfig::default() };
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
                "added": known.all().iter().any(|e| e.address == Address::Local(d.address)),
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

fn allow_external(s: &mut Session, p: &Value) -> Result<Value> {
    let allow = bool_p(p, "allow").ok_or_else(|| bad("ai.provider.allowExternal", "need `allow`"))?;
    let mut next = s.prefs.clone();
    next.ai_providers.allow_external = allow;
    s.set_prefs(next).map_err(|e| EngineError::Other(format!("saving preferences: {e}")))?;
    Ok(list(s))
}

fn set_fallback(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ai.provider.fallback";
    let chain: FallbackChain = serde_json::from_value(p.clone()).map_err(|e| bad(cmd, e))?;
    let set = s.prefs.ai_providers.set_of();
    if chain.order.len() > MAX_ENDPOINTS {
        return Err(coded("INVALID", "the fallback order is too long"));
    }
    for candidate in &chain.order {
        set.get(&candidate.endpoint).map_err(|_| coded("UNKNOWN", format!("unknown endpoint `{}`", candidate.endpoint)))?;
    }
    let mut next = s.prefs.clone();
    next.ai_providers.fallback = chain;
    s.set_prefs(next).map_err(|e| EngineError::Other(format!("saving preferences: {e}")))?;
    Ok(list(s))
}

fn records(s: &Session) -> Result<std::sync::Arc<dyn ProviderRecords>> {
    s.provider_records.clone().ok_or_else(|| coded("NO_STORE", "consents are kept in the CFA4 database, which is not available"))
}

fn project_of(s: &Session) -> Result<ProjectId> {
    ProjectId::parse(&s.project.project_uuid).map_err(|_| coded("NO_PROJECT", "the project has no identifier yet"))
}

/// The consent the parameters name, for the open project and the endpoint's present address.
fn consent_of(s: &Session, p: &Value, cmd: &str) -> Result<Consent> {
    let id = id_of(p, cmd)?;
    let data = match str_p(p, "data") {
        Some("userText") => DataClass::UserText,
        Some("projectText") => DataClass::ProjectText,
        _ => return Err(bad(cmd, "`data` is `userText` or `projectText`")),
    };
    let set = s.prefs.ai_providers.set_of();
    let endpoint = set.get(id).map_err(|_| coded("UNKNOWN", format!("unknown endpoint `{id}`")))?;
    Ok(Consent { project: project_of(s)?, endpoint: endpoint.id.clone(), destination: endpoint.address.to_string(), data })
}

/// Writes the person's decision into the session's approval ledger: a grant is an approved version,
/// a withdrawal quarantines it. The durable record is the database's.
fn to_ledger(s: &Session, consent: &Consent, granted: bool) -> Result<()> {
    let bytes = serde_json::to_vec(consent).map_err(|e| coded("LEDGER", e))?;
    let hash: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    let artifact = format!("ai-consent/{}", hash.get(..32).unwrap_or_default());
    let mut ledger = s.approvals.lock().unwrap_or_else(|e| e.into_inner());
    let last = (1..=u32::MAX).take_while(|v| ledger.status(&artifact, *v).is_some()).last();
    let user = || Actor::User("user".into());
    let err = |e: cfa4_approval::ApprovalError| coded("LEDGER", e);
    if granted {
        let version = last.map_or(1, |v| v.saturating_add(1));
        ledger.register(&artifact, version, &hash).map_err(err)?;
        for (to, note) in [(ApprovalStatus::PendingReview, "asked"), (ApprovalStatus::Approved, "data may be sent")] {
            ledger.transition(&artifact, version, to, user(), false, false, note).map_err(err)?;
        }
    } else if let Some(version) = last.filter(|v| ledger.status(&artifact, *v) == Some(ApprovalStatus::Approved)) {
        ledger.transition(&artifact, version, ApprovalStatus::Quarantined, user(), false, false, "consent withdrawn").map_err(err)?;
    }
    Ok(())
}

fn consent_list(s: &mut Session, _: &Value) -> Result<Value> {
    let rows = records(s)?.consents(&project_of(s)?).map_err(|e| coded("NO_STORE", e))?;
    let set = s.prefs.ai_providers.set_of();
    let consents: Vec<Value> = rows
        .iter()
        .map(|c| {
            json!({
                "id": c.endpoint,
                "destination": c.destination,
                "data": if c.data == DataClass::UserText { "userText" } else { "projectText" },
                // an endpoint that was pointed elsewhere or removed has no use for it
                "current": set.get(&c.endpoint).is_ok_and(|e| e.address.to_string() == c.destination),
            })
        })
        .collect();
    Ok(json!({ "consents": consents }))
}

fn grant(s: &mut Session, p: &Value) -> Result<Value> {
    let consent = consent_of(s, p, "ai.provider.consent.grant")?;
    // the policy's own rules (bad names, classes nobody can consent to)
    ConsentSet::default().grant(consent.clone()).map_err(|e| coded("INVALID", e))?;
    let records = records(s)?;
    to_ledger(s, &consent, true)?;
    records.grant(&consent, "user").map_err(|e| coded("NO_STORE", e))?;
    consent_list(s, &Value::Null)
}

fn revoke(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ai.provider.consent.revoke";
    let mut consent = consent_of(s, p, cmd)?;
    // an old consent names the address the endpoint had then
    if let Some(destination) = str_p(p, "destination") {
        consent.destination = destination.to_owned();
    }
    records(s)?.revoke(&consent).map_err(|e| coded("NO_STORE", e))?;
    to_ledger(s, &consent, false)?;
    consent_list(s, &Value::Null)
}

pub(crate) fn specs() -> Vec<CommandSpec> {
    let spec = |id, label, params, journal, run| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal };
    vec![
        spec("ai.provider.list", "Local AI Servers", "{}", false, |s: &mut Session, _: &Value| Ok(list(s))),
        spec("ai.provider.add", "Add Local AI Server", r#"{"name":str,"url":str,"id":str?,"needsKey":bool?}"#, true, add),
        spec("ai.provider.declareLocal", "Declare AI Server as Running on This Computer", r#"{"id":str,"runsHere":bool}"#, true, declare_local),
        spec("ai.provider.remove", "Remove Local AI Server", r#"{"id":str}"#, true, remove),
        spec("ai.provider.discover", "Search for Local AI Servers", "{}", false, discover),
        spec("ai.provider.status", "Local AI Server Status", r#"{"id":str}"#, false, status),
        spec("ai.provider.allowExternal", "Allow AI Providers Outside This Computer", r#"{"allow":bool}"#, true, allow_external),
        spec("ai.provider.fallback", "Set AI Fallback Order", r#"{"enabled":bool,"order":[{"endpoint":str,"model":str}]}"#, true, set_fallback),
        spec("ai.provider.consent.list", "AI Data Consents", "{}", false, consent_list),
        spec("ai.provider.consent.grant", "Allow Sending Data to an AI Provider", r#"{"id":str,"data":str}"#, true, grant),
        spec("ai.provider.consent.revoke", "Withdraw Consent for an AI Provider", r#"{"id":str,"data":str,"destination":str?}"#, true, revoke),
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
        for url in ["http://192.168.1.2:11434", "https://127.0.0.1/v1", "http://example.com:80", "http://127.0.0.1"] {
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
        let mut prefs = AiProviderPrefs { endpoints: vec![json!({"id": "bad"}), forged[0].clone()], ..Default::default() };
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

    #[derive(Default)]
    struct Memory(std::sync::Mutex<Vec<Consent>>);

    impl ProviderRecords for Memory {
        fn grant(&self, consent: &Consent, _: &str) -> std::result::Result<bool, String> {
            self.0.lock().unwrap().push(consent.clone());
            Ok(true)
        }

        fn revoke(&self, consent: &Consent) -> std::result::Result<bool, String> {
            let mut all = self.0.lock().unwrap();
            let before = all.len();
            all.retain(|c| c != consent);
            Ok(all.len() != before)
        }

        fn consents(&self, project: &ProjectId) -> std::result::Result<Vec<Consent>, String> {
            Ok(self.0.lock().unwrap().iter().filter(|c| c.project == *project).cloned().collect())
        }
    }

    #[test]
    fn only_the_user_allows_leaving_the_computer_and_gives_a_consent() {
        let mut s = session();
        s.provider_records = Some(std::sync::Arc::new(Memory::default()));
        s.execute("ai.provider.add", json!({"name": "Cloud", "url": "https://api.example.com/v1", "needsKey": true})).unwrap();
        for (cmd, params) in [
            ("ai.provider.allowExternal", json!({"allow": true})),
            ("ai.provider.consent.grant", json!({"id": "server", "data": "userText"})),
            ("ai.provider.consent.revoke", json!({"id": "server", "data": "userText"})),
        ] {
            let refused = s.execute(cmd, params).unwrap_err();
            assert!(matches!(refused, EngineError::HumanOnlyRefused(_)), "{cmd}: {refused}");
        }
        let listed = s.execute("ai.provider.list", json!({})).unwrap();
        assert_eq!(listed["allowExternal"], false);
        assert_eq!(listed["endpoints"][0]["overInternet"], true);
        assert!(listed["endpoints"][0]["keyName"].as_str().unwrap().starts_with("ai-provider/"));
        let err = s.execute_human("ai.provider.declareLocal", json!({"id": "server", "runsHere": true})).unwrap_err().to_string();
        assert!(err.contains("AI_PROVIDER_ADDRESS"), "{err}");

        assert!(s.execute_human("ai.provider.consent.grant", json!({"id": "server", "data": "media"})).is_err());
        let given = s.execute_human("ai.provider.consent.grant", json!({"id": "server", "data": "projectText"})).unwrap();
        assert_eq!(given["consents"][0]["destination"], "https://api.example.com:443/v1");
        assert_eq!(given["consents"][0]["current"], true);
        let none = s.execute_human("ai.provider.consent.revoke", json!({"id": "server", "data": "projectText"})).unwrap();
        assert_eq!(none["consents"], json!([]));
        s.execute_human("ai.provider.consent.grant", json!({"id": "server", "data": "projectText"})).unwrap();
        assert_eq!(s.approvals.lock().unwrap().log().len(), 5);
    }

    #[test]
    fn without_the_database_nothing_can_be_consented_to() {
        let mut s = session();
        s.execute("ai.provider.add", json!({"name": "Proxy", "url": "http://127.0.0.1:8082"})).unwrap();
        let err = s.execute_human("ai.provider.consent.grant", json!({"id": "server", "data": "userText"})).unwrap_err().to_string();
        assert!(err.contains("AI_PROVIDER_NO_STORE"), "{err}");
        let err = s.execute("ai.provider.fallback", json!({"enabled": true, "order": [{"endpoint": "nope", "model": "m"}]})).unwrap_err().to_string();
        assert!(err.contains("AI_PROVIDER_UNKNOWN"), "{err}");
    }
}
