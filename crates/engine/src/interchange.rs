//! Interchange documents (CMX 3600 EDL, FCP7 XML, FCPXML, OTIO, AAF, OMF, and Kdenlive / Shotcut MLT XML on import) ↔ the session's project.

use std::path::Path;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use cfa4_interchange::{ExportOptions, Format, ImportOptions};
use cfa4_project::receipt::{ImportReceipt, ReceiptEntry};
use cfa4_project::{BinId, ItemId, ItemKind, MediaRef};

use crate::{EngineError, Result, Session};

/// The interchange format of a file, if it is one (by content, with the extension as a hint).
pub fn detect(path: &str, bytes: &[u8]) -> Option<Format> {
    let ext = std::path::Path::new(path).extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);
    if !matches!(ext.as_deref(), Some("edl" | "xml" | "fcpxml" | "otio" | "aaf" | "omf" | "omfi" | "kdenlive" | "mlt")) {
        return None;
    }
    cfa4_interchange::detect(bytes, ext.as_deref())
}

fn report_json(r: &cfa4_interchange::Report) -> Vec<String> {
    r.entries.iter().map(|e| if e.count > 1 { format!("{} (×{})", e.message, e.count) } else { e.message.clone() }).collect()
}

/// The report with its class, place and count, for the GUI's Import Report window (SC-5.5).
fn report_entries_json(r: &cfa4_interchange::Report, seqs: &[ItemId]) -> Vec<Value> {
    r.entries
        .iter()
        .map(|e| {
            json!({
                "level": format!("{:?}", e.level).to_ascii_lowercase(),
                "class": e.class.map(|c| c.name()),
                "message": e.message,
                "location": e.location,
                "count": e.count,
                // where to jump to: the imported sequence's item id, the track and the timeline position
                "target": e.target.and_then(|t| {
                    let seq = seqs.get(t.sequence)?;
                    Some(json!({
                        "sequence": seq.0,
                        "kind": if t.video { "video" } else { "audio" },
                        "track": t.track,
                        "time": t.time.0,
                    }))
                }),
            })
        })
        .collect()
}

/// Environment variable that turns receipt writing off (`0`); imports are otherwise unchanged.
const RECEIPT_ENV: &str = "CFA4_IMPORT_RECEIPT";

/// The most report entries one receipt keeps; the rest are counted in `omitted_entries`.
const MAX_RECEIPT_ENTRIES: usize = 10_000;

/// The document's dialect and the version of the application that wrote it, where it says so. Only
/// XML documents carry either; the other formats name neither.
fn source_info(bytes: &[u8], format: Format) -> (Option<String>, Option<String>) {
    if !matches!(format, Format::Mlt | Format::Fcp7Xml | Format::Fcpxml) {
        return (None, None);
    }
    let text = String::from_utf8_lossy(bytes);
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let Ok(doc) = roxmltree::Document::parse_with_options(text.trim_start_matches('\u{feff}'), options) else {
        return (None, None);
    };
    let root = doc.root_element();
    if format != Format::Mlt {
        return (root.attribute("version").map(|v| format!("{} {v}", root.tag_name().name())), None);
    }
    let property = |name: &str| {
        root.descendants()
            .find(|n| n.tag_name().name() == "property" && n.attribute("name") == Some(name))
            .and_then(|n| n.text())
            .map(str::trim)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    let has_prefix = |prefix: &str| root.descendants().any(|n| n.tag_name().name() == "property" && n.attribute("name").is_some_and(|a| a.starts_with(prefix)));
    // as the MLT reader decides it: Shotcut first
    let shotcut_title = root.attribute("title").and_then(|t| t.strip_prefix("Shotcut version")).map(str::trim);
    if shotcut_title.is_some() || has_prefix("shotcut") {
        (Some("shotcut".into()), shotcut_title.filter(|v| !v.is_empty()).map(str::to_string))
    } else if has_prefix("kdenlive:") {
        (Some("kdenlive".into()), property("kdenlive:docproperties.kdenliveversion"))
    } else {
        (Some("mlt".into()), None)
    }
}

/// The receipt of one import of `bytes` (CFA4-RENDER-INTEGRATION-PLAN-001 G-AM-5).
fn receipt(path: &str, bytes: &[u8], format: Format, report: &cfa4_interchange::Report, sequences: &[ItemId]) -> ImportReceipt {
    let (dialect, source_version) = source_info(bytes, format);
    ImportReceipt {
        file_name: Path::new(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        sha256: Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect(),
        format: format.name().to_string(),
        dialect,
        source_version,
        importer_version: env!("CARGO_PKG_VERSION").to_string(),
        sequences: sequences.to_vec(),
        entries: report
            .entries
            .iter()
            .take(MAX_RECEIPT_ENTRIES)
            .map(|e| ReceiptEntry {
                level: format!("{:?}", e.level).to_ascii_lowercase(),
                class: e.class.map(|c| c.name().to_string()),
                message: e.message.clone(),
                count: e.count,
                location: e.location.clone(),
            })
            .collect(),
        omitted_entries: report.entries.len().saturating_sub(MAX_RECEIPT_ENTRIES) as u64,
    }
}

/// `file.importReceipts {path?}`: the project's import receipts, also written to `path` as JSON.
pub fn receipts(s: &mut Session, p: &Value) -> Result<Value> {
    let receipts = serde_json::to_value(&s.project.import_receipts).map_err(|e| EngineError::Other(e.to_string()))?;
    let mut out = json!({ "receipts": receipts });
    match p.get("path") {
        None | Some(Value::Null) => {}
        Some(v) => {
            let path = v.as_str().ok_or_else(|| crate::commands::bad("file.importReceipts", "`path` is not a string".to_string()))?;
            let text = serde_json::to_vec_pretty(&out).map_err(|e| EngineError::Other(e.to_string()))?;
            s.services.write_file(path, &text).map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
            out["path"] = json!(path);
        }
    }
    Ok(out)
}

fn is_file_media(item: &cfa4_project::ProjectItem) -> bool {
    matches!(&item.kind, ItemKind::Media(m) if matches!(m.media, MediaRef::File { .. }))
}

/// Write embedded audio without replacing an occupied path; return the path used.
fn write_embedded_audio(s: &Session, path: &str, wav: &[u8]) -> Result<String> {
    let original = Path::new(path);
    let stem = original.file_stem().ok_or_else(|| EngineError::Other(format!("{path}: missing audio file name")))?;
    for number in 1..=1_000 {
        let candidate = if number == 1 {
            original.to_path_buf()
        } else {
            let mut name = stem.to_os_string();
            name.push(format!(" ({number})"));
            if let Some(extension) = original.extension() {
                name.push(".");
                name.push(extension);
            }
            original.with_file_name(name)
        };
        let candidate_text = candidate.to_string_lossy();
        match s.services.write_file_new(&candidate_text, wav) {
            Ok(()) => return Ok(candidate_text.into_owned()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(EngineError::Other(format!("{candidate_text}: {e}"))),
        }
    }
    Err(EngineError::Other(format!("{path}: no unused embedded-audio filename after 1000 attempts")))
}

/// Import a document: merge its bins, media and sequences into the project (one undo step), then
/// link each media file that exists on disk. Returns the new sequences. The document's items go
/// into `bin` (the Project panel's current bin, as for media files); the root when it is `None`
/// or no longer exists.
pub fn import(s: &mut Session, path: &str, bytes: &[u8], format: Format, bin: Option<BinId>) -> Result<Value> {
    let p = std::path::Path::new(path);
    let opts = ImportOptions {
        base_dir: p.parent().map(|d| d.to_string_lossy().to_string()),
        name: p.file_stem().map(|n| n.to_string_lossy().to_string()),
        ..Default::default()
    };
    let (fragment, report) = match format {
        // AAF / OMF may embed audio: write it next to the document (the media items point there)
        Format::Aaf | Format::Omf => {
            let r = if format == Format::Aaf { cfa4_interchange::aaf::import(bytes, &opts) } else { cfa4_interchange::omf::import(bytes, &opts) };
            let (mut fragment, extracted, report) = r.map_err(|e| EngineError::Other(format!("{path}: {e}")))?;
            for m in extracted {
                let media = fragment
                    .project
                    .item_mut(m.item)
                    .and_then(|item| item.as_media_mut())
                    .ok_or_else(|| EngineError::Other(format!("{}: embedded audio has no media item", m.path)))?;
                let written_path = write_embedded_audio(s, &m.path, &m.wav)?;
                if written_path != m.path {
                    media.media = MediaRef::File { path: written_path };
                }
            }
            (fragment, report)
        }
        _ => cfa4_interchange::import_with(bytes, format, &opts).map_err(|e| EngineError::Other(format!("{path}: {e}")))?,
    };
    for item in fragment.project.items.values() {
        if let ItemKind::Sequence(sequence) = &item.kind {
            sequence.settings.validate().map_err(|e| EngineError::Other(format!("{path}: invalid imported sequence settings: {e}")))?;
        }
    }
    let before: std::collections::HashSet<ItemId> = s.project.items.keys().copied().collect();
    let name = opts.name.clone().unwrap_or_else(|| format.name().to_string());
    let write_receipt = std::env::var_os(RECEIPT_ENV).is_none_or(|v| v != "0");
    let (seqs, sized) = s.edit(&format!("Import {name}"), |proj, _| {
        let (seqs, sized) = cfa4_interchange::merge_into_sized(proj, fragment, bin);
        // part of the import's undo step: undoing the import takes its receipt with it
        if write_receipt {
            proj.import_receipts.push(receipt(path, bytes, format, &report, &seqs));
        }
        // A document that sets only some Motion parameters leaves the others at their "auto"
        // (NaN) defaults. Resolve them as placing a clip does, for every format. A media file's
        // picture size is only what the document says so far (an EDL says nothing: the importer
        // assumes the sequence size), so its clips' anchors wait for Link Media below.
        proj.resolve_placed_auto_points(|seq| !before.contains(&seq), |source| !is_file_media(source));
        Ok((seqs, sized))
    })?;
    // Sequences whose size the document does not state take their first video clip's (OTIO-2.5):
    // that media is linked first, so every clip's anchors are placed in the final frame size.
    let sizers: Vec<(ItemId, ItemId)> = sized.iter().filter_map(|&seq| cfa4_interchange::first_video_media(&s.project, seq).map(|m| (seq, m))).collect();
    // Link media: probe each new file-backed item that exists, through the host's reader as a
    // direct import does (only the container index is read now, not the whole file: #461).
    let mut new_media: Vec<(ItemId, String)> = s
        .project
        .items
        .values()
        .filter(|i| !before.contains(&i.id))
        .filter_map(|i| match &i.kind {
            ItemKind::Media(m) => match &m.media {
                MediaRef::File { path } => Some((i.id, path.clone())),
                _ => None,
            },
            _ => None,
        })
        .collect();
    new_media.sort_by_key(|(id, _)| !sizers.iter().any(|(_, m)| m == id));
    // The document's media paths are opened as stored paths of the document.
    s.media.add_stored_paths(new_media.iter().map(|(_, p)| p.clone()), Some(path));
    let mut linked = 0;
    let mut offline = Vec::new();
    for (id, mpath) in new_media {
        let file = match s.media.follow(&mpath) {
            Ok(file) => file,
            Err(why) => {
                log::warn!("{mpath} is not opened: {why}");
                offline.push(mpath);
                continue;
            }
        };
        // as the item interprets it (a carrier played as its own channels stays one, #323)
        let item_media = s.project.item(id).and_then(|i| i.as_media()).cloned();
        let carrier = item_media.as_ref().is_some_and(|m| m.interpret.auro_as_carrier);
        match s.media.open_file(&file, &*s.services).ok().map(|src| match &item_media {
            Some(m) => crate::media_pool::interpreted(m, src),
            None => src,
        }) {
            Some(src) => {
                let info = src.info().clone();
                let identity = crate::relink::identity_of(&*s.services, &file).ok();
                let rebase = (format == Format::Edl).then_some(info.start_timecode).flatten();
                s.edit("Link Media", |proj, _| {
                    if let Some(item) = proj.items.get_mut(&id)
                        && let ItemKind::Media(m) = &mut item.kind
                    {
                        let rate = info.video.as_ref().map(|v| v.frame_rate);
                        m.info = info.clone();
                        m.offline = false;
                        m.identity = identity;
                        if let (Some(tc), Some(rate)) = (rebase, rate) {
                            cfa4_interchange::rebase_source_timecode(proj, id, tc, rate);
                        }
                    }
                    for (seq, _) in sizers.iter().filter(|(_, m)| *m == id) {
                        cfa4_interchange::size_from_media(proj, *seq);
                    }
                    // the picture size is now the file's own: centre the anchors of its clips in it
                    proj.resolve_placed_auto_points(|seq| !before.contains(&seq), |source| source.id == id);
                    Ok(())
                })?;
                s.media.insert_file_as(id, &mpath, src, carrier);
                linked += 1;
            }
            None => offline.push(mpath),
        }
    }
    if let Some(&first) = seqs.first() {
        s.state.active_sequence = Some(first);
        if !s.state.open_sequences.contains(&first) {
            s.state.open_sequences.push(first);
        }
    }
    Ok(json!({
        "format": format.name(),
        "sequences": seqs.iter().map(|i| i.0).collect::<Vec<_>>(),
        "linkedMedia": linked,
        "offlineMedia": offline,
        "report": report_json(&report),
        "reportEntries": report_entries_json(&report, &seqs),
    }))
}

/// `file.exportInterchange {format: "edl"|"xml"|"fcpxml"|"otio"|"aaf"|"omf" = "xml", path, sequence?}`
pub fn export(s: &mut Session, p: &Value) -> Result<Value> {
    // FCP7 XML only when no format is asked for: a format we don't know is an error, not XML.
    // The names are the documented ones (each format's extension, in either case) and nothing
    // else, so the error can list exactly what is accepted.
    let format = match p.get("format") {
        None | Some(Value::Null) => Format::Fcp7Xml,
        Some(v) => v
            .as_str()
            .and_then(|name| Format::ALL.into_iter().filter(|f| f.can_export()).find(|f| f.extension().eq_ignore_ascii_case(name)))
            .ok_or_else(|| {
                let names: Vec<&str> = Format::ALL.iter().filter(|f| f.can_export()).map(|f| f.extension()).collect();
                crate::commands::bad("file.exportInterchange", format!("unknown format {v}: use one of {}", names.join(", ")))
            })?,
    };
    let path = p.get("path").and_then(Value::as_str).ok_or_else(|| EngineError::Other("need `path`".into()))?.to_string();
    let seq = p.get("sequence").and_then(Value::as_u64).map(ItemId).or(s.state.active_sequence).ok_or(EngineError::NoSequence)?;
    let opts = ExportOptions {
        relative_to: std::path::Path::new(&path).parent().map(|d| d.to_string_lossy().to_string()),
        name: s.project.item(seq).map(|i| i.name.clone()),
        ..Default::default()
    };
    let (bytes, report) = cfa4_interchange::export(&s.project, seq, format, &opts).map_err(|e| EngineError::Other(e.to_string()))?;
    s.services.write_file(&path, &bytes).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(json!({"path": path, "bytes": bytes.len(), "report": report_json(&report)}))
}

#[cfg(test)]
mod embedded_audio_tests {
    use std::collections::HashMap;
    use std::io;
    use std::sync::{Arc, Mutex};

    use crate::{Services, Session};

    use super::write_embedded_audio;

    #[derive(Default)]
    struct VirtualFiles(Mutex<HashMap<String, Vec<u8>>>);

    impl Services for VirtualFiles {
        fn read_file(&self, path: &str) -> io::Result<Vec<u8>> {
            self.0.lock().unwrap().get(path).cloned().ok_or_else(|| io::ErrorKind::NotFound.into())
        }

        fn write_file(&self, path: &str, data: &[u8]) -> io::Result<()> {
            self.0.lock().unwrap().insert(path.to_owned(), data.to_vec());
            Ok(())
        }

        fn write_file_new(&self, path: &str, data: &[u8]) -> io::Result<()> {
            let mut files = self.0.lock().unwrap();
            if files.contains_key(path) {
                return Err(io::ErrorKind::AlreadyExists.into());
            }
            files.insert(path.to_owned(), data.to_vec());
            Ok(())
        }
    }

    #[test]
    fn virtual_extraction_keeps_existing_media() {
        let files = Arc::new(VirtualFiles::default());
        files.0.lock().unwrap().insert("/files/cut Audio.wav".into(), b"first".to_vec());
        files.0.lock().unwrap().insert("/files/cut Audio (2).wav".into(), b"second".to_vec());
        let session = Session::new(files.clone());
        let path = write_embedded_audio(&session, "/files/cut Audio.wav", b"new audio").unwrap();
        assert_eq!(path, "/files/cut Audio (3).wav");
        let stored = files.0.lock().unwrap();
        assert_eq!(stored["/files/cut Audio.wav"], b"first");
        assert_eq!(stored["/files/cut Audio (2).wav"], b"second");
        assert_eq!(stored["/files/cut Audio (3).wav"], b"new audio");
    }
}

/// AC-30: the import receipt of Kdenlive and Shotcut documents.
#[cfg(test)]
mod receipt_tests {
    use serde_json::json;
    use sha2::{Digest, Sha256};

    use crate::Session;
    use crate::media_test_util::tmp_dir;

    const KDENLIVE: &str = r#"<?xml version="1.0"?><mlt version="7.22.0" producer="main_bin">
<profile width="320" height="180" progressive="1" frame_rate_num="25" frame_rate_den="1"/>
<chain id="c0" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">missing-a.mp4</property>
<filter><property name="mlt_service">frei0r.nonexistent</property><property name="kdenlive_id">unknownThing</property></filter></chain>
<playlist id="main_bin"><property name="kdenlive:docproperties.kdenliveversion">24.12.3</property><entry producer="c0" in="0" out="99"/></playlist>
<playlist id="playlist0"><entry producer="c0" in="0" out="39"/></playlist>
<tractor id="tractor0"><track producer="playlist0"/></tractor></mlt>"#;

    const SHOTCUT: &str = r#"<?xml version="1.0"?><mlt version="7.22.0" title="Shotcut version 26.2.16" producer="main_bin">
<profile width="320" height="180" progressive="1" frame_rate_num="25" frame_rate_den="1"/>
<playlist id="main_bin"><property name="xml_retain">1</property></playlist>
<chain id="c0" out="99"><property name="mlt_service">avformat-novalidate</property><property name="resource">missing-a.mp4</property></chain>
<playlist id="playlist0"><property name="shotcut:video">1</property><entry producer="c0" in="0" out="39"/></playlist>
<tractor id="tractor0"><property name="shotcut">1</property><track producer="playlist0"/></tractor></mlt>"#;

    #[test]
    fn a_kdenlive_and_a_shotcut_import_leave_receipts_that_survive_save_and_reopen() {
        let d = tmp_dir("am3-receipt");
        let mut s = Session::default();
        for (name, text) in [("cut.kdenlive", KDENLIVE), ("cut.mlt", SHOTCUT)] {
            let doc = d.join(name);
            std::fs::write(&doc, text).unwrap();
            s.execute("file.import", json!({"paths": [doc.to_string_lossy()]})).unwrap();
            assert_eq!(std::fs::read(&doc).unwrap(), text.as_bytes(), "the source is untouched");
        }
        let r = s.project.import_receipts.clone();
        assert_eq!(r.len(), 2);
        for (receipt, text) in r.iter().zip([KDENLIVE, SHOTCUT]) {
            let hash: String = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(receipt.sha256, hash);
            assert_eq!(receipt.sequences.len(), 1);
            assert!(!receipt.entries.is_empty());
            assert_eq!(receipt.importer_version, env!("CARGO_PKG_VERSION"));
        }
        assert_eq!(r[0].file_name, "cut.kdenlive");
        assert_eq!((r[0].dialect.as_deref(), r[0].source_version.as_deref()), (Some("kdenlive"), Some("24.12.3")));
        assert_eq!((r[1].dialect.as_deref(), r[1].source_version.as_deref()), (Some("shotcut"), Some("26.2.16")));
        assert!(r[0].entries.iter().any(|e| e.class.as_deref() == Some("unsupported")), "{:?}", r[0].entries);

        let project = d.join("p.fcproj").to_string_lossy().to_string();
        s.execute("file.saveAs", json!({"path": project})).unwrap();
        let mut t = Session::default();
        t.execute("file.open", json!({"path": project})).unwrap();
        assert_eq!(t.project.import_receipts, r);

        let out = d.join("receipts.json").to_string_lossy().to_string();
        let answer = t.execute("file.importReceipts", json!({"path": out})).unwrap();
        let written: serde_json::Value = serde_json::from_slice(&std::fs::read(&out).unwrap()).unwrap();
        assert_eq!(written["receipts"], answer["receipts"]);
        assert_eq!(written["receipts"].as_array().map(Vec::len), Some(2));

        // the receipt belongs to the import's undo step
        s.execute("edit.undo", json!({})).unwrap();
        assert_eq!(s.project.import_receipts.len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_older_project_opens_without_receipts_and_loses_nothing() {
        let mut old: serde_json::Value = serde_json::from_slice(&cfa4_format::encode(&cfa4_project::Project::new("old"), false)).unwrap();
        old["schema_version"] = json!(34);
        let loaded = cfa4_format::decode(&serde_json::to_vec(&old).unwrap()).unwrap();
        assert!(loaded.project.import_receipts.is_empty());
        let saved: serde_json::Value = serde_json::from_slice(&cfa4_format::encode(&loaded.project, false)).unwrap();
        assert_eq!(saved["project"], old["project"]);
    }
}
