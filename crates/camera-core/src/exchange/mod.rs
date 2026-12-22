//! Camera Tracking Exchange (CFA4-CAMERA-INTELLIGENCE-001 F5).
//!
//! Versioned JSON and CSV adapters. USD, Alembic, FBX, Blender and Nuke are named
//! and refused with a structured unsupported report until a validated worker or
//! in-crate implementation exists.

use thiserror::Error;

use crate::entity::CameraProject;

pub mod convert;
pub mod csv;
pub mod json;
pub mod report;
pub mod schema;
mod unknown;

pub use convert::diff_projects;
pub use report::{ExchangeClass, ExchangeEntry, ExchangeReport};
pub use schema::{CoordinateSystem, ExchangeFormat, ExchangeUnits, MAX_DOCUMENT_BYTES, SCHEMA_NAME, SCHEMA_VERSION, Timebase, TrackingExchange};

/// Why an exchange operation failed. Always a value, never a panic.
#[derive(Debug, Error)]
pub enum ExchangeError {
    #[error("invalid tracking exchange: {0}")]
    Invalid(String),
    #[error("unsupported tracking exchange format: {0}")]
    Unsupported(String),
}

/// Result of an import attempt. Unsupported formats set `imported` to false and fill `report`.
#[derive(Clone, Debug, PartialEq)]
pub struct ImportResult {
    pub project: CameraProject,
    pub report: ExchangeReport,
    pub imported: bool,
}

/// Result of an export attempt.
#[derive(Clone, Debug, PartialEq)]
pub struct ExportResult {
    pub document: Option<String>,
    pub report: ExchangeReport,
    pub exported: bool,
}

/// Formats F5 can name, with whether each one is implemented.
pub fn format_catalog() -> Vec<(ExchangeFormat, bool, &'static str)> {
    ExchangeFormat::ALL.iter().map(|f| (*f, f.is_implemented(), f.unsupported_reason())).collect()
}

fn unsupported_format(format: ExchangeFormat) -> ExchangeReport {
    let mut report = ExchangeReport::default();
    report.unsupported(format!("exchange.format.{}", format.name()), format.unsupported_reason());
    report
}

/// Import a tracking-exchange document. Unknown fields are listed; they are never dropped silently.
pub fn import_document(format: ExchangeFormat, text: &str) -> Result<ImportResult, ExchangeError> {
    if !format.is_implemented() {
        return Ok(ImportResult { project: CameraProject::default(), report: unsupported_format(format), imported: false });
    }
    match format {
        ExchangeFormat::Json => json::import_json(text),
        ExchangeFormat::Csv => csv::import_csv(text),
        other => Ok(ImportResult { project: CameraProject::default(), report: unsupported_format(other), imported: false }),
    }
}

/// Export the camera project. Native conventions, lossless for JSON and CSV.
pub fn export_document(format: ExchangeFormat, project: &CameraProject) -> Result<ExportResult, ExchangeError> {
    if !format.is_implemented() {
        return Ok(ExportResult { document: None, report: unsupported_format(format), exported: false });
    }
    let mut report = ExchangeReport::default();
    let document = match format {
        ExchangeFormat::Json => json::export_json(project, &mut report)?,
        ExchangeFormat::Csv => csv::export_csv(project, &mut report)?,
        other => {
            return Ok(ExportResult { document: None, report: unsupported_format(other), exported: false });
        }
    };
    Ok(ExportResult { document: Some(document), report, exported: true })
}

/// Export then import, and report any field that did not survive.
pub fn roundtrip(format: ExchangeFormat, project: &CameraProject) -> Result<(CameraProject, ExchangeReport), ExchangeError> {
    let exported = export_document(format, project)?;
    let mut report = exported.report;
    let Some(document) = exported.document else {
        return Ok((CameraProject::default(), report));
    };
    let imported = import_document(format, &document)?;
    report.entries.extend(imported.report.entries);
    diff_projects(project, &imported.project, &mut report);
    Ok((imported.project, report))
}
