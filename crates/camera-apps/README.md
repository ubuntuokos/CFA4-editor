# cfa4-camera-apps

Common skeleton for CAM-CTRL, CAM-TRACK and CAM-MARK (CFA4-CAMERA-APPS-001 CA1).

- Modules: `ctrl`, `track`, `mark`
- Project sections: `camera_ctrl`, `camera_track`, `camera_mark`
- Engine namespaces: `camera.ctrl.*`, `camera.track.*`, `camera.mark.*`
- Camera Entity data comes from `cfa4-camera-core` (F1); this crate does not copy it

CA1 stores defaults and names the commands. Tracking, solving, plan tools and export are later phases.
