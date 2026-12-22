use crate::{Error, SCHEMA_VERSION};
use serde_json::Value;

/// One step lifting a manifest from version `n` to `n + 1`. Empty while only version 1 exists; a
/// future version 2 adds `(1, step_1_to_2)` here and keeps the version-1 samples in `tests/examples/`.
type Step = fn(Value) -> Result<Value, Error>;
const STEPS: &[(u32, Step)] = &[];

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
