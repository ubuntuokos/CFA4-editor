use crate::{Error, SCHEMA_VERSION};
use serde_json::Value;

/// One step lifting a manifest from version `n` to `n + 1`; the version-1 samples stay in `tests/examples/`.
type Step = fn(Value) -> Result<Value, Error>;
const STEPS: &[(u32, Step)] = &[(1, step_1_to_2), (2, step_2_to_3)];

/// Version 1 had one payload for the whole set: it becomes the single `textures` entry covering all sources.
/// A value that is not an object, or lacks the version-1 payload fields, is left for the strict parse to refuse.
fn step_1_to_2(mut value: Value) -> Result<Value, Error> {
    if let Some(obj) = value.as_object_mut() {
        if let (Some(uri), Some(hash)) = (obj.get("payload_uri").cloned(), obj.get("payload_hash").cloned()) {
            let entry = serde_json::json!({ "covers_all_sources": true, "format": "payload", "payload_uri": uri, "payload_hash": hash });
            obj.insert("textures".to_owned(), Value::Array(vec![entry]));
        }
        obj.insert("schema_version".to_owned(), Value::from(2));
    }
    Ok(value)
}

/// Version 3 only adds optional fields (`fallback_variants[].source_index`, `textures[].role`): a version 2
/// manifest is valid unchanged, its fallbacks cover the whole set.
fn step_2_to_3(mut value: Value) -> Result<Value, Error> {
    if let Some(obj) = value.as_object_mut() {
        obj.insert("schema_version".to_owned(), Value::from(3));
    }
    Ok(value)
}

/// Lifts a manifest of any known older version to [`SCHEMA_VERSION`]. A missing, zero or newer
/// version is an error, never a guess; the loop is bounded by the number of versions.
pub fn migrate_to_current(mut value: Value) -> Result<Value, Error> {
    for _ in 0..=SCHEMA_VERSION {
        let found = value.get("schema_version").and_then(Value::as_u64).filter(|v| *v >= 1).ok_or(Error::MissingVersion)?;
        if found > u64::from(SCHEMA_VERSION) {
            return Err(Error::UnsupportedVersion { found, supported: SCHEMA_VERSION });
        }
        if found == u64::from(SCHEMA_VERSION) {
            return Ok(value);
        }
        let step =
            STEPS.iter().find(|(from, _)| u64::from(*from) == found).map(|(_, s)| *s).ok_or(Error::UnsupportedVersion { found, supported: SCHEMA_VERSION })?;
        value = step(value)?;
    }
    Err(Error::MissingVersion)
}
