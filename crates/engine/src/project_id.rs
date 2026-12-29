//! The project's stable identity (`Project::project_uuid`, ADR 0024). Project memory and every
//! other per-project store are keyed by it, never by name or path.

use cfa4_project::Project;

/// A new identity (UUIDv7).
pub(crate) fn new_uuid() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// The empty project a session starts with and returns to on Close Project.
pub(crate) fn untitled() -> Project {
    let mut p = Project::new("Untitled");
    p.project_uuid = new_uuid();
    p
}

/// A copy of `project` for another file: same content, its own identity.
pub(crate) fn copy_of(project: &Project) -> Project {
    let mut copy = project.clone();
    copy.project_uuid = new_uuid();
    copy
}
