//! JSON adapter for the versioned Camera Tracking Exchange schema.

use crate::entity::{CameraEntity, CameraProject};
use crate::ids::CameraId;
use crate::validate::{validate_entity, validate_project};

use super::convert::document_to_native;
use super::report::ExchangeReport;
use super::schema::{MAX_CAMERAS, MAX_DOCUMENT_BYTES, MAX_KEYFRAMES, SCHEMA_NAME, SCHEMA_VERSION, TrackingExchange};
use super::unknown::report_unknown_fields;
use super::{ExchangeError, ImportResult};

pub fn export_json(project: &CameraProject, report: &mut ExchangeReport) -> Result<String, ExchangeError> {
    validate_project(project).map_err(|e| ExchangeError::Invalid(e.to_string()))?;
    let mut doc = TrackingExchange::native_empty();
    doc.cameras = project.cameras.values().cloned().collect();
    doc.active_camera = project.active_camera;
    if doc.cameras.len() > MAX_CAMERAS {
        return Err(ExchangeError::Invalid("too many cameras to export".into()));
    }
    for cam in &doc.cameras {
        if cam.motion.keyframes.len() > MAX_KEYFRAMES {
            return Err(ExchangeError::Invalid(format!("camera {} has too many keyframes", cam.id.0)));
        }
        check_strings(cam)?;
    }
    let _ = report;
    serde_json::to_string_pretty(&doc).map_err(|e| ExchangeError::Invalid(e.to_string()))
}

pub fn import_json(text: &str) -> Result<ImportResult, ExchangeError> {
    if text.len() > MAX_DOCUMENT_BYTES {
        return Err(ExchangeError::Invalid("JSON document exceeds the size limit".into()));
    }
    let value: serde_json::Value = serde_json::from_str(text).map_err(|e| ExchangeError::Invalid(format!("JSON parse error: {e}")))?;
    let mut report = ExchangeReport::default();
    report_unknown_fields(&value, &mut report);
    if report.entries.iter().any(|e| e.code == "exchange.string_too_long") {
        return Err(ExchangeError::Invalid("a string field exceeds the length limit".into()));
    }
    let mut doc: TrackingExchange = serde_json::from_value(value).map_err(|e| ExchangeError::Invalid(format!("JSON schema error: {e}")))?;
    if doc.schema != SCHEMA_NAME {
        return Err(ExchangeError::Invalid(format!("unknown schema {:?}", doc.schema)));
    }
    if doc.schema_version == 0 || doc.schema_version > SCHEMA_VERSION {
        return Err(ExchangeError::Invalid(format!("unsupported schema_version {}", doc.schema_version)));
    }
    if doc.cameras.len() > MAX_CAMERAS {
        return Err(ExchangeError::Invalid("too many cameras".into()));
    }
    document_to_native(&mut doc.cameras, &doc.coordinate_system, &doc.units, &doc.timebase, &mut report)?;
    let mut project = CameraProject::default();
    for cam in doc.cameras {
        if cam.motion.keyframes.len() > MAX_KEYFRAMES {
            return Err(ExchangeError::Invalid(format!("camera {} has too many keyframes", cam.id.0)));
        }
        validate_entity(&cam).map_err(|e| ExchangeError::Invalid(e.to_string()))?;
        if cam.id.0 == 0 {
            return Err(ExchangeError::Invalid("camera id 0 is not allowed in an exchange document".into()));
        }
        if project.cameras.insert(cam.id, cam).is_some() {
            return Err(ExchangeError::Invalid("duplicate camera id".into()));
        }
    }
    project.active_camera = doc.active_camera;
    if let Some(active) = project.active_camera
        && !project.cameras.contains_key(&active)
    {
        return Err(ExchangeError::Invalid("active_camera does not exist".into()));
    }
    validate_project(&project).map_err(|e| ExchangeError::Invalid(e.to_string()))?;
    if report.has_unsupported() {
        report.converted("exchange.partial", "import finished with unsupported fields listed in the report");
    }
    Ok(ImportResult { project, report, imported: true })
}

fn check_strings(cam: &CameraEntity) -> Result<(), ExchangeError> {
    let too_long = |s: &str| s.len() > super::schema::MAX_STRING_LEN;
    if too_long(&cam.identity.name) || too_long(&cam.equipment.notes) || too_long(&cam.provenance.source.path) {
        return Err(ExchangeError::Invalid(format!("camera {} has a string that is too long", cam.id.0)));
    }
    let _ = CameraId(cam.id.0);
    Ok(())
}
