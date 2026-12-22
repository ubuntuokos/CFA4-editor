# cfa4-camera-apps

Camera applications for CAM-CTRL, CAM-TRACK and CAM-MARK (CFA4-CAMERA-APPS-001).

- Modules: `ctrl`, `track`, `mark`, plus CA5 `solve` / `export`
- Project sections: `camera_ctrl`, `camera_track`, `camera_mark`
- Engine namespaces: `camera.ctrl.*`, `camera.track.*`, `camera.mark.*`
- Camera Entity data comes from `cfa4-camera-core` (F1); this crate does not copy it
- CAM-TRACK (CA5) calls F2 calibration/tracking and F3 sparse SfM; it does not reimplement SfM/BA

CA1 stores defaults and names the commands. CA5 fills CAM-TRACK. CAM-CTRL and CAM-MARK stay later phases.
