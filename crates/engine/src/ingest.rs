//! Ingest commands (`ingest.*`, plan CFA4-TV-INGEST-RUNDOWN-001, IN-3): `ingest.verify` recomputes
//! the BLAKE3 digest of a recorded file and compares it with the one the recorder computed while
//! writing (`digestSource: "writer"`). Read-only: the file is never touched.
//!
//! The command runs in the calling thread and reads the file in 1 MiB chunks through
//! [`crate::Services::read_range`]; a GUI that verifies large files runs it in a background job.

use serde_json::{Value, json};

use cfa4_ingest::{Digest, DigestSource, Verdict, verify_ranges};

use crate::commands::{CommandSpec, always, bad, str_p, u64_p};
use crate::{EngineError, Result, Session};

fn verify(s: &mut Session, p: &Value) -> Result<Value> {
    let cmd = "ingest.verify";
    let path = str_p(p, "path").ok_or_else(|| bad(cmd, "need `path` (the recorded file)"))?;
    let d = p.get("digest").ok_or_else(|| bad(cmd, "need `digest` ({\"hex\":..., \"bytes\":...})"))?;
    let hex = str_p(d, "hex").ok_or_else(|| bad(cmd, "`digest.hex` is required"))?;
    let bytes = u64_p(d, "bytes").ok_or_else(|| bad(cmd, "`digest.bytes` is required"))?;
    if let Some(a) = str_p(d, "algorithm")
        && !a.eq_ignore_ascii_case("blake3")
    {
        return Err(bad(cmd, format!("digest algorithm {a:?} is not supported (blake3 only)")));
    }
    if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(bad(cmd, "`digest.hex` must be 64 hex digits"));
    }
    let expected = Digest { algorithm: "blake3".into(), hex: hex.to_ascii_lowercase(), bytes, source: DigestSource::Writer };
    let size = s.services.file_size(path).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    let services = s.services.clone();
    let (verdict, actual) =
        verify_ranges(size, |off, len| services.read_range(path, off, len), &expected).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
    let (name, ok) = match &verdict {
        Verdict::Match => ("match", true),
        Verdict::Mismatch => ("mismatch", false),
        Verdict::LengthDiffers { .. } => ("lengthDiffers", false),
    };
    Ok(json!({"path": path, "ok": ok, "verdict": name, "verdictDetail": verdict, "expected": expected, "actual": actual}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "ingest.verify",
        label: "Verify Recording Integrity",
        menu: &[],
        shortcut: None,
        params: r#"{"path":str,"digest":{"hex":str,"bytes":u64,"algorithm":"blake3"?}}"#,
        enabled: always,
        run: verify,
        journal: false,
    }]
}
