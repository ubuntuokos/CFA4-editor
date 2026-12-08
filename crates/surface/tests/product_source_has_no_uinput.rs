//! Guard for CFA4-CONTROL-SURFACE-GESTURE-001 GDR-23 (MG7 plan 3.11, decision 6/13): the
//! product never creates input events through the kernel's user-level input device. A local,
//! optional test helper may (D12), but only under `tests/` or `scripts/`.
//!
//! The test fails when the word `uinput` (any case, as a whole word: not part of a longer
//! identifier) appears in a product source file, `crates/*/src/**` or `apps/*/src/**`. Longer
//! identifiers such as `GpuInputParams` or the catalog's `UserspaceUinput` (a third-party
//! driver's path, not CFA4's) are not the word.

use std::path::{Path, PathBuf};

const WORD: &str = "uinput";

/// Whether `text` contains [`WORD`] as a whole word, ignoring case.
fn has_word(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut from = 0;
    while let Some(i) = lower.get(from..).and_then(|s| s.find(WORD)) {
        let start = from + i;
        let end = start + WORD.len();
        let before = start.checked_sub(1).and_then(|j| bytes.get(j)).is_some_and(|b| is_word(*b));
        let after = bytes.get(end).is_some_and(|b| is_word(*b));
        if !before && !after {
            return true;
        }
        from = end;
    }
    false
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn product_sources() -> Vec<PathBuf> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut out = Vec::new();
    for group in ["crates", "apps"] {
        let Ok(members) = std::fs::read_dir(root.join(group)) else { continue };
        for member in members.flatten() {
            files(&member.path().join("src"), &mut out);
        }
    }
    out
}

#[test]
fn the_word_matcher_finds_the_word_only() {
    for yes in ["/dev/uinput", "uinput", "open(\"/dev/uinput\")", "a uinput device", "(Uinput)", "UINPUT version 5"] {
        assert!(has_word(yes), "{yes}");
    }
    for no in ["GpuInputParams", "UserspaceUinput", "userspace_uinput", "uinputs", "uinput2", "input", ""] {
        assert!(!has_word(no), "{no}");
    }
}

#[test]
fn no_product_source_names_uinput() {
    let sources = product_sources();
    assert!(sources.len() > 100, "the product sources were found ({} files)", sources.len());
    assert!(sources.iter().any(|p| p.ends_with("crates/surface/src/pointer_in.rs")), "the evdev mouse decoder is scanned");
    let hits: Vec<String> = sources
        .iter()
        .filter_map(|p| {
            let text = std::fs::read(p).ok()?;
            let text = String::from_utf8_lossy(&text);
            text.lines().enumerate().find(|(_, l)| has_word(l)).map(|(n, l)| format!("{}:{}: {}", p.display(), n + 1, l.trim()))
        })
        .collect();
    assert!(hits.is_empty(), "GDR-23: the product must not use uinput (MG7 6/13; a test helper belongs under tests/ or scripts/):\n{}", hits.join("\n"));
}
