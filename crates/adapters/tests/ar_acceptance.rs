// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! AR-AC-02, AR-AC-03, AR-AC-04, AR-AC-06, aligned with `CFA4-ADAPTER-REGISTRY-001` 1.1.

use cfa4_adapters::{AdapterError, AdapterRegistry, AdapterState, InMemoryRegistry, LicenseStatus, builtin_descriptors, hash_event, parse_descriptor_toml};

fn sample_toml(id: &str, license: &str, priority: i32) -> String {
    format!(
        r#"
schema_version = "cfa4.adapter/v1"
adapter_id = "{id}"
display_name = "Sample {id}"
kind = "NativeMedia"
version = "0.10.0"
sandbox_profile = "engine"
fallback_priority = {priority}

[[capabilities]]
id = "video.decode"
version = 1

[license]
spdx = "GPL-3.0-or-later"
gpl3_compat = "{license}"

[entrypoint]
rust_crate = "cfa4-codecs"
rust_symbol = "cfa4_codecs"

[resource_profile]
cpu_threads_max = 4
ram_mib_max = 512
gpu = "none"
vram_mib_min = 0

[provenance]
source = "crates/codecs"
source_revision = "workspace"
build = "in-tree"
"#
    )
}

fn worker_toml(id: &str, protocol: u32, capability: &str) -> String {
    format!(
        r#"
schema_version = "cfa4.adapter/v1"
adapter_id = "{id}"
display_name = "Worker {id}"
kind = "IsolatedWorker"
version = "0.10.0"
worker_protocol = {protocol}
sandbox_profile = "pluginHost"
fallback_priority = 50

[[capabilities]]
id = "{capability}"
version = 1

[license]
spdx = "GPL-3.0-or-later"
gpl3_compat = "Compatible"

[entrypoint]
binary = "cfa4-usd-import"
host_crate = "cfa4-usd-import"

[resource_profile]
cpu_threads_max = 4
ram_mib_max = 512
gpu = "none"
vram_mib_min = 0

[provenance]
source = "workers/usd-import"
source_revision = "workspace"
build = "optional-cmake"
"#
    )
}

fn ai_worker_toml(id: &str, weight_license: &str) -> String {
    format!(
        r#"
schema_version = "cfa4.adapter/v1"
adapter_id = "{id}"
display_name = "Derived AI worker {id}"
kind = "AiWorker"
version = "0.10.0"
worker_protocol = 5
sandbox_profile = "pluginHost"
fallback_priority = 40

[[capabilities]]
id = "AU-010"
version = 1

[license]
spdx = "GPL-3.0-or-later"
gpl3_compat = "Compatible"
weight_license = "{weight_license}"

[entrypoint]
manifest = "cfa4-ai-model-registry"

[resource_profile]
cpu_threads_max = 4
ram_mib_max = 512
gpu = "none"
vram_mib_min = 0

[provenance]
source = "cfa4-ai-model-registry"
source_revision = "derived"
build = "read-only"
"#
    )
}

fn bring_to_health(reg: &mut InMemoryRegistry, id: &str) {
    let d = parse_descriptor_toml(&sample_toml(id, "Compatible", 10)).unwrap();
    reg.register(d).unwrap();
    reg.advance_license_check(id).unwrap();
    reg.mark_installed(id).unwrap();
    reg.record_health_check(id, true, "ok").unwrap();
}

#[test]
fn ar_ac_02_invalid_schema_is_schema_invalid() {
    let err = parse_descriptor_toml("this is not toml {{{").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_SCHEMA_INVALID");
    let err = parse_descriptor_toml(
        r#"
schema_version = "cfa4.adapter/v1"
adapter_id = "native.rust-media"
unknown_field = true
"#,
    )
    .unwrap_err();
    assert_eq!(err.code(), "ADAPTER_SCHEMA_INVALID");
}

#[test]
fn ar_ac_02_unsupported_schema_version() {
    let text = sample_toml("native.sample", "Compatible", 10).replace("cfa4.adapter/v1", "cfa4.adapter/v0");
    let err = parse_descriptor_toml(&text).unwrap_err();
    assert_eq!(err.code(), "ADAPTER_SCHEMA_INVALID");
}

#[test]
fn ar_ac_02_duplicate_adapter_id() {
    let mut reg = InMemoryRegistry::new();
    let d = parse_descriptor_toml(&sample_toml("native.sample", "Compatible", 10)).unwrap();
    reg.register(d.clone()).unwrap();
    let err = reg.register(d).unwrap_err();
    assert_eq!(err.code(), "ADAPTER_DUPLICATE_ID");
}

#[test]
fn ar_ac_02_empty_capabilities_and_bad_semver() {
    let empty = sample_toml("native.sample", "Compatible", 10).replace("[[capabilities]]\nid = \"video.decode\"\nversion = 1\n", "");
    assert_eq!(parse_descriptor_toml(&empty).unwrap_err().code(), "ADAPTER_SCHEMA_INVALID");

    let bad = sample_toml("native.sample", "Compatible", 10).replace("version = \"0.10.0\"", "version = \"not-semver\"");
    assert_eq!(parse_descriptor_toml(&bad).unwrap_err().code(), "ADAPTER_SCHEMA_INVALID");
}

#[test]
fn worker_protocol_accepts_1_through_5_and_rejects_outside() {
    for protocol in 1..=5 {
        let d = parse_descriptor_toml(&worker_toml("worker.sample", protocol, "scene3d.import.usd")).unwrap();
        assert_eq!(d.worker_protocol, Some(protocol));
    }
    for protocol in [0_u32, 6] {
        let err = parse_descriptor_toml(&worker_toml("worker.sample", protocol, "scene3d.import.usd")).unwrap_err();
        assert_eq!(err.code(), "ADAPTER_PROTOCOL_UNSUPPORTED", "protocol {protocol}");
    }
}

#[test]
fn canonical_sdk_capability_ids_and_dotted_aliases_are_accepted() {
    for cap in ["AU-010", "AU-035", "audio.tts.synthesize", "speech.transcribe", "video.decode.h264", "video.decode.hevc"] {
        let text = sample_toml("native.sample", "Compatible", 10).replace("id = \"video.decode\"", &format!("id = \"{cap}\""));
        let d = parse_descriptor_toml(&text).unwrap();
        assert_eq!(d.capabilities[0].id, cap);
    }
}

#[test]
fn ar_ac_03_incompatible_never_enabled() {
    let mut reg = InMemoryRegistry::new();
    let d = parse_descriptor_toml(&sample_toml("native.bad-license", "Incompatible", 10)).unwrap();
    assert_eq!(d.license.gpl3_compat, LicenseStatus::Incompatible);
    reg.register(d).unwrap();
    let err = reg.advance_license_check("native.bad-license").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_LICENSE_BLOCKED");
    assert_eq!(reg.get("native.bad-license").unwrap().state, AdapterState::BlockedByLicense);
    let err = reg.enable("native.bad-license").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_LICENSE_BLOCKED");
    assert_ne!(reg.get("native.bad-license").unwrap().state, AdapterState::Enabled);
}

#[test]
fn ar_ac_03_pending_review_never_enabled() {
    let mut reg = InMemoryRegistry::new();
    let d = parse_descriptor_toml(&sample_toml("native.pending", "PendingReview", 10)).unwrap();
    reg.register(d).unwrap();
    let err = reg.advance_license_check("native.pending").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_LICENSE_BLOCKED");
    assert_eq!(reg.get("native.pending").unwrap().state, AdapterState::BlockedByLicense);
    let err = reg.enable("native.pending").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_LICENSE_BLOCKED");
    assert_ne!(reg.get("native.pending").unwrap().state, AdapterState::Enabled);
}

#[test]
fn unknown_user_downloaded_weight_license_does_not_block_enable() {
    let text =
        sample_toml("native.weights", "Compatible", 10).replace("gpl3_compat = \"Compatible\"", "gpl3_compat = \"Compatible\"\nweight_license = \"unknown\"");
    let d = parse_descriptor_toml(&text).unwrap();
    assert_eq!(d.license.gpl3_compat, LicenseStatus::Compatible);
    assert_eq!(d.license.weight_license.as_deref(), Some("unknown"));
    let mut reg = InMemoryRegistry::new();
    reg.register(d).unwrap();
    reg.advance_license_check("native.weights").unwrap();
    reg.mark_installed("native.weights").unwrap();
    reg.record_health_check("native.weights", true, "ok").unwrap();
    reg.enable("native.weights").unwrap();
    assert_eq!(reg.get("native.weights").unwrap().state, AdapterState::Enabled);
}

#[test]
fn ai_worker_is_read_only_derived_descriptor() {
    let d = parse_descriptor_toml(&ai_worker_toml("ai.derived", "unknown")).unwrap();
    let mut reg = InMemoryRegistry::new();
    let err = reg.register(d.clone()).unwrap_err();
    assert_eq!(err.code(), "ADAPTER_SCHEMA_INVALID");
    let rec = reg.register_derived_ai_worker(d).unwrap();
    assert!(rec.derived_read_only);
    assert_eq!(rec.state, AdapterState::Validated);
    let err = reg.enable("ai.derived").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_ENABLE_REFUSED");
    assert!(reg.candidates_for_capability("AU-010").is_empty());
}

#[test]
fn worker_first_enable_awaits_approval() {
    let mut reg = InMemoryRegistry::new();
    let d = parse_descriptor_toml(&worker_toml("worker.usd", 5, "scene3d.import.usd")).unwrap();
    reg.register(d).unwrap();
    reg.advance_license_check("worker.usd").unwrap();
    reg.mark_installed("worker.usd").unwrap();
    reg.record_health_check("worker.usd", true, "ok").unwrap();
    let err = reg.enable("worker.usd").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_APPROVAL_REQUIRED");
    assert_eq!(reg.get("worker.usd").unwrap().state, AdapterState::AwaitingApproval);
    reg.approve_worker("worker.usd").unwrap();
    assert_eq!(reg.get("worker.usd").unwrap().state, AdapterState::Enabled);
}

#[test]
fn builtin_descriptors_parse_validate_and_pass_compatible_gate() {
    let list = builtin_descriptors().unwrap();
    assert_eq!(list.len(), 7);
    let mut reg = InMemoryRegistry::new();
    for d in list {
        assert_eq!(d.license.gpl3_compat, LicenseStatus::Compatible, "{}", d.adapter_id);
        let id = d.adapter_id.clone();
        let worker = d.kind.is_worker();
        if let Some(protocol) = d.worker_protocol {
            assert!((1..=5).contains(&protocol), "{id} worker_protocol {protocol}");
        }
        reg.register(d).unwrap();
        reg.advance_license_check(&id).unwrap();
        assert_eq!(reg.get(&id).unwrap().state, AdapterState::LicenseChecked);
        reg.mark_installed(&id).unwrap();
        reg.record_health_check(&id, true, "ok").unwrap();
        if worker {
            let err = reg.enable(&id).unwrap_err();
            assert_eq!(err.code(), "ADAPTER_APPROVAL_REQUIRED");
            assert_eq!(reg.get(&id).unwrap().state, AdapterState::AwaitingApproval);
            reg.approve_worker(&id).unwrap();
        } else {
            reg.enable(&id).unwrap();
        }
        assert_eq!(reg.get(&id).unwrap().state, AdapterState::Enabled);
    }
}

#[test]
fn ar_ac_04_every_transition_records_deterministic_hash() {
    let mut reg = InMemoryRegistry::new();
    bring_to_health(&mut reg, "native.sample");
    reg.enable("native.sample").unwrap();
    reg.disable("native.sample").unwrap();
    assert!(!reg.audit_log().is_empty());
    for event in reg.audit_log() {
        assert_eq!(event.canonical_hash.len(), 64);
        assert_eq!(hash_event(event).unwrap(), event.canonical_hash);
        let again = hash_event(event).unwrap();
        assert_eq!(again, event.canonical_hash);
    }
}

#[test]
fn ar_ac_06_in_memory_without_db_candidates_enabled_by_priority() {
    let mut reg = InMemoryRegistry::new();
    let low = parse_descriptor_toml(&sample_toml("native.low", "Compatible", 40)).unwrap();
    let high = parse_descriptor_toml(&sample_toml("native.high", "Compatible", 10)).unwrap();
    let disabled = parse_descriptor_toml(&sample_toml("native.off", "Compatible", 5)).unwrap();
    for d in [low, high, disabled] {
        let id = d.adapter_id.clone();
        reg.register(d).unwrap();
        reg.advance_license_check(&id).unwrap();
        reg.mark_installed(&id).unwrap();
        reg.record_health_check(&id, true, "ok").unwrap();
        reg.enable(&id).unwrap();
    }
    reg.disable("native.off").unwrap();
    let cands = reg.candidates_for_capability("video.decode");
    let ids: Vec<_> = cands.iter().map(|r| r.descriptor.adapter_id.as_str()).collect();
    assert_eq!(ids, ["native.high", "native.low"]);
    assert!(cands.iter().all(|r| r.state == AdapterState::Enabled));
}

#[test]
fn load_builtin_works_without_a_database() {
    let mut reg = InMemoryRegistry::new();
    reg.load_builtin().unwrap();
    assert_eq!(reg.list().len(), 7);
    for rec in reg.list() {
        assert_eq!(rec.state, AdapterState::HealthChecked);
        assert_eq!(rec.descriptor.license.gpl3_compat, LicenseStatus::Compatible);
    }
}

#[test]
fn enable_from_declared_is_rejected() {
    let mut reg = InMemoryRegistry::new();
    let d = parse_descriptor_toml(&sample_toml("native.sample", "Compatible", 10)).unwrap();
    reg.register(d).unwrap();
    let err = reg.enable("native.sample").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_INVALID_TRANSITION");
}

#[test]
fn disabled_cannot_jump_directly_to_enabled() {
    let mut reg = InMemoryRegistry::new();
    bring_to_health(&mut reg, "native.sample");
    reg.enable("native.sample").unwrap();
    reg.disable("native.sample").unwrap();
    let err = reg.enable("native.sample").unwrap_err();
    assert_eq!(err.code(), "ADAPTER_ENABLE_REFUSED");
    assert_eq!(reg.get("native.sample").unwrap().state, AdapterState::Disabled);
}

#[test]
fn unused_error_variants_keep_stable_codes() {
    assert_eq!(AdapterError::DependencyMissing("ffmpeg".into()).code(), "ADAPTER_DEPENDENCY_MISSING");
    assert_eq!(AdapterError::HandshakeMismatch("caps".into()).code(), "ADAPTER_HANDSHAKE_MISMATCH");
    assert_eq!(AdapterError::Unhealthy("timeout".into()).code(), "ADAPTER_UNHEALTHY");
    assert_eq!(AdapterError::Cancelled("health".into()).code(), "ADAPTER_CANCELLED");
    assert_eq!(AdapterError::NotFound("missing".into()).code(), "ADAPTER_NOT_FOUND");
}
