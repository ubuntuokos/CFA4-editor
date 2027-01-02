use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::*;

struct NoFiles;
impl crate::Services for NoFiles {
    fn read_file(&self, _: &str) -> std::io::Result<Vec<u8>> {
        Err(std::io::ErrorKind::NotFound.into())
    }
    fn write_file(&self, _: &str, _: &[u8]) -> std::io::Result<()> {
        Err(std::io::ErrorKind::PermissionDenied.into())
    }
}

#[derive(Default)]
struct Journal {
    changes: Mutex<Vec<AdapterStateChange>>,
    down: Mutex<bool>,
}

impl AdapterJournal for Journal {
    fn record(&self, change: &AdapterStateChange) -> std::result::Result<(), String> {
        if *self.down.lock().unwrap() {
            return Err("down".into());
        }
        self.changes.lock().unwrap().push(change.clone());
        Ok(())
    }
}

fn session() -> Session {
    Session::new(Arc::new(NoFiles))
}

fn run(s: &mut Session, cmd: &str, params: Value) -> Value {
    s.execute(cmd, params).unwrap()
}

fn error(s: &mut Session, cmd: &str, params: Value) -> String {
    s.execute(cmd, params).unwrap_err().to_string()
}

#[test]
fn the_builtin_adapters_are_listed_without_a_database() {
    let mut s = session();
    let out = run(&mut s, "adapter.list", json!({}));
    assert_eq!(out["store"], "memory");
    assert_eq!(out["adapters"].as_array().unwrap().len(), 7);
    let ffmpeg = run(&mut s, "adapter.list", json!({ "capability": "media.fallback" }));
    assert_eq!(ffmpeg["adapters"][0]["state"], "Enabled");
    assert_eq!(ffmpeg["adapters"][0]["gpl3Compat"], "compatible");
    assert_eq!(run(&mut s, "adapter.list", json!({ "state": "Removed" }))["adapters"], json!([]));
    assert!(error(&mut s, "adapter.list", json!({ "kind": 1 })).contains("`kind`"));
}

#[test]
fn the_fallback_switch_is_the_preference() {
    let mut s = session();
    let off = run(&mut s, "adapter.disable", json!({ "adapterId": "fallback.ffmpeg" }));
    assert_eq!(off["state"], "Disabled");
    assert!(!s.prefs.media_backends.ffmpeg);
    let on = run(&mut s, "adapter.enable", json!({ "adapterId": "fallback.ffmpeg" }));
    assert_eq!(on["state"], "Enabled");
    assert!(s.prefs.media_backends.ffmpeg);
    run(&mut s, "prefs.set", json!({ "key": "mediaBackends.gstreamer", "value": false }));
    let seen = run(&mut s, "adapter.inspect", json!({ "adapterId": "fallback.gstreamer" }));
    assert_eq!(seen["state"], "Disabled");
    assert_eq!(seen["health"], Value::Null);
    assert_eq!(seen["descriptor"]["routeBackendId"], "gstreamer");
}

#[test]
fn the_engine_and_the_workers_are_refused_with_their_codes() {
    let mut s = session();
    assert!(error(&mut s, "adapter.disable", json!({ "adapterId": "native.rust-media" })).starts_with("ADAPTER_ENABLE_REFUSED"));
    assert!(error(&mut s, "adapter.enable", json!({ "adapterId": "worker.vdb" })).starts_with("ADAPTER_APPROVAL_REQUIRED"));
    assert_eq!(run(&mut s, "adapter.inspect", json!({ "adapterId": "worker.vdb" }))["state"], "AwaitingApproval");
    assert!(error(&mut s, "adapter.inspect", json!({ "adapterId": "no.such" })).starts_with("ADAPTER_NOT_FOUND"));
    assert!(error(&mut s, "adapter.health_check", json!({ "adapterId": "gpu.wgpu", "deadlineMs": 0 })).contains("deadlineMs"));
}

#[test]
fn a_health_check_reports_and_candidates_are_only_enabled_ones() {
    let mut s = session();
    let ok = run(&mut s, "adapter.health_check", json!({ "adapterId": "gpu.wgpu" }));
    assert_eq!((ok["ok"].clone(), ok["reasonCode"].clone()), (json!(true), json!("ADAPTER_OK")));
    assert!(ok["elapsedMs"].is_u64());
    let c = json!({ "capability": "media.fallback", "version": 1 });
    let before = run(&mut s, "adapter.candidates", c.clone())["adapters"].as_array().unwrap().len();
    run(&mut s, "adapter.disable", json!({ "adapterId": "fallback.gstreamer" }));
    assert_eq!(run(&mut s, "adapter.candidates", c)["adapters"].as_array().unwrap().len(), before - 1);
    run(&mut s, "adapter.enable", json!({ "adapterId": "fallback.gstreamer" }));
}

#[test]
fn state_changes_are_journaled_and_a_lost_database_only_warns() {
    let mut s = session();
    let journal = Arc::new(Journal::default());
    s.adapters.journal = Some(journal.clone());
    assert_eq!(run(&mut s, "adapter.list", json!({}))["store"], "postgres");
    assert!(journal.changes.lock().unwrap().is_empty(), "start-up is not a change");
    *journal.down.lock().unwrap() = true;
    let out = run(&mut s, "adapter.disable", json!({ "adapterId": "fallback.ffmpeg" }));
    assert_eq!((out["state"].clone(), out["store"].clone(), out["warning"].clone()), (json!("Disabled"), json!("memory"), json!("ADAPTER_STORE_DEGRADED")));
    *journal.down.lock().unwrap() = false;
    assert_eq!(run(&mut s, "adapter.list", json!({}))["store"], "postgres");
    let changes = journal.changes.lock().unwrap();
    assert_eq!(changes.len(), 1);
    assert_eq!((changes[0].from_state.as_str(), changes[0].to_state.as_str()), ("Enabled", "Disabled"));
}
