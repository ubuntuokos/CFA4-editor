//! The `adapter.*` commands (CFA4-ADAPTER-REGISTRY-001 §6, AR-5).
//!
//! The Registry itself is in memory and works without a database (AR-AC-06). When the application
//! injects an [`AdapterJournal`], every state change after start-up is written to the database too;
//! a failed write warns `ADAPTER_STORE_DEGRADED` and is retried with the next command.
//!
//! The media fallbacks have one switch, Preferences ▸ Media Backends (§8.2.5): `adapter.enable` and
//! `adapter.disable` set that preference.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use cfa4_adapters::{AdapterError, AdapterRecord, AdapterRegistry, AdapterState, InMemoryRegistry, LicenseStatus, ParamValue};
use serde_json::{Value, json};
use web_time::Instant;

use crate::commands::{CommandSpec, always, bad, str_p};
use crate::{EngineError, Result, Session};

const OK: &str = "ADAPTER_OK";
const DEGRADED: &str = "ADAPTER_STORE_DEGRADED";
const DEADLINE_DEFAULT_MS: u64 = 5_000;
const DEADLINE_MAX_MS: u64 = 60_000;

/// One state change, as the journal gets it.
#[derive(Clone, Debug)]
pub struct AdapterStateChange {
    pub adapter_id: String,
    pub from_state: String,
    pub to_state: String,
    pub reason_code: String,
    pub reason_detail: String,
    /// `compatible`, `pending_review` or `incompatible`.
    pub gpl3_compat: String,
    pub descriptor: Value,
}

/// The durable record of the state changes; the application implements it over the database.
pub trait AdapterJournal: Send + Sync {
    fn record(&self, change: &AdapterStateChange) -> std::result::Result<(), String>;
}

#[derive(Clone, Debug)]
struct Health {
    ok: bool,
    code: &'static str,
    detail: String,
}

/// The session's Adapter Registry.
#[derive(Default)]
pub struct AdapterHost {
    pub journal: Option<Arc<dyn AdapterJournal>>,
    /// Loaded by the first `adapter.*` command.
    registry: Option<InMemoryRegistry>,
    /// Audit events already written (or older than the journal).
    flushed: usize,
    degraded: bool,
    health: BTreeMap<String, Health>,
}

fn fail(e: AdapterError) -> EngineError {
    let code = e.code();
    let text = e.to_string();
    EngineError::Other(if text.starts_with(code) { text } else { format!("{code}: {text}") })
}

fn load() -> Result<InMemoryRegistry> {
    let mut registry = InMemoryRegistry::new();
    registry.load_builtin().map_err(fail)?;
    let ready: Vec<String> = registry
        .list()
        .into_iter()
        .filter(|r| r.state == AdapterState::HealthChecked && !r.descriptor.kind.is_worker())
        .map(|r| r.descriptor.adapter_id)
        .collect();
    for id in ready {
        registry.enable(&id).map_err(fail)?;
    }
    Ok(registry)
}

/// The media fallback whose preference switch this adapter follows.
fn fallback_route(record: &AdapterRecord) -> Option<&str> {
    match record.descriptor.route_backend_id.as_deref() {
        Some(route @ ("ffmpeg" | "gstreamer")) => Some(route),
        _ => None,
    }
}

fn switched_on(s: &Session, route: &str) -> bool {
    match route {
        "ffmpeg" => s.prefs.media_backends.ffmpeg,
        "gstreamer" => s.prefs.media_backends.gstreamer,
        _ => true,
    }
}

/// Loads the registry on first use and applies the preference switches to the fallbacks.
fn registry(s: &mut Session) -> Result<&mut InMemoryRegistry> {
    let mut registry = match s.adapters.registry.take() {
        Some(r) => r,
        None => {
            let r = load()?;
            s.adapters.flushed = r.audit_log().len();
            r
        }
    };
    let synced = sync(s, &mut registry);
    let registry = s.adapters.registry.insert(registry);
    synced?;
    Ok(registry)
}

fn sync(s: &Session, registry: &mut InMemoryRegistry) -> Result<()> {
    for record in registry.list() {
        let Some(route) = fallback_route(&record) else { continue };
        let on = switched_on(s, route);
        let id = record.descriptor.adapter_id.as_str();
        match (record.state, on) {
            (AdapterState::Enabled | AdapterState::HealthChecked | AdapterState::Unhealthy, false) => {
                registry.disable(id).map_err(fail)?;
            }
            (AdapterState::Disabled, true) => {
                registry.record_health_check(id, true, "switched on").map_err(fail)?;
                registry.enable(id).map_err(fail)?;
            }
            (AdapterState::HealthChecked, true) => {
                registry.enable(id).map_err(fail)?;
            }
            _ => {}
        }
    }
    Ok(())
}

fn compat(status: LicenseStatus) -> &'static str {
    match status {
        LicenseStatus::Compatible => "compatible",
        LicenseStatus::PendingReview => "pending_review",
        LicenseStatus::Incompatible => "incompatible",
    }
}

fn reason_code(record: &AdapterRecord, health: Option<&Health>) -> String {
    if record.reason.starts_with("ADAPTER_") {
        return record.reason.clone();
    }
    match health {
        Some(h) if !h.ok => h.code.to_string(),
        _ => OK.to_string(),
    }
}

fn descriptor_json(r: &AdapterRecord) -> Value {
    let d = &r.descriptor;
    let capabilities: Vec<Value> = d
        .capabilities
        .iter()
        .map(|c| {
            let params: serde_json::Map<String, Value> = c
                .params
                .iter()
                .map(|(k, v)| {
                    let v = match v {
                        ParamValue::Integer(n) => json!(n),
                        ParamValue::Text(t) => json!(t),
                        ParamValue::Bool(b) => json!(b),
                    };
                    (k.clone(), v)
                })
                .collect();
            json!({ "id": c.id, "version": c.version, "params": params })
        })
        .collect();
    json!({
        "schemaVersion": d.schema_version,
        "adapterId": d.adapter_id,
        "displayName": d.display_name,
        "kind": d.kind.as_str(),
        "version": d.version,
        "capabilities": capabilities,
        "license": { "spdx": d.license.spdx, "gpl3Compat": compat(d.license.gpl3_compat), "weightLicense": d.license.weight_license },
        "entrypoint": {
            "rustCrate": d.entrypoint.rust_crate, "rustSymbol": d.entrypoint.rust_symbol, "library": d.entrypoint.library,
            "minVersion": d.entrypoint.min_version, "binary": d.entrypoint.binary, "hostCrate": d.entrypoint.host_crate,
            "envOverride": d.entrypoint.env_override, "manifest": d.entrypoint.manifest,
        },
        "workerProtocol": d.worker_protocol,
        "resourceProfile": {
            "cpuThreadsMax": d.resource_profile.cpu_threads_max, "ramMibMax": d.resource_profile.ram_mib_max,
            "vramMibMin": d.resource_profile.vram_mib_min,
        },
        "sandboxProfile": d.sandbox_profile,
        "fallbackPriority": d.fallback_priority,
        "provenance": {
            "source": d.provenance.source, "sourceRevision": d.provenance.source_revision, "build": d.provenance.build,
            "sha256": d.provenance.sha256,
        },
        "routeBackendId": d.route_backend_id,
        "network": d.network,
        "notes": d.notes,
    })
}

fn summary(r: &AdapterRecord, health: Option<&Health>) -> Value {
    let detail = match health {
        Some(h) if !h.ok => h.detail.clone(),
        _ if r.reason.starts_with("ADAPTER_") => String::new(),
        _ => r.reason.clone(),
    };
    json!({
        "adapterId": r.descriptor.adapter_id,
        "displayName": r.descriptor.display_name,
        "kind": r.descriptor.kind.as_str(),
        "version": r.descriptor.version,
        "state": r.state.as_str(),
        "reasonCode": reason_code(r, health),
        "reasonDetail": detail,
        "licenseSpdx": r.descriptor.license.spdx,
        "gpl3Compat": compat(r.descriptor.license.gpl3_compat),
        "routeBackendId": r.descriptor.route_backend_id,
    })
}

/// Writes the new state changes and adds `store` (and the warning) to the reply.
fn finish(s: &mut Session, mut reply: Value) -> Value {
    if let (Some(journal), Some(registry)) = (s.adapters.journal.clone(), &s.adapters.registry) {
        s.adapters.degraded = false;
        let events = registry.audit_log();
        while let Some(event) = events.get(s.adapters.flushed) {
            // a refusal leaves the state where it was: nothing to store
            if event.from_state != event.to_state {
                let written = match registry.get(&event.adapter_id) {
                    Ok(record) => journal.record(&AdapterStateChange {
                        adapter_id: event.adapter_id.clone(),
                        from_state: event.from_state.as_str().into(),
                        to_state: event.to_state.as_str().into(),
                        reason_code: if event.reason.starts_with("ADAPTER_") { event.reason.clone() } else { OK.into() },
                        reason_detail: event.reason.clone(),
                        gpl3_compat: compat(record.descriptor.license.gpl3_compat).into(),
                        descriptor: descriptor_json(&record),
                    }),
                    Err(e) => Err(e.to_string()),
                };
                if let Err(e) = written {
                    log::warn!("{DEGRADED}: {e}");
                    s.adapters.degraded = true;
                    break;
                }
            }
            s.adapters.flushed += 1;
        }
    }
    let stored = s.adapters.journal.is_some() && !s.adapters.degraded;
    if let Some(map) = reply.as_object_mut() {
        map.insert("store".into(), json!(if stored { "postgres" } else { "memory" }));
        if s.adapters.degraded {
            map.insert("warning".into(), json!(DEGRADED));
        }
    }
    reply
}

fn id_p<'a>(p: &'a Value, cmd: &str) -> Result<&'a str> {
    match str_p(p, "adapterId") {
        Some(id) if !id.is_empty() && id.len() <= 64 => Ok(id),
        _ => Err(bad(cmd, "`adapterId` must be a string of 1 to 64 bytes")),
    }
}

fn optional<'a>(p: &'a Value, key: &str, cmd: &str) -> Result<Option<&'a str>> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(v)) => Ok(Some(v)),
        Some(_) => Err(bad(cmd, format!("`{key}` must be a string"))),
    }
}

fn list(s: &mut Session, p: &Value) -> Result<Value> {
    let kind = optional(p, "kind", "adapter.list")?;
    let state = optional(p, "state", "adapter.list")?;
    let capability = optional(p, "capability", "adapter.list")?;
    let records = registry(s)?.list();
    let adapters: Vec<Value> = records
        .iter()
        .filter(|r| kind.is_none_or(|k| r.descriptor.kind.as_str() == k))
        .filter(|r| state.is_none_or(|k| r.state.as_str() == k))
        .filter(|r| capability.is_none_or(|k| r.descriptor.capabilities.iter().any(|c| c.id == k)))
        .map(|r| summary(r, s.adapters.health.get(&r.descriptor.adapter_id)))
        .collect();
    Ok(finish(s, json!({ "adapters": adapters })))
}

fn inspect(s: &mut Session, p: &Value) -> Result<Value> {
    let id = id_p(p, "adapter.inspect")?;
    let record = registry(s)?.get(id).map_err(fail)?;
    let health = s.adapters.health.get(id);
    let mut out = summary(&record, health);
    let health = health.map(|h| json!({ "ok": h.ok, "reasonCode": h.code, "reasonDetail": h.detail }));
    if let Some(map) = out.as_object_mut() {
        map.insert("descriptor".into(), descriptor_json(&record));
        map.insert("workerApproved".into(), json!(record.worker_approved));
        map.insert("derivedReadOnly".into(), json!(record.derived_read_only));
        map.insert("health".into(), json!(health));
    }
    Ok(finish(s, out))
}

fn candidates(s: &mut Session, p: &Value) -> Result<Value> {
    let capability = str_p(p, "capability").ok_or_else(|| bad("adapter.candidates", "`capability` must be a string"))?;
    let version = p.get("version").and_then(Value::as_u64).ok_or_else(|| bad("adapter.candidates", "`version` must be a whole number"))?;
    let mut records = registry(s)?.candidates_for_capability(capability);
    records.retain(|r| {
        r.state == AdapterState::Enabled
            && !r.descriptor.kind.is_worker()
            && r.descriptor.capabilities.iter().any(|c| c.id == capability && u64::from(c.version) == version)
    });
    records.sort_by_key(|r| r.descriptor.fallback_priority);
    let adapters: Vec<Value> = records.iter().map(|r| summary(r, s.adapters.health.get(&r.descriptor.adapter_id))).collect();
    Ok(finish(s, json!({ "adapters": adapters })))
}

/// Sets the fallback's preference switch, the one place it is kept.
fn set_switch(s: &mut Session, route: &str, on: bool) -> Result<()> {
    if switched_on(s, route) == on {
        return Ok(());
    }
    let mut next = s.prefs.clone();
    match route {
        "ffmpeg" => next.media_backends.ffmpeg = on,
        _ => next.media_backends.gstreamer = on,
    }
    s.set_prefs(next).map_err(|e| EngineError::Other(format!("saving preferences: {e}")))
}

/// The summary after a change, or the refusal; either way the state changes are written.
fn changed(s: &mut Session, id: &str) -> Result<Value> {
    let record = registry(s)?.get(id).map_err(fail)?;
    let out = summary(&record, s.adapters.health.get(id));
    Ok(finish(s, out))
}

fn enable(s: &mut Session, p: &Value) -> Result<Value> {
    let id = id_p(p, "adapter.enable")?;
    let record = registry(s)?.get(id).map_err(fail)?;
    if record.descriptor.license.gpl3_compat == LicenseStatus::Compatible {
        if let Some(route) = fallback_route(&record) {
            set_switch(s, route, true)?;
            return changed(s, id);
        }
        if record.state == AdapterState::Enabled {
            return changed(s, id);
        }
    }
    let enabled = registry(s)?.enable(id);
    match enabled {
        Ok(_) => changed(s, id),
        Err(e) => {
            // a worker moves to AwaitingApproval on the way to the refusal
            finish(s, json!({}));
            Err(fail(e))
        }
    }
}

fn disable(s: &mut Session, p: &Value) -> Result<Value> {
    let id = id_p(p, "adapter.disable")?;
    optional(p, "reason", "adapter.disable")?;
    let record = registry(s)?.get(id).map_err(fail)?;
    let Some(route) = fallback_route(&record) else {
        // nothing reads the state of the other adapters yet: refuse instead of pretending
        return Err(EngineError::Other(format!("ADAPTER_ENABLE_REFUSED: {id} cannot be switched off")));
    };
    set_switch(s, route, false)?;
    changed(s, id)
}

fn find_binary(env_override: Option<&str>, binary: &str) -> Option<PathBuf> {
    if let Some(path) = env_override.and_then(std::env::var_os) {
        let path = PathBuf::from(path);
        return path.is_file().then_some(path);
    }
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(PathBuf::from));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside.into_iter().chain(std::env::split_paths(&path)).map(|dir| dir.join(binary)).find(|p| p.is_file())
}

fn probe(record: &AdapterRecord) -> Health {
    let ok = |detail: &str| Health { ok: true, code: OK, detail: detail.into() };
    let missing = |detail: String| Health { ok: false, code: "ADAPTER_DEPENDENCY_MISSING", detail };
    if let Some(route) = fallback_route(record) {
        return match cfa4_media::backends::backend_reports().into_iter().find(|b| b.id == route) {
            Some(b) if b.compiled_in && b.available => ok("libraries found"),
            Some(b) => missing(b.problem.unwrap_or_else(|| "this build does not contain the backend".into())),
            None => missing("this build does not contain the backend".into()),
        };
    }
    match &record.descriptor.entrypoint.binary {
        Some(binary) if record.descriptor.kind.is_worker() => match find_binary(record.descriptor.entrypoint.env_override.as_deref(), binary) {
            // the protocol handshake comes with the worker approval (AR-4)
            Some(_) => ok("program found; handshake not checked"),
            None => missing(format!("{binary} was not found")),
        },
        _ => ok("built in"),
    }
}

fn health_check(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "adapter.health_check";
    let id = id_p(p, CMD)?;
    let deadline = match p.get("deadlineMs") {
        None | Some(Value::Null) => DEADLINE_DEFAULT_MS,
        Some(v) => v
            .as_u64()
            .filter(|ms| (1..=DEADLINE_MAX_MS).contains(ms))
            .ok_or_else(|| bad(CMD, format!("`deadlineMs` must be a whole number from 1 to {DEADLINE_MAX_MS}")))?,
    };
    let record = registry(s)?.get(id).map_err(fail)?;
    let started = Instant::now();
    let mut health = probe(&record);
    let elapsed = started.elapsed();
    if elapsed > Duration::from_millis(deadline) {
        health = Health { ok: false, code: "ADAPTER_UNHEALTHY", detail: "the health check did not finish in time".into() };
    }
    let registry = registry(s)?;
    // only the moves the lifecycle table allows
    match (record.state, health.ok) {
        (AdapterState::Enabled, false) => {
            registry.record_health_check(id, false, health.code).map_err(fail)?;
        }
        (AdapterState::Unhealthy, true) => {
            registry.record_health_check(id, true, "health check passed").map_err(fail)?;
        }
        _ => {}
    }
    s.adapters.health.insert(id.to_string(), health.clone());
    let record = self::registry(s)?.get(id).map_err(fail)?;
    let out = json!({
        "adapterId": id,
        "ok": health.ok,
        "state": record.state.as_str(),
        "reasonCode": health.code,
        "reasonDetail": health.detail,
        "elapsedMs": u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX),
    });
    Ok(finish(s, out))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    let spec = |id, label, params, run, journal| CommandSpec { id, label, menu: &[], shortcut: None, params, enabled: always, run, journal };
    vec![
        spec("adapter.list", "Adapter List", r#"{"kind":str?,"state":str?,"capability":str?}"#, list as crate::commands::Run, false),
        spec("adapter.inspect", "Adapter Details", r#"{"adapterId":str}"#, inspect, false),
        spec("adapter.candidates", "Adapter Candidates", r#"{"capability":str,"version":int}"#, candidates, false),
        spec("adapter.enable", "Enable Adapter", r#"{"adapterId":str}"#, enable, true),
        spec("adapter.disable", "Disable Adapter", r#"{"adapterId":str,"reason":str?}"#, disable, true),
        spec("adapter.health_check", "Check Adapter Health", r#"{"adapterId":str,"deadlineMs":int?}"#, health_check, true),
    ]
}

#[cfg(test)]
mod tests;
