//! CAR-API-002: the vendored worker protocol has the version of the SDK.

use super::{Recorder, blocked, not_applicable};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

const VENDORED: &str = "vendor/cfa4-sdk/cfa4-ai-protocol/src/lib.rs";
const ORIGINAL: &str = "crates/cfa4-ai-protocol/src/lib.rs";

fn version(text: &str) -> Option<u32> {
    text.lines().find_map(|l| l.trim().strip_prefix("pub const PROTOCOL_VERSION: u32 =")).and_then(|v| v.trim().trim_end_matches(';').parse().ok())
}

pub fn protocol_version(clone: &Clone, sdk: Option<&Clone>, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    if !clone.has(VENDORED) {
        return Ok(not_applicable("the repository vendors no worker protocol"));
    }
    let Some(sdk) = sdk else {
        return Ok(blocked(Reason::NoAccess, "there is no local clone of CFA4-sdk"));
    };
    let (Some(here), Some(there)) = (clone.text(VENDORED).as_deref().and_then(version), sdk.text(ORIGINAL).as_deref().and_then(version)) else {
        return Ok(blocked(Reason::Partial, "cannot read PROTOCOL_VERSION"));
    };
    let problems: Vec<String> = if here == there { Vec::new() } else { vec![format!("vendored version {here}, SDK version {there}")] };
    let checked = format!("vendored {here}; SDK {there} at {}", sdk.head);
    rec.verdict("report", &clone.source(), &checked, &problems, VENDORED)
}
