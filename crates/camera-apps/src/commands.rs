//! Engine command ids for the three camera-apps namespaces (plan §4).

/// CAM-CTRL command ids (`camera.ctrl.*`).
pub const CTRL_COMMANDS: &[&str] = &[
    "camera.ctrl.track.start",
    "camera.ctrl.track.stop",
    "camera.ctrl.track.list",
    "camera.ctrl.track.clear",
    "camera.ctrl.script.run",
    "camera.ctrl.script.stop",
    "camera.ctrl.binding.set",
    "camera.ctrl.binding.list",
];

/// CAM-TRACK command ids (`camera.track.*`).
pub const TRACK_COMMANDS: &[&str] = &[
    "camera.track.solve.start",
    "camera.track.solve.status",
    "camera.track.solve.stop",
    "camera.track.result.get",
    "camera.track.result.list",
    "camera.track.export",
];

/// CAM-MARK command ids (`camera.mark.*`). Slash groups in the plan expand to one id each.
pub const MARK_COMMANDS: &[&str] = &[
    "camera.mark.plan.add",
    "camera.mark.plan.get",
    "camera.mark.element.add",
    "camera.mark.element.set",
    "camera.mark.element.remove",
    "camera.mark.camera.add",
    "camera.mark.camera.set",
    "camera.mark.viewfinder.preview",
    "camera.mark.shot.list",
    "camera.mark.shot.add",
    "camera.mark.shot.set",
    "camera.mark.shot.remove",
    "camera.mark.checks.run",
    "camera.mark.storyboard.add",
    "camera.mark.export.pdf",
    "camera.mark.export.csv",
    "camera.mark.export.video",
    "camera.mark.import.json",
];

/// Query ids: they read the skeleton sections and do not journal.
pub const QUERY_COMMANDS: &[&str] = &[
    "camera.ctrl.track.list",
    "camera.ctrl.binding.list",
    "camera.track.solve.status",
    "camera.track.result.get",
    "camera.track.result.list",
    "camera.mark.plan.get",
    "camera.mark.shot.list",
    "camera.mark.viewfinder.preview",
    "camera.mark.checks.run",
];

/// Every CA1 command id, ctrl then track then mark.
pub fn all_command_ids() -> impl Iterator<Item = &'static str> {
    CTRL_COMMANDS.iter().chain(TRACK_COMMANDS.iter()).chain(MARK_COMMANDS.iter()).copied()
}

/// True when `id` is a CA1 query (read-only) command.
pub fn is_query(id: &str) -> bool {
    QUERY_COMMANDS.contains(&id)
}
