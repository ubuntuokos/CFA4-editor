//! `media.representations {item}`: a read-only view of the files that belong to one media item
//! (original, proxy, sidecars), built from what the project already records and from the
//! original's folder. Nothing is stored.
//!
//! Each state is its own field, so one doesn't hide another:
//! `availability` (`ok` | `offline` | `missing` | `access_denied`), `content`
//! (`unchanged` | `changed` | `unknown`, against the identity recorded at import) and `probe`
//! (`ok` | `error` with `probeError` | `notRun`).

use cfa4_project::{ItemId, MediaRef};
use serde_json::{Value, json};

use crate::commands::{CommandSpec, always, bad, u64_p};
use crate::media_browser::{Companion, Pairing, base_name, kind_of, parent};
use crate::relink::identity_of;
use crate::{Result, Session};

/// Can the file be read? Reads one byte: a file without read permission still has a size.
fn availability(s: &Session, path: &str) -> (&'static str, Option<String>) {
    let Ok(file) = s.media.follow(path) else { return ("missing", None) };
    let denied = |e: &std::io::Error| e.kind() == std::io::ErrorKind::PermissionDenied;
    match s.services.file_size(&file).and_then(|_| s.services.read_range(&file, 0, 1)) {
        Ok(_) => ("ok", Some(file)),
        Err(e) if denied(&e) => ("access_denied", None),
        Err(_) => ("missing", None),
    }
}

/// Files next to `path` that belong to it; none when the folder can't be listed.
fn sidecars(s: &Session, path: &str) -> Vec<Companion> {
    let (Some(dir), name) = (parent(path), base_name(path)) else { return Vec::new() };
    let Some(Ok(entries)) = s.services.list_entries(&dir) else { return Vec::new() };
    let pairing = Pairing::new(entries.iter().filter(|e| !e.is_dir).map(|e| e.name.as_str()));
    kind_of(&name).map(|kind| pairing.of(&dir, &name, kind)).unwrap_or_default()
}

fn representations(s: &mut Session, p: &Value) -> Result<Value> {
    const CMD: &str = "media.representations";
    let id = ItemId(u64_p(p, "item").ok_or_else(|| bad(CMD, "need `item`"))?);
    let it = s.project.item(id).ok_or_else(|| bad(CMD, format!("no item {}", id.0)))?;
    let m = it.as_media().ok_or_else(|| bad(CMD, format!("item {} is not media", id.0)))?;
    let name = it.name.clone();
    let MediaRef::File { path } = &m.media else {
        return Ok(json!({"item": id.0, "name": name, "original": null, "proxy": null, "sidecars": []}));
    };

    let (state, file) = availability(s, path);
    let mut content = "unknown";
    let mut probe = "notRun";
    let mut probe_error = None;
    if let Some(file) = &file {
        if let (Some(want), Ok(have)) = (m.identity, identity_of(&*s.services, file)) {
            content = if want == have { "unchanged" } else { "changed" };
        }
        match s.media.probe_file(file, &*s.services) {
            Ok(_) => probe = "ok",
            Err(e) => {
                probe = "error";
                probe_error = Some(e.to_string());
            }
        }
    }
    let original = json!({
        "path": path,
        // made offline on purpose wins over what the file system says
        "availability": if m.offline { "offline" } else { state },
        "content": content,
        "probe": probe,
        "probeError": probe_error,
        "identity": m.identity,
    });
    let proxy = match &m.proxy {
        Some(MediaRef::File { path }) => json!({"path": path, "availability": availability(s, path).0, "stale": m.proxy_is_stale()}),
        _ => Value::Null,
    };
    Ok(json!({"item": id.0, "name": name, "original": original, "proxy": proxy, "sidecars": sidecars(s, path)}))
}

pub(crate) fn commands() -> Vec<CommandSpec> {
    vec![CommandSpec {
        id: "media.representations",
        label: "Media Representations",
        menu: &[],
        shortcut: None,
        params: r#"{"item":id}"#,
        enabled: always,
        run: representations,
        journal: false,
    }]
}
