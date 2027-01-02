//! AI models live in one folder (owner decision, 2027-01-02): `/opt/AI-modells/CFA4`, or
//! `CFA4_MODELS_DIR`. Nothing may put them anywhere else.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use cfa4_engine::transcript::{DEFAULT_MODELS_DIR, models_dir_from};

#[test]
fn the_default_is_the_owners_models_folder() {
    assert_eq!(DEFAULT_MODELS_DIR, "/opt/AI-modells/CFA4");
    assert_eq!(models_dir_from(None), PathBuf::from("/opt/AI-modells/CFA4"));
}

#[test]
fn only_an_absolute_override_is_taken() {
    assert_eq!(models_dir_from(Some(OsString::from("/tmp/m"))), PathBuf::from("/tmp/m"));
    for bad in ["", "relative/dir", "~/models"] {
        assert_eq!(models_dir_from(Some(OsString::from(bad))), PathBuf::from(DEFAULT_MODELS_DIR), "{bad:?}");
    }
}

fn sources(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name();
        let name = name.to_string_lossy();
        if p.is_dir() {
            if !matches!(&*name, "target" | ".git" | "node_modules" | ".venv" | "vendor") {
                sources(&p, out);
            }
        } else if matches!(p.extension().and_then(|x| x.to_str()), Some("rs" | "py" | "sh")) {
            out.push(p);
        }
    }
}

/// No code chooses its own model folder: the data-directory `models` join, the Hugging Face and
/// torch caches, and the model folder literal appear nowhere but in `transcript.rs`.
#[test]
fn no_other_code_picks_a_model_folder() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let forbidden: Vec<String> = [".join(\"models\")", "HF_HOME", "HUGGINGFACE_HUB_CACHE", "TRANSFORMERS_CACHE", "TORCH_HOME", ".cache/hugging", "AI-modells"]
        .map(str::to_owned)
        .to_vec();
    let mut files = Vec::new();
    for top in ["crates", "apps", "python", "scripts"] {
        sources(&root.join(top), &mut files);
    }
    assert!(files.len() > 100, "the scan found only {} files", files.len());
    let mut hits = Vec::new();
    for f in files {
        let rel = f.strip_prefix(&root).unwrap_or(&f).to_string_lossy().replace("../", "");
        if rel.ends_with("engine/src/transcript.rs") || rel.ends_with("engine/tests/models_dir.rs") || rel.contains("/tests/") || rel.contains("/tests.rs") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        for pat in &forbidden {
            if text.contains(pat.as_str()) {
                hits.push(format!("{rel}: {pat}"));
            }
        }
    }
    assert!(hits.is_empty(), "model folders must come from cfa4_engine::transcript::models_dir():\n{}", hits.join("\n"));
}
