use super::*;
use cfa4_texture_model::{BackendKind, ChannelSemantic};
use std::collections::BTreeSet;

fn desc() -> BackendDescriptor {
    BackendDescriptor {
        id: "nntc".into(),
        version: "8e1864079ce4".into(),
        kind: BackendKind::Neural,
        maturity: Maturity::Stable,
        licence: LicenceInfo { spdx: "Apache-2.0".into(), distribution: Distribution::Bundled },
        channels: vec![ChannelSemantic::BaseColor, ChannelSemantic::Normal],
        max_dimension: 8192,
        required_gpu_features: vec!["shader-f16".into()],
        optional_gpu_features: vec!["subgroups".into()],
        verified_on: vec![GpuVendor::Nvidia],
        runtime_available: true,
    }
}

fn dev(vendor: GpuVendor, features: &[&str]) -> DeviceCaps {
    DeviceCaps { vendor, features: features.iter().map(|s| (*s).to_string()).collect::<BTreeSet<_>>() }
}

#[test]
fn verified_vendor_with_all_features_is_supported() {
    assert_eq!(evaluate(&desc(), Some(&dev(GpuVendor::Nvidia, &["shader-f16", "subgroups"]))), Status::Supported);
}

#[test]
fn unverified_vendor_is_never_supported() {
    // The D9 rule: Intel and AMD stay experimental until a real-hardware test lists them.
    for v in [GpuVendor::Intel, GpuVendor::Amd, GpuVendor::Other] {
        assert_eq!(evaluate(&desc(), Some(&dev(v, &["shader-f16", "subgroups"]))), Status::Experimental, "{v:?}");
    }
    let mut d = desc();
    d.verified_on.push(GpuVendor::Intel);
    assert_eq!(evaluate(&d, Some(&dev(GpuVendor::Intel, &["shader-f16", "subgroups"]))), Status::Supported);
}

#[test]
fn missing_required_feature_is_unsupported_and_missing_optional_is_limited() {
    assert_eq!(evaluate(&desc(), Some(&dev(GpuVendor::Nvidia, &["subgroups"]))), Status::Unsupported);
    assert_eq!(evaluate(&desc(), Some(&dev(GpuVendor::Nvidia, &["shader-f16"]))), Status::SupportedWithLimitations);
}

#[test]
fn licence_block_outranks_everything_then_runtime_block() {
    let mut d = desc();
    d.licence.distribution = Distribution::Prohibited;
    d.runtime_available = false;
    assert_eq!(evaluate(&d, Some(&dev(GpuVendor::Nvidia, &["shader-f16"]))), Status::BlockedLicense);
    d.licence.distribution = Distribution::Bundled;
    assert_eq!(evaluate(&d, Some(&dev(GpuVendor::Nvidia, &["shader-f16"]))), Status::BlockedRuntime);
}

#[test]
fn experimental_maturity_caps_the_status() {
    let mut d = desc();
    d.maturity = Maturity::Experimental;
    assert_eq!(evaluate(&d, Some(&dev(GpuVendor::Nvidia, &["shader-f16", "subgroups"]))), Status::Experimental);
}

#[test]
fn a_cpu_only_backend_needs_no_device() {
    let mut d = desc();
    d.kind = BackendKind::Conventional;
    d.required_gpu_features.clear();
    assert_eq!(evaluate(&d, None), Status::Supported);
    assert_eq!(evaluate(&desc(), None), Status::Unsupported);
}

#[test]
fn error_codes_say_what_a_retry_can_fix() {
    assert!(BackendErrorCode::Timeout.is_retryable());
    assert!(!BackendErrorCode::LicenseBlocked.is_retryable());
    assert!(!BackendErrorCode::InvalidInput.is_retryable());
    let e = BackendError::new(BackendErrorCode::ToolFailed, "exit 3");
    assert_eq!(e.to_string(), "ToolFailed: exit 3");
}

#[test]
fn descriptor_round_trips_through_json() {
    let d = desc();
    let json = serde_json::to_string(&d).expect("serialise");
    assert_eq!(serde_json::from_str::<BackendDescriptor>(&json).expect("parse"), d);
}
