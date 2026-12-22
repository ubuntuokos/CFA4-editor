# cfa4-camera-apps

CAM-CTRL, CAM-TRACK and CAM-MARK (CFA4-CAMERA-APPS-001).

- Modules: `ctrl`, `track`, `mark`
- Project sections: `camera_ctrl`, `camera_track`, `camera_mark`
- Engine namespaces: `camera.ctrl.*`, `camera.track.*`, `camera.mark.*`
- Camera Entity data comes from `cfa4-camera-core` (F1); this crate does not copy it

CA3 implements the CAM-MARK base: Plan View (grid, ft/m, zoom/fit), Inventory, Library, camera marks, FOV cones, markers and keyframed paths. CA4 adds the viewfinder, shot list, continuity checks, timeline metadata, storyboard PNG sets, and PDF/CSV/animatics export. Tracking and solving are later phases.
