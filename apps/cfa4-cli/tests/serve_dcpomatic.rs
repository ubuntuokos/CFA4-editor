//! CFA4-DCPOMATIC-002 K7: the DCP-o-matic commands through a real `cfa4-cli serve`, the process the
//! Qt GUI talks to, with fake tools (shell scripts). The tools, the content and the output are all
//! outside any project folder, as when the user picks them in the Export or Publish window. The
//! engine's self-confinement (CFA4-SECURITY-001 B3) must leave this way open.

use std::io::{BufRead as _, BufReader, Write as _};
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

/// Removes the test's folder, also when an assertion fails.
struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn script(p: &Path, body: &str) {
    std::fs::write(p, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The three programs `dcpomatic.makeDcp` needs. `_create` reads the content (its last argument)
/// into the film folder and `_cli` writes a DCP folder, so a denied read or write fails the run.
fn fake_tools(bin: &Path) {
    std::fs::create_dir_all(bin).unwrap();
    script(
        &bin.join("dcpomatic2_create"),
        r#"set -e
out=""; prev=""
for a in "$@"; do if [ "$prev" = "--output" ]; then out="$a"; fi; prev="$a"; last="$a"; done
mkdir -p "$out"
cat "$last" > "$out/content.copy"
echo '<?xml version="1.0" encoding="UTF-8"?><Metadata><NameLanguage>en-US</NameLanguage><AudioLanguage>en-US</AudioLanguage></Metadata>' > "$out/metadata.xml""#,
    );
    script(
        &bin.join("dcpomatic2_cli"),
        r#"if [ "$1" = "--version" ]; then echo "dcpomatic version 2.18.51 0123abcd"; exit 0; fi
set -e
for a in "$@"; do film="$a"; done
"$(dirname "$0")/dcpomatic2_openssl"
mkdir -p "$film/Test_DCP"
echo '<AssetMap/>' > "$film/Test_DCP/ASSETMAP.xml""#,
    );
    script(&bin.join("dcpomatic2_openssl"), "exit 0");
}

/// Sends the requests to one `cfa4-cli serve` and returns the reply to each, by id.
fn serve(root: &Path, requests: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cfa4-cli"))
        .arg("serve")
        .env("CFA4_DCPOMATIC_BIN_DIR", root.join("tools"))
        .env("CFA4_DATA_DIR", root.join("data"))
        .env("HOME", root.join("home"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    let mut lines = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut replies = Vec::new();
    for r in requests {
        writeln!(stdin, "{r}").unwrap();
        // events may come in between; the reply carries the request's id
        let reply = lines.by_ref().map_while(Result::ok).filter_map(|l| serde_json::from_str::<Value>(&l).ok()).find(|v| v["id"] == r["id"]);
        replies.push(reply.expect("serve answers every request"));
    }
    drop(stdin);
    child.wait().unwrap();
    replies
}

#[test]
fn dcpomatic_works_through_serve_with_files_outside_the_project() {
    let root = Dir(std::env::temp_dir().join(format!("cfa4-serve-dcpomatic-{}", std::process::id())));
    let _ = std::fs::remove_dir_all(&root.0);
    for d in ["data", "home", "footage", "delivery"] {
        std::fs::create_dir_all(root.0.join(d)).unwrap();
    }
    fake_tools(&root.0.join("tools"));
    let content = root.0.join("footage/master.mov");
    std::fs::write(&content, b"not a real movie; the fake tool only copies it").unwrap();
    let film = root.0.join("delivery/film");
    let execute = |id: u32, command: &str, params: Value| json!({"id": id, "method": "engine.execute", "params": {"command": command, "params": params}});
    let replies = serve(
        &root.0,
        &[
            execute(1, "dcpomatic.status", json!({})),
            execute(
                2,
                "dcpomatic.makeDcp",
                json!({"content": [content], "output": film, "name": "Test", "audioLanguage": "hu-HU", "configDir": root.0.join("home/config"), "wait": true}),
            ),
        ],
    );
    let status = replies[0].to_string();
    assert!(status.contains(r#""available":true"#) && status.contains("2.18.51"), "dcpomatic.status: {status}");
    let made = &replies[1];
    assert!(made["ok"] == true, "dcpomatic.makeDcp: {made}");
    assert!(film.join("Test_DCP/ASSETMAP.xml").is_file(), "the DCP is in the chosen folder: {made}");
    assert_eq!(std::fs::read(film.join("content.copy")).unwrap(), std::fs::read(&content).unwrap(), "the tool read the content");
    let metadata = std::fs::read_to_string(film.join("metadata.xml")).unwrap();
    assert!(metadata.contains("<AudioLanguage>hu-HU</AudioLanguage>"), "{metadata}");
}
