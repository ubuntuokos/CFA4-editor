//! CFA4-LINUX-ONLY-001 F1a: the built-in key sets as Linux builds them, recorded before the
//! keyboard engine lost its platform dimension and compared byte for byte after it.
//!
//! Two sets of commands: the engine's own, and the engine's plus the commands the Qt GUI registers
//! (`main_window.py local_commands`, recorded in `shortcuts_snapshot/qt_commands.json`). For each,
//! the Premiere audit and, per built-in preset, every binding (context, canonical keys, command,
//! display text, effective chord), the conflicts and the panel overrides.
//!
//! Rewrite the snapshot (only when a change of the key sets is approved) with
//! `CFA4_BLESS=1 cargo test -p cfa4-engine shortcuts_snapshot_tests`.

use std::fmt::Write as _;
use std::path::PathBuf;

use crate::Session;
use crate::shortcuts::{BUILTIN_PRESETS, Binding, Chord, CommandInfo, Platform, Shortcuts};

// The only lines that follow the engine's API: everything below them is the same before and after.
fn audit(sc: &Shortcuts) -> Vec<Binding> {
    sc.audit_for(Platform::Linux)
}
fn builtin(sc: &Shortcuts, preset: &str) -> Vec<Binding> {
    sc.builtin_for(preset, Platform::Linux).unwrap()
}
fn conflicts(sc: &Shortcuts) -> Vec<(String, String, Vec<String>)> {
    sc.conflicts(Platform::Linux)
}
fn overrides(sc: &Shortcuts) -> Vec<(String, String, String, String)> {
    sc.overrides(Platform::Linux)
}
fn display(c: &Chord) -> String {
    c.display(Platform::Linux)
}
fn effective(c: &Chord) -> String {
    c.effective(Platform::Linux).canonical()
}

fn snapshot_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/shortcuts_snapshot/linux.txt")
}

fn qt_commands() -> Vec<CommandInfo> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/shortcuts_snapshot/qt_commands.json");
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    v.as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let menu: Vec<&str> = c["menu"].as_array().unwrap().iter().map(|m| m.as_str().unwrap()).collect();
            let key = c["shortcut"].as_str().filter(|k| !k.is_empty());
            CommandInfo::new(c["id"].as_str().unwrap(), c["label"].as_str().unwrap(), &menu, key)
        })
        .collect()
}

fn binding_line(out: &mut String, b: &Binding) {
    let ctx = b.panel.as_deref().unwrap_or(crate::shortcuts::APPLICATION);
    let (disp, eff) = match Chord::parse(&b.keys) {
        Ok(c) => (display(&c), effective(&c)),
        Err(e) => (format!("<{e}>"), String::new()),
    };
    writeln!(out, "{ctx}\t{}\t{}\t{disp}\t{eff}", b.keys, b.command).unwrap();
}

fn render(variant: &str, sc: &Shortcuts, out: &mut String) {
    let a = audit(sc);
    writeln!(out, "### {variant} / audit: {}", a.len()).unwrap();
    for b in &a {
        binding_line(out, b);
    }
    for preset in BUILTIN_PRESETS {
        let mut t = sc.clone();
        t.bindings = builtin(sc, preset);
        writeln!(out, "### {variant} / {preset}: {} bindings", t.bindings.len()).unwrap();
        for b in &t.bindings {
            binding_line(out, b);
        }
        let c = conflicts(&t);
        writeln!(out, "### {variant} / {preset}: {} conflicts", c.len()).unwrap();
        for (ctx, k, ids) in c {
            writeln!(out, "{ctx}\t{k}\t{}", ids.join(",")).unwrap();
        }
        let o = overrides(&t);
        writeln!(out, "### {variant} / {preset}: {} panel overrides", o.len()).unwrap();
        for (panel, k, cmd, app) in o {
            writeln!(out, "{panel}\t{k}\t{cmd}\t{app}").unwrap();
        }
    }
}

#[test]
fn builtin_key_sets_on_linux_match_the_snapshot() {
    let mut out = String::new();
    let engine = Session::default();
    render("engine", &engine.shortcuts, &mut out);
    let mut qt = Session::default();
    qt.shortcuts.register_external(qt_commands());
    render("engine+qt", &qt.shortcuts, &mut out);
    for l in out.lines().filter(|l| l.starts_with("### ")) {
        println!("{l}");
    }
    println!("snapshot: {} lines, {} bytes", out.lines().count(), out.len());
    let path = snapshot_path();
    if std::env::var_os("CFA4_BLESS").is_some() {
        std::fs::write(&path, &out).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).expect("shortcuts_snapshot/linux.txt (bless with CFA4_BLESS=1)");
    if want != out {
        let first = want.lines().zip(out.lines()).position(|(a, b)| a != b);
        let line = first.unwrap_or_else(|| want.lines().count().min(out.lines().count()));
        panic!(
            "the Linux key sets changed at line {}: want {:?}, got {:?} (lines: want {}, got {})",
            line + 1,
            want.lines().nth(line),
            out.lines().nth(line),
            want.lines().count(),
            out.lines().count()
        );
    }
    println!("snapshot identical: {}", path.display());
}
