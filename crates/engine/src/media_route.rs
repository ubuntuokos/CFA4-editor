//! The compute router's order for the supplementary media backends (ADR 0005, step 2).
//!
//! CFA4's own engine opens every file first, hardware and software alike (owner decision
//! 2026-10-27): the supplementary backends (FFmpeg 9, GStreamer) are a fallback for what the
//! engine cannot open or decode. The router (`cfa4_route`, ADR 0004) decides only their order and
//! which of them may act, from the `codec_decode` order of the routing table (the shipped
//! `routing.toml` with the user's `~/.config/cfa4/routing.toml` on top, where a
//! `[compute.task."media.fallback"]` order can put GStreamer before FFmpeg or leave one out) and
//! Preferences ▸ Media Backends. The chain is published to `cfa4_route::report`, so `perf.stats`
//! and `media.backends` show it, with every backend passed over and why.
//!
//! Which backends may act is decided by the Adapter Registry (CFA4-ADAPTER-REGISTRY-001 §5.1,
//! AR-3): a fallback takes a file only while its descriptor is `Enabled`, the others stay in the
//! chain's declined list with the state. The user's switch stays the Preferences one (there is no
//! second switch): off makes the adapter `Disabled`.

use std::sync::Arc;

use cfa4_adapters::{AdapterError, AdapterRegistry, AdapterState, InMemoryRegistry};
use cfa4_route::{Backend, BackendId, Chain, Device, DeviceKind, Error, Family, Inventory, Preferences, Router, Table, Task};
use serde_json::{Value, json};

/// The routing task of the media fallbacks.
pub const FALLBACK_TASK: &str = "media.fallback";

/// CFA4's own decoders: listed so the chain shows them first, never handed to the fallbacks.
const ENGINE: &str = "software";

/// The Registry capability of the supplementary media backends.
const FALLBACK_CAPABILITY: &str = "media.fallback";

/// What the Adapter Registry says about one media backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaAdapter {
    /// The router's backend id (`software`, `ffmpeg`, `gstreamer`).
    pub backend: String,
    pub adapter_id: String,
    pub state: AdapterState,
    /// An `ADAPTER_*` code or a short English detail; empty while `Enabled`.
    pub reason: String,
    pub license: &'static str,
}

impl MediaAdapter {
    /// Why the router may not use it (`None` while `Enabled`).
    fn refusal(&self) -> Option<String> {
        if self.state == AdapterState::Enabled {
            return None;
        }
        Some(if self.reason.is_empty() { self.state.as_str().to_string() } else { format!("{}: {}", self.state.as_str(), self.reason) })
    }
}

/// The built-in media adapters, with the user's switches applied: `(route id, switched on)`.
/// The own engine is always `Enabled` and cannot be switched off.
pub fn media_adapters(switches: &[(&str, bool)]) -> Result<Vec<MediaAdapter>, AdapterError> {
    let mut registry = InMemoryRegistry::new();
    registry.load_builtin()?;
    let ids: Vec<(String, String)> = registry
        .list()
        .into_iter()
        .filter(|r| r.descriptor.capabilities.iter().any(|c| c.id == FALLBACK_CAPABILITY || c.id == "media.open"))
        .filter_map(|r| r.descriptor.route_backend_id.map(|route| (r.descriptor.adapter_id, route)))
        .collect();
    let mut out = Vec::with_capacity(ids.len());
    for (adapter_id, backend) in ids {
        let on = backend == ENGINE || switches.iter().find(|(id, _)| *id == backend).is_none_or(|(_, on)| *on);
        let record = registry.get(&adapter_id)?;
        // a record the licence or health gate stopped keeps its state; the switch cannot lift it
        let record = match (record.state, on) {
            (AdapterState::HealthChecked, true) => registry.enable(&adapter_id)?,
            (AdapterState::HealthChecked, false) => registry.disable(&adapter_id)?,
            _ => record,
        };
        let reason = match record.state {
            AdapterState::Enabled => String::new(),
            AdapterState::Disabled => "switched off in the media backend preferences".to_string(),
            _ => record.reason.clone(),
        };
        out.push(MediaAdapter { backend, adapter_id, state: record.state, reason, license: record.descriptor.license.gpl3_compat.as_str() });
    }
    Ok(out)
}

/// Adds `adapterId`, `adapterState`, `adapterReason` and `licenseStatus` to the `media.backends`
/// entries (`builtin` is the Registry's `software` route); an entry without a descriptor is left as
/// it is.
pub fn annotate(entries: &mut [Value]) {
    let switches: Vec<(String, bool)> = entries.iter().filter_map(|v| Some((v.get("id")?.as_str()?.to_string(), v.get("enabled")?.as_bool()?))).collect();
    let switches: Vec<(&str, bool)> = switches.iter().map(|(id, on)| (id.as_str(), *on)).collect();
    let adapters = match media_adapters(&switches) {
        Ok(adapters) => adapters,
        Err(e) => {
            log::warn!("adapter registry: {e}");
            return;
        }
    };
    for entry in entries {
        let Some(id) = entry.get("id").and_then(Value::as_str) else { continue };
        let backend = if id == "builtin" { ENGINE } else { id };
        let Some(a) = adapters.iter().find(|a| a.backend == backend) else { continue };
        let Some(map) = entry.as_object_mut() else { continue };
        map.insert("adapterId".into(), json!(a.adapter_id));
        map.insert("adapterState".into(), json!(a.state.as_str()));
        map.insert("adapterReason".into(), json!(a.reason));
        map.insert("licenseStatus".into(), json!(a.license));
    }
}

/// A backend that runs on the CPU and takes every file (it decides per file when it is asked),
/// unless the Registry refuses it.
struct Cpu {
    id: BackendId,
    refused: Option<String>,
}

impl Backend for Cpu {
    fn id(&self) -> &BackendId {
        &self.id
    }

    fn devices<'a>(&self, inventory: &'a Inventory) -> Vec<&'a Device> {
        inventory.devices().iter().filter(|d| d.kind == DeviceKind::Cpu).collect()
    }

    fn accepts(&self, _task: &Task, _device: &Device) -> Result<(), String> {
        match &self.refused {
            Some(why) => Err(why.clone()),
            None => Ok(()),
        }
    }

    fn serves(&self, family: Family) -> bool {
        family == Family::CodecDecode
    }
}

/// The fallback chain: `backends` are the registered fallbacks with whether Preferences ▸ Media
/// Backends lets them act. Only a backend whose adapter is `Enabled` gets a route. The routes after
/// CFA4's own decoders are the fallback order; the routes passed over are only the supplementary
/// backends' (the hardware decoders are routed, and reported, by `cfa4-platform`).
pub fn fallback_chain(table: Table, backends: &[(&str, bool)]) -> Result<Chain, Error> {
    // without a readable registry no supplementary backend acts: the own engine still opens files
    let adapters = media_adapters(backends).unwrap_or_else(|e| {
        log::warn!("adapter registry: {e}");
        Vec::new()
    });
    chain_with(table, backends, &adapters)
}

fn chain_with(table: Table, backends: &[(&str, bool)], adapters: &[MediaAdapter]) -> Result<Chain, Error> {
    let mut router = Router::new(table, Inventory::new([Device::cpu()]), Preferences::default());
    router.register(Arc::new(Cpu { id: BackendId::new(ENGINE)?, refused: None }));
    for (id, enabled) in backends {
        let id = BackendId::new(*id)?;
        let refused = match adapters.iter().find(|a| a.backend == id.as_str()) {
            Some(a) => a.refusal(),
            None => Some("no adapter descriptor".to_string()),
        };
        router.register(Arc::new(Cpu { id: id.clone(), refused }));
        // a switched-off backend is reported as `Disabled`, not as a refusal of the Registry
        router.set_enabled(&id, *enabled);
    }
    let mut chain = router.chain(&Task::new(FALLBACK_TASK, Family::CodecDecode)?);
    let supplementary = |b: &BackendId| backends.iter().any(|(id, _)| *id == b.as_str());
    chain.declined.retain(|d| supplementary(&d.backend));
    Ok(chain)
}

/// The fallback ids in the chain's order, CFA4's own decoders left out.
pub fn fallback_order(chain: &Chain) -> Vec<String> {
    chain.routes.iter().map(|r| r.backend.as_str().to_string()).filter(|b| b != ENGINE).collect()
}

/// The table this process routes with: the shipped one, with the user's file on top.
fn table() -> Result<Table, Error> {
    let Some(path) = Table::user_file_path() else {
        return Table::builtin();
    };
    let (table, warning) = Table::builtin_with_user_file(&path)?;
    if let Some(w) = warning {
        log::warn!("routing table: {w}; using the shipped table");
    }
    Ok(table)
}

/// Routes the registered fallbacks and hands their order to `cfa4_media`. Without a table (a build
/// error the router tests catch) the registration order stays, with the switches still applied.
pub fn apply(backends: &[(&str, bool)]) {
    match table().and_then(|t| fallback_chain(t, backends)) {
        Ok(chain) => {
            let order = fallback_order(&chain);
            log::info!("route {FALLBACK_TASK}: {}", if order.is_empty() { "no fallback".to_string() } else { order.join(", ") });
            for x in &chain.declined {
                log::info!("route {FALLBACK_TASK}: passed over {} ({:?})", x.backend, x.reason);
            }
            cfa4_media::set_fallback_order(Some(order));
            cfa4_route::report::publish(chain);
        }
        Err(e) => {
            log::warn!("media fallback route: {e}");
            cfa4_media::set_fallback_order(None);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cfa4_route::Reason;

    fn reasons(chain: &Chain) -> Vec<(&str, Reason)> {
        chain.declined.iter().map(|d| (d.backend.as_str(), d.reason.clone())).collect()
    }

    #[test]
    fn the_engine_comes_first_then_ffmpeg_then_gstreamer() {
        let chain = fallback_chain(Table::builtin().unwrap(), &[("gstreamer", true), ("ffmpeg", true)]).unwrap();
        let all: Vec<&str> = chain.routes.iter().map(|r| r.backend.as_str()).collect();
        assert_eq!(all, ["software", "ffmpeg", "gstreamer"]);
        assert_eq!(fallback_order(&chain), ["ffmpeg", "gstreamer"]);
        assert!(chain.declined.is_empty(), "{:?}", chain.declined);
    }

    #[test]
    fn a_switched_off_backend_is_left_out_and_reported() {
        let chain = fallback_chain(Table::builtin().unwrap(), &[("ffmpeg", false), ("gstreamer", true)]).unwrap();
        assert_eq!(fallback_order(&chain), ["gstreamer"]);
        assert_eq!(reasons(&chain), [("ffmpeg", Reason::Disabled)]);
    }

    #[test]
    fn an_unregistered_backend_is_reported_but_not_tried() {
        // a build without the gstreamer feature registers only FFmpeg
        let chain = fallback_chain(Table::builtin().unwrap(), &[("ffmpeg", true)]).unwrap();
        assert_eq!(fallback_order(&chain), ["ffmpeg"]);
        assert!(chain.declined.is_empty(), "the hardware decoders and unregistered backends are not this chain's: {:?}", chain.declined);
    }

    #[test]
    fn a_user_table_can_swap_or_drop_the_fallbacks() {
        let user = Table::parse("[compute.task.\"media.fallback\"]\norder = [\"software\", \"gstreamer\", \"ffmpeg\"]\n").unwrap();
        let chain = fallback_chain(Table::builtin().unwrap().merged(user), &[("ffmpeg", true), ("gstreamer", true)]).unwrap();
        assert_eq!(fallback_order(&chain), ["gstreamer", "ffmpeg"]);

        let user = Table::parse("[compute.task.\"media.fallback\"]\norder = [\"software\", \"ffmpeg\"]\n").unwrap();
        let chain = fallback_chain(Table::builtin().unwrap().merged(user), &[("ffmpeg", true), ("gstreamer", true)]).unwrap();
        assert_eq!(fallback_order(&chain), ["ffmpeg"], "a backend the table leaves out is not used");
    }

    #[test]
    fn the_registry_holds_the_engine_and_both_fallbacks() {
        let adapters = media_adapters(&[("ffmpeg", true), ("gstreamer", false)]).unwrap();
        let of = |backend: &str| adapters.iter().find(|a| a.backend == backend).unwrap();
        assert_eq!((of("software").adapter_id.as_str(), of("software").state), ("native.rust-media", AdapterState::Enabled));
        assert_eq!((of("ffmpeg").adapter_id.as_str(), of("ffmpeg").state), ("fallback.ffmpeg", AdapterState::Enabled));
        assert_eq!(of("gstreamer").state, AdapterState::Disabled);
        assert!(of("ffmpeg").reason.is_empty() && !of("gstreamer").reason.is_empty());
        assert!(adapters.iter().all(|a| a.license == "Compatible"));
    }

    #[test]
    fn the_engine_cannot_be_switched_off() {
        let adapters = media_adapters(&[(ENGINE, false)]).unwrap();
        assert_eq!(adapters.iter().find(|a| a.backend == ENGINE).unwrap().state, AdapterState::Enabled);
    }

    #[test]
    fn media_backends_entries_name_their_adapter() {
        let mut entries = [json!({"id": "builtin", "enabled": true}), json!({"id": "ffmpeg", "enabled": false}), json!({"id": "other", "enabled": true})];
        annotate(&mut entries);
        assert_eq!(entries[0]["adapterId"], "native.rust-media");
        assert_eq!(entries[0]["adapterState"], "Enabled");
        assert_eq!(entries[1]["adapterState"], "Disabled");
        assert_eq!(entries[1]["licenseStatus"], "Compatible");
        assert!(entries[2].get("adapterId").is_none());
    }

    #[test]
    fn a_blocked_adapter_gets_no_route_and_says_why() {
        let mut adapters = media_adapters(&[("ffmpeg", true), ("gstreamer", true)]).unwrap();
        for a in adapters.iter_mut().filter(|a| a.backend == "ffmpeg") {
            a.state = AdapterState::BlockedByLicense;
            a.reason = "ADAPTER_LICENSE_BLOCKED".into();
        }
        let chain = chain_with(Table::builtin().unwrap(), &[("ffmpeg", true), ("gstreamer", true)], &adapters).unwrap();
        assert_eq!(fallback_order(&chain), ["gstreamer"]);
        assert_eq!(reasons(&chain), [("ffmpeg", Reason::Declined { why: "BlockedByLicense: ADAPTER_LICENSE_BLOCKED".into() })]);
    }

    #[test]
    fn a_backend_without_a_descriptor_gets_no_route() {
        let chain = chain_with(Table::builtin().unwrap(), &[("ffmpeg", true)], &[]).unwrap();
        assert!(fallback_order(&chain).is_empty());
        assert_eq!(reasons(&chain), [("ffmpeg", Reason::Declined { why: "no adapter descriptor".into() })]);
    }

    #[test]
    fn hostile_backend_ids_are_an_error_not_a_crash() {
        assert!(fallback_chain(Table::builtin().unwrap(), &[("", true)]).is_err());
    }
}
