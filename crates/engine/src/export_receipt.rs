//! The export job receipt (G-AM-4, AC-28): what the engine knows about one export, written next
//! to the output by [`cfa4_export::receipt`]. It never fails or changes the export.

use std::path::Path;
use std::sync::atomic::Ordering;

use cfa4_export::receipt::{self, Outcome, Receipt, Source};
use cfa4_export::{ExportSettings, Progress, Report};
use cfa4_project::{ItemId, MediaRef, Project};
use serde_json::{Value, json};

use crate::Session;
use crate::media_pool::PoolProvider;

/// A receipt being collected while its export runs.
pub(crate) struct Pending {
    receipt: Receipt,
    extra: Vec<String>,
}

impl Pending {
    /// `None` when the export asked for no receipt or writes into memory (no files to describe).
    pub(crate) fn new(
        s: &Session,
        project: &Project,
        seq: ItemId,
        settings: &ExportSettings,
        preset: &str,
        job: u64,
        sidecar: Option<String>,
    ) -> Option<Pending> {
        if settings.no_receipt || s.services.export_in_memory() {
            return None;
        }
        let mut hashed = settings.clone();
        hashed.path = String::new();
        let receipt = Receipt {
            schema: receipt::SCHEMA.into(),
            app_version: env!("CARGO_PKG_VERSION").into(),
            job,
            started: now(),
            project: project.project_uuid.clone(),
            sequence: seq.0,
            preset: (!preset.is_empty()).then(|| preset.to_string()),
            settings_sha256: serde_json::to_vec(&hashed).map(|b| receipt::sha256_hex(&b)).unwrap_or_default(),
            format: settings.format.id().into(),
            ..Receipt::default()
        };
        Some(Pending { receipt, extra: sidecar.into_iter().collect() })
    }

    /// Fill in the outcome and write the file (on the export's own thread). A failure is logged.
    pub(crate) fn finish(
        mut self,
        project: &Project,
        provider: &PoolProvider,
        settings: &ExportSettings,
        progress: &Progress,
        result: &Result<Report, String>,
    ) {
        let output = Path::new(&settings.path);
        let folder = output.parent().filter(|d| !d.as_os_str().is_empty()).unwrap_or(Path::new("."));
        let r = &mut self.receipt;
        r.video_encoder = progress.video_encoder.lock().unwrap_or_else(|e| e.into_inner()).map(str::to_string);
        r.render_graph = progress.render_graph.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let routes = cfa4_route::report::snapshot();
        r.routes = serde_json::to_value(&routes.chains).unwrap_or(Value::Null);
        r.devices = serde_json::to_value(&routes.inventory).unwrap_or(Value::Null);
        r.sources = sources(project, provider);
        match result {
            Ok(report) => {
                let mut extra = report.extra_files.clone();
                extra.append(&mut self.extra);
                let (files, left_out) = receipt::output_files(settings.format, &report.path, report.frames, &extra);
                let (outputs, unread) = receipt::digest(&files, folder, &progress.cancel);
                r.outputs = outputs;
                r.outputs_omitted = left_out.saturating_add(unread);
            }
            Err(e) => {
                r.outcome = if progress.cancel.load(Ordering::Relaxed) { Outcome::Cancelled } else { Outcome::Failed };
                r.error = Some(without_folders(e, folder));
            }
        }
        r.finished = now();
        let path = receipt::path_for(&settings.path);
        if let Err(e) = receipt::write(Path::new(&path), r) {
            log::warn!("export receipt not written ({}): {e}", file_name(Path::new(&path)));
        }
    }
}

/// Add a finished QC run's verdict and profile to the receipt of `media`, if it has one.
pub(crate) fn add_qc(media: &str, report_path: &str) {
    use std::io::Read;
    let path = receipt::path_for(media);
    let path = Path::new(&path);
    let Ok(mut r) = receipt::read(path) else { return };
    let mut bytes = Vec::new();
    let read = std::fs::File::open(report_path).and_then(|f| f.take(64 << 20).read_to_end(&mut bytes));
    let Some(report) = read.ok().and_then(|_| serde_json::from_slice::<Value>(&bytes).ok()) else { return };
    r.qc = Some(json!({
        "verdict": report.pointer("/summary/verdict"),
        "profile": report.get("profile"),
        "report": file_name(Path::new(report_path)),
    }));
    if let Err(e) = receipt::write(path, &r) {
        log::warn!("export receipt not updated ({}): {e}", file_name(path));
    }
}

fn sources(project: &Project, provider: &PoolProvider) -> Vec<Source> {
    let mut out: Vec<Source> = Vec::new();
    for item in provider.items_used() {
        let Some((id, media, _)) = project.resolve_media(item) else { continue };
        let MediaRef::File { path } = &media.media else { continue };
        if out.iter().any(|s| s.item == id.0) {
            continue;
        }
        out.push(Source {
            item: id.0,
            name: file_name(Path::new(path)),
            size: media.identity.map(|i| i.size),
            fingerprint: media.identity.map(|i| format!("{:016x}", i.fingerprint)),
        });
    }
    out.sort_by_key(|s| s.item);
    out
}

/// An error message without the output's folder and the home folder.
fn without_folders(message: &str, folder: &Path) -> String {
    let mut m = message.to_string();
    let home = std::env::var_os("HOME").map(|h| h.to_string_lossy().into_owned());
    for (dir, put) in [(Some(folder.to_string_lossy().into_owned()), "."), (home, "~")] {
        if let Some(dir) = dir.filter(|d| d.len() > 1) {
            m = m.replace(&dir, put);
        }
    }
    m
}

fn file_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

fn now() -> String {
    let ms = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    chrono::DateTime::from_timestamp_millis(i64::try_from(ms).unwrap_or(i64::MAX))
        .map(|t| t.to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
        .unwrap_or_default()
}
