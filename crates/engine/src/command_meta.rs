//! Shared, machine-readable command metadata (KDN-38, GESTURE-001 V-19/MG0, WORKFORCE F1; decision D-K1).
//!
//! One place, one set of fields, next to the `human_only` list in the registry: `read_only`,
//! `destructive`, `idempotent` and a capability id. The MCP annotations and the permission levels
//! derive from it; they must not keep a second copy.
//!
//! Defaults are conservative and derived from what the registry already knows:
//! * a command that is not journaled is a pure query: `read_only` and `idempotent`;
//! * every other command changes state: not `read_only`, not `idempotent` (unless listed in
//!   [`IDEMPOTENT`]);
//! * `destructive` is true only for ids in [`DESTRUCTIVE`] (a human-only command is always destructive
//!   for the permission model, because it enforces a human decision);
//! * the capability id defaults to the command id (one command, one capability); WORKFORCE F1 may map
//!   several commands to one capability through its manifests, not here.

use crate::commands::{CommandSpec, is_human_only};

/// Machine-readable metadata of one command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandMeta {
    /// The command never changes the project or the disk.
    pub read_only: bool,
    /// The command removes or overwrites user data that undo does not bring back by itself.
    pub destructive: bool,
    /// Running it twice with the same parameters leaves the same state.
    pub idempotent: bool,
    /// Capability id (Workforce Registry); defaults to the command id.
    pub capability: &'static str,
}

/// Commands that delete, clear or overwrite user data. Every id must be a registered command (test).
pub const DESTRUCTIVE: &[&str] = &[
    "captions.delete",
    "captions.deleteTrack",
    "devices.camera.profile.remove",
    "devices.camera.profile.save",
    "edit.clear",
    "edit.deleteShortClips",
    "effects.remove",
    "essentialSound.deletePreset",
    "export.presets.delete",
    "export.queue.clear",
    "file.discardRecovery",
    "graphics.deleteLayer",
    "history.clear",
    "history.deleteRedoable",
    "labels.deletePreset",
    "markers.clearAll",
    "mixer.deleteSubmix",
    "mixer.deleteVca",
    "presets.delete",
    "project.delete",
    "tack.remove",
];

/// State-changing commands that are safe to run twice (setting a value, not toggling or appending).
/// Seeded empty on purpose: a command joins only after its behaviour was checked.
pub const IDEMPOTENT: &[&str] = &[];

/// Metadata for the command `spec`.
pub fn meta_of(spec: &CommandSpec) -> CommandMeta {
    let query = !spec.journal;
    CommandMeta {
        read_only: query,
        destructive: !query && (DESTRUCTIVE.contains(&spec.id) || is_human_only(spec.id)),
        idempotent: query || IDEMPOTENT.contains(&spec.id),
        capability: spec.id,
    }
}

impl CommandSpec {
    /// The shared metadata of this command.
    pub fn meta(&self) -> CommandMeta {
        meta_of(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{HUMAN_ONLY, command_specs, find};

    #[test]
    fn listed_ids_are_registered_commands() {
        for id in DESTRUCTIVE.iter().chain(IDEMPOTENT) {
            assert!(find(id).is_some(), "{id} is not a registered command");
        }
    }

    #[test]
    fn a_read_only_command_is_never_destructive_and_always_idempotent() {
        for c in command_specs() {
            let m = c.meta();
            assert!(!(m.read_only && m.destructive), "{}", c.id);
            assert!(!m.read_only || m.idempotent, "{}", c.id);
            assert!(!m.capability.is_empty(), "{}", c.id);
        }
    }

    #[test]
    fn a_destructive_command_changes_state() {
        for id in DESTRUCTIVE {
            if let Some(c) = find(id) {
                assert!(c.journal, "{id} is listed destructive but is a pure query");
                assert!(c.meta().destructive && !c.meta().read_only, "{id}");
            }
        }
    }

    #[test]
    fn human_only_commands_count_as_destructive_unless_pure_queries() {
        for id in HUMAN_ONLY {
            if let Some(c) = find(id) {
                assert_eq!(c.meta().destructive, c.journal, "{id}");
            }
        }
    }

    #[test]
    fn queries_are_read_only() {
        let q = find("command.list").expect("command.list");
        let m = q.meta();
        assert!(m.read_only && m.idempotent && !m.destructive);
        assert_eq!(m.capability, "command.list");
    }
}
