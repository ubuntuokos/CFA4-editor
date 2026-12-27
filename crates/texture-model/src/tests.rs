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
        ViolationCode::Inconsistent,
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
    assert!(matches!(migrate_to_current(serde_json::json!({"schema_version": 99})), Err(Error::UnsupportedVersion { found: 99, supported: 3 })));
    assert!(migrate_to_current(serde_json::json!({"schema_version": 2})).is_ok());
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
        serde_json::from_slice(&std::fs::read(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("schema/texture-manifest-3.schema.json")).expect("schema"))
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
    let tprops = schema["properties"]["textures"]["items"]["properties"].as_object().expect("textures properties");
    for t in sample["textures"].as_array().expect("textures") {
        for key in t.as_object().expect("texture").keys() {
            assert!(tprops.contains_key(key), "schema lacks textures/{key}");
        }
    }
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

#[test]
fn a_version_1_manifest_is_migrated_to_one_whole_set_payload() {
    let v1 = std::fs::read(dir("v1").join("conventional-ktx2.json")).expect("v1 sample");
    let m = Manifest::from_json(&v1).expect("migrated");
    assert_eq!(m.schema_version, 3);
    assert_eq!(m.textures.len(), 1);
    assert!(m.textures[0].covers_all_sources && m.textures[0].source_index.is_none());
    assert_eq!((m.textures[0].payload_uri.as_str(), m.textures[0].payload_hash.as_str()), (m.payload_uri.as_str(), m.payload_hash.as_str()));
    // Written again it is a version 3 manifest that parses without migration.
    let json = m.to_json().expect("write");
    assert!(json.contains("\"schema_version\": 3"));
    assert_eq!(Manifest::from_json(json.as_bytes()).expect("reparse"), m);
    // A version 1 manifest without payload fields is refused by the strict parse, not guessed.
    let bad = br#"{"schema_version":1}"#;
    assert!(Manifest::from_json(bad).is_err());
}

#[test]
fn a_conventional_manifest_may_carry_one_payload_per_source() {
    let bytes = std::fs::read(dir("valid").join("conventional-per-texture.json")).expect("sample");
    let m = Manifest::from_json(&bytes).expect("valid");
    assert_eq!(m.textures.len(), 3);
    assert!(m.textures.iter().enumerate().all(|(i, t)| t.source_index == u32::try_from(i).ok() && !t.covers_all_sources));
}

#[test]
fn texture_rules_are_checked_on_the_struct() {
    let mut m = Manifest::from_json(&std::fs::read(dir("valid").join("conventional-per-texture.json")).expect("sample")).expect("valid");
    let first = m.textures[0].clone();
    // both selectors set, neither set
    m.textures[0].covers_all_sources = true;
    assert!(m.validate().expect_err("both").has(ViolationCode::Inconsistent));
    m.textures[0] = first.clone();
    m.textures[0].source_index = None;
    assert!(m.validate().expect_err("none").has(ViolationCode::Inconsistent));
    // whole-set payload mixed with per-source ones
    m.textures[0] = TexturePayload { source_index: None, covers_all_sources: true, ..first.clone() };
    assert!(m.validate().expect_err("mixed").has(ViolationCode::Inconsistent));
    // a source with no payload
    m.textures[0] = first.clone();
    m.textures.truncate(2);
    assert!(m.validate().expect_err("uncovered").has(ViolationCode::Inconsistent));
    // the mirror must follow the first entry
    m.textures = vec![first.clone()];
    m.payload_hash = "e".repeat(64);
    assert!(m.validate().expect_err("mirror").has(ViolationCode::Inconsistent));
    // too many entries stay bounded
    m.payload_hash = first.payload_hash.clone();
    m.textures = vec![first; MAX_ITEMS + 100];
    let err = m.validate().expect_err("many");
    assert!(err.has(ViolationCode::Count) && err.violations().len() <= 64);
}

#[test]
fn a_neural_manifest_needs_exactly_one_whole_set_payload() {
    let mut m = valid();
    assert_eq!(m.textures.len(), 1);
    m.textures[0].covers_all_sources = false;
    m.textures[0].source_index = Some(0);
    assert!(m.validate().expect_err("neural per source").has(ViolationCode::Inconsistent));
}

#[test]
fn a_version_2_manifest_migrates_unchanged_and_its_fallbacks_cover_the_whole_set() {
    let v2 = std::fs::read(dir("v2").join("neural-nntc.json")).expect("v2 sample");
    let m = Manifest::from_json(&v2).expect("migrated");
    assert_eq!(m.schema_version, 3);
    assert!(m.fallback_variants.iter().all(|f| f.source_index.is_none()));
    assert!(m.textures.iter().all(|t| t.role.is_none()));
}

#[test]
fn a_neural_manifest_may_write_roled_files_and_one_fallback_per_source() {
    let m = Manifest::from_json(&std::fs::read(dir("valid").join("neural-nntc-v3.json")).expect("sample")).expect("valid");
    assert_eq!(m.textures.len(), 3);
    assert_eq!(m.fallback_variants.iter().filter_map(|f| f.source_index).collect::<Vec<_>>(), vec![0, 1, 2]);
    // A whole-set variant of one format cannot sit beside per-source variants of the same format.
    let mut bad = m.clone();
    bad.fallback_variants.push(FallbackVariant { source_index: None, ..bad.fallback_variants[0].clone() });
    assert!(bad.validate().expect_err("mixed").has(ViolationCode::Duplicate));
}
