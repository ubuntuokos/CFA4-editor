use super::*;
use proptest::prelude::*;
use std::path::PathBuf;

fn dir(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/examples").join(name)
}

fn samples(name: &str) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir(name)).expect("examples dir") {
        let p = e.expect("entry").path();
        out.push((p.file_stem().expect("stem").to_string_lossy().into_owned(), std::fs::read(&p).expect("read")));
    }
    out.sort();
    out
}

fn valid() -> Manifest {
    let bytes = std::fs::read(dir("valid").join("neural-nntc.json")).expect("sample");
    Manifest::from_json(&bytes).expect("valid sample")
}

#[test]
fn every_valid_sample_is_accepted_and_round_trips_byte_for_byte() {
    let all = samples("valid");
    assert!(all.len() >= 3);
    for (name, bytes) in all {
        let m = Manifest::from_json(&bytes).unwrap_or_else(|e| panic!("{name}: {e}"));
        let json = m.to_json().expect("serialise");
        let again = Manifest::from_json(json.as_bytes()).expect("reparse");
        assert_eq!(m, again, "{name}");
        assert_eq!(json, again.to_json().expect("serialise 2"), "{name}: output is not deterministic");
    }
}

#[test]
fn every_invalid_sample_is_rejected_with_the_rule_its_name_states() {
    let all = samples("invalid");
    assert!(all.len() >= 30);
    for (name, bytes) in all {
        let err = Manifest::from_json(&bytes).expect_err(&name);
        let kind = name.split('-').next().unwrap_or_default();
        match kind {
            "version" => assert!(matches!(err, Error::UnsupportedVersion { .. } | Error::MissingVersion), "{name}: {err}"),
            "json" => assert!(matches!(err, Error::Json(_)), "{name}: {err}"),
            code => {
                let hit = err.violations().iter().any(|v| v.code.as_str() == code);
                assert!(hit, "{name}: expected rule {code}, got {err}");
            }
        }
    }
}

#[test]
fn every_rule_has_an_invalid_sample_or_a_unit_test() {
    let names: Vec<String> = samples("invalid").into_iter().map(|(n, _)| n).collect();
    for code in [
        ViolationCode::BadId,
        ViolationCode::BadHash,
        ViolationCode::BadUri,
        ViolationCode::BadText,
        ViolationCode::Count,
        ViolationCode::Dimension,
        ViolationCode::Duplicate,
        ViolationCode::OutOfRange,
        ViolationCode::ColorSpace,
        ViolationCode::NormalConvention,
        ViolationCode::AlphaMode,
        ViolationCode::MipPolicy,
        ViolationCode::MissingFallback,
        ViolationCode::UnknownChannel,
    ] {
        assert!(names.iter().any(|n| n.starts_with(code.as_str())), "no invalid sample for {}", code.as_str());
    }
}

#[test]
fn schema_version_and_non_finite_rules_are_checked_on_the_struct() {
    let mut m = valid();
    m.schema_version = 7;
    assert!(m.validate().expect_err("version").has(ViolationCode::SchemaVersion));
    let mut m = valid();
    m.encoder_parameters.insert("bad".into(), ParamValue::Float(f64::NAN));
    assert!(m.validate().expect_err("nan").has(ViolationCode::NotFinite));
    let mut m = valid();
    m.quality_metrics.channels.entry(ChannelSemantic::BaseColor).or_default().psnr_db = Some(f64::INFINITY);
    assert!(m.validate().expect_err("inf").has(ViolationCode::NotFinite));
    // An invalid manifest is never written.
    assert!(m.to_json().is_err());
}

#[test]
fn migration_refuses_future_missing_and_zero_versions() {
    for v in [serde_json::json!({}), serde_json::json!({"schema_version": 0}), serde_json::json!({"schema_version": "1"}), serde_json::json!(5)] {
        assert!(matches!(migrate_to_current(v), Err(Error::MissingVersion)));
    }
    assert!(matches!(migrate_to_current(serde_json::json!({"schema_version": 99})), Err(Error::UnsupportedVersion { found: 99, supported: 1 })));
    assert!(migrate_to_current(serde_json::json!({"schema_version": 1})).is_ok());
}

#[test]
fn size_limit_applies_before_parsing() {
    let big = vec![b' '; MAX_MANIFEST_BYTES + 1];
    assert!(matches!(Manifest::from_json(&big), Err(Error::TooLarge { .. })));
}

#[test]
fn deep_nesting_is_an_error_not_a_stack_overflow() {
    let mut s = String::from("{\"schema_version\":1,\"x\":");
    s.push_str(&"[".repeat(100_000));
    assert!(Manifest::from_json(s.as_bytes()).is_err());
}

#[test]
fn list_sizes_are_capped_and_the_report_is_bounded() {
    let mut m = valid();
    let first = m.source_assets[0].clone();
    m.source_assets = vec![first; MAX_ITEMS + 500];
    let err = m.validate().expect_err("too many");
    assert!(err.has(ViolationCode::Count));
    assert!(err.violations().len() <= 64);
}

#[test]
fn uri_and_hash_helpers() {
    assert!(is_safe_relative_uri("a/b/c.ktx2"));
    for bad in ["", "/a", "a//b", "a/./b", "a/../b", "a\\b", "c:x", "a\u{0}b", &"x".repeat(MAX_URI_BYTES + 1)] {
        assert!(!is_safe_relative_uri(bad), "{bad:?}");
    }
    assert!(is_sha256_hex(&"0".repeat(64)));
    assert!(!is_sha256_hex(&"A".repeat(64)));
    assert!(!is_sha256_hex(&"0".repeat(63)));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = Manifest::from_json(&bytes);
    }

    #[test]
    fn mutated_valid_manifests_never_panic(idx in 0usize..4096, byte in any::<u8>(), cut in 0usize..4096) {
        let mut bytes = std::fs::read(dir("valid").join("neural-nntc.json")).expect("sample");
        if let Some(b) = bytes.get_mut(idx) { *b = byte; }
        bytes.truncate(cut.max(1));
        let _ = Manifest::from_json(&bytes);
    }
}

#[test]
fn the_json_schema_names_exactly_the_manifest_fields_and_enums() {
    let schema: serde_json::Value =
        serde_json::from_slice(&std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("schema/texture-manifest-1.schema.json")).expect("schema"))
            .expect("json");
    let sample: serde_json::Value = serde_json::from_str(&valid().to_json().expect("json")).expect("json");
    let props = schema["properties"].as_object().expect("properties");
    // Every field the Rust type writes is in the schema; every required field of the schema is written.
    for key in sample.as_object().expect("object").keys() {
        assert!(props.contains_key(key), "schema lacks {key}");
    }
    for key in schema["required"].as_array().expect("required") {
        assert!(sample.get(key.as_str().expect("str")).is_some(), "sample lacks required {key}");
    }
    assert_eq!(schema["properties"]["schema_version"]["const"], SCHEMA_VERSION);
    // Enum spellings: the schema and serde agree (a sample value of each is accepted by serde above;
    // here the schema's lists are compared with the Rust names).
    let enums = |p: &serde_json::Value| -> Vec<String> { p["enum"].as_array().expect("enum").iter().map(|v| v.as_str().expect("s").to_string()).collect() };
    let sem = enums(&schema["properties"]["channel_semantics"]["items"]["properties"]["semantic"]);
    for s in &sem {
        let m: ChannelSemantic = serde_json::from_value(serde_json::Value::String(s.clone())).expect("semantic spelled like serde");
        assert_eq!(serde_json::to_value(m).expect("v"), serde_json::Value::String(s.clone()));
    }
    assert_eq!(sem.len(), 8);
    let fb = enums(&schema["properties"]["fallback_variants"]["items"]["properties"]["format"]);
    for s in &fb {
        serde_json::from_value::<FallbackFormat>(serde_json::Value::String(s.clone())).expect("fallback spelled like serde");
    }
    assert_eq!(fb.len(), 10);
}
