// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 the CFA4 contributors

//! AR-AC-02, AR-AC-03, AR-AC-04, AR-AC-06.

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
    assert_eq!(err.code(), "SchemaInvalid");
    let err = parse_descriptor_toml(
        r#"
schema_version = "cfa4.adapter/v1"
adapter_id = "native.rust-media"
unknown_field = true
"#,
    )
    .unwrap_err();
    assert_eq!(err.code(), "SchemaInvalid");
}

#[test]
fn ar_ac_02_unsupported_schema_version() {
    let text = sample_toml("native.sample", "Compatible", 10).replace("cfa4.adapter/v1", "cfa4.adapter/v0");
    let err = parse_descriptor_toml(&text).unwrap_err();
    assert_eq!(err, AdapterError::UnsupportedSchemaVersion("cfa4.adapter/v0".into()));
    assert_eq!(err.code(), "UnsupportedSchemaVersion");
}

#[test]
fn ar_ac_02_duplicate_adapter_id() {
    let mut reg = InMemoryRegistry::new();
    let d = parse_descriptor_toml(&sample_toml("native.sample", "Compatible", 10)).unwrap();
    reg.register(d.clone()).unwrap();
    let err = reg.register(d).unwrap_err();
    assert_eq!(err.code(), "DuplicateAdapterId");
}

#[test]
fn ar_ac_02_empty_capabilities_and_bad_semver() {
    let empty = sample_toml("native.sample", "Compatible", 10).replace("[[capabilities]]\nid = \"video.decode\"\nversion = 1\n", "");
    assert_eq!(parse_descriptor_toml(&empty).unwrap_err().code(), "EmptyCapabilities");

    let bad = sample_toml("native.sample", "Compatible", 10).replace("version = \"0.10.0\"", "version = \"not-semver\"");
    assert_eq!(parse_descriptor_toml(&bad).unwrap_err().code(), "InvalidSemVer");
}

#[test]
fn ar_ac_03_incompatible_never_enabled() {
    let mut reg = InMemoryRegistry::new();
    let d = parse_descriptor_toml(&sample_toml("native.bad-license", "Incompatible", 10)).unwrap();
    assert_eq!(d.license.gpl3_compat, LicenseStatus::Incompatible);
    reg.register(d).unwrap();
    let err = reg.advance_license_check("native.bad-license").unwrap_err();
    assert_eq!(err.code(), "LicenseIncompatible");
    assert_eq!(reg.get("native.bad-license").unwrap().state, AdapterState::Rejected);
    let err = reg.enable("native.bad-license").unwrap_err();
    assert_eq!(err.code(), "LicenseIncompatible");
    assert_ne!(reg.get("native.bad-license").unwrap().state, AdapterState::Enabled);
}

#[test]
fn ar_ac_03_pending_review_never_enabled() {
    let mut reg = InMemoryRegistry::new();
    let d = parse_descriptor_toml(&sample_toml("native.pending", "PendingReview", 10)).unwrap();
    reg.register(d).unwrap();
    let err = reg.advance_license_check("native.pending").unwrap_err();
    assert_eq!(err.code(), "LicensePendingReview");
    assert_eq!(reg.get("native.pending").unwrap().state, AdapterState::Rejected);
    let err = reg.enable("native.pending").unwrap_err();
    assert_eq!(err.code(), "LicensePendingReview");
    assert_ne!(reg.get("native.pending").unwrap().state, AdapterState::Enabled);
}

#[test]
fn builtin_descriptors_parse_validate_and_pass_compatible_gate() {
    let list = builtin_descriptors().unwrap();
    assert_eq!(list.len(), 7);
    let mut reg = InMemoryRegistry::new();
    for d in list {
        assert_eq!(d.license.gpl3_compat, LicenseStatus::Compatible, "{}", d.adapter_id);
        let id = d.adapter_id.clone();
        reg.register(d).unwrap();
        reg.advance_license_check(&id).unwrap();
        assert_eq!(reg.get(&id).unwrap().state, AdapterState::LicenseChecked);
        reg.mark_installed(&id).unwrap();
        reg.record_health_check(&id, true, "ok").unwrap();
        reg.enable(&id).unwrap();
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
    assert_eq!(err.code(), "InvalidStateTransition");
}
