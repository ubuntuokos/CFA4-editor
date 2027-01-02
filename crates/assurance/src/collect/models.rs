//! CAR-MODEL-*: no model weights in the repository; pinned models name hash and licence (R4.7).

use std::collections::BTreeSet;

use super::{Recorder, blocked, not_applicable, not_tested};
use crate::repo::Clone;
use crate::{AssuranceError, Outcome, Reason};

const WEIGHTS: &[&str] = &[".safetensors", ".gguf", ".onnx", ".pt", ".pth", ".ckpt", ".tflite", ".engine", ".mlmodel"];

/// CAR-MODEL-001: a weight file in the repository fails. The packages are examined with the
/// packaging audit, so a clean repository alone is not a pass.
pub fn no_weights(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let found: Vec<String> = clone.files().filter(|f| WEIGHTS.iter().any(|w| f.to_ascii_lowercase().ends_with(w))).map(str::to_owned).collect();
    if found.is_empty() {
        return Ok(not_tested(Reason::NotImplemented, "no weight file in the repository; the packages are not examined yet"));
    }
    rec.verdict("report", &clone.source(), "committed files", &found, "model files")
}

/// CAR-MODEL-002: a source file that pins a model download names a SHA-256 and a licence.
pub fn pinned(clone: &Clone, rec: Recorder<'_>) -> Result<Outcome, AssuranceError> {
    let Some(found) = clone.grep(r"huggingface\.co/", &["crates/*.rs", "python/*.py"]) else {
        return Ok(blocked(Reason::Partial, "git cannot search the clone"));
    };
    let files: BTreeSet<&str> = found.iter().map(|(path, ..)| path.as_str()).filter(|p| !p.split('/').any(|s| s == "tests")).collect();
    if files.is_empty() {
        return Ok(not_applicable("no pinned model download"));
    }
    let mut problems = Vec::new();
    for path in &files {
        let text = clone.text(path).unwrap_or_default().to_ascii_lowercase();
        if !text.contains("sha256") {
            problems.push(format!("{path}: no SHA-256"));
        }
        if !["licen", "apache", "mit "].iter().any(|w| text.contains(w)) {
            problems.push(format!("{path}: no licence"));
        }
    }
    if problems.is_empty() {
        let list = files.into_iter().collect::<Vec<_>>().join(", ");
        return Ok(not_tested(Reason::ManualReview, format!("hash and licence are named in {list}; that each model has its own needs a person")));
    }
    rec.verdict("report", &clone.source(), "files with a model download", &problems, "pinned models")
}
