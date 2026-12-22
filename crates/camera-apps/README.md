# cfa4-camera-apps

Camera applications: CAM-CTRL, CAM-TRACK and CAM-MARK (CFA4-CAMERA-APPS-001).

- Modules: `ctrl`, `track`, `mark`
- Project sections: `camera_ctrl`, `camera_track`, `camera_mark`
- Engine namespaces: `camera.ctrl.*`, `camera.track.*`, `camera.mark.*`
- Camera Entity data comes from `cfa4-camera-core` (F1); this crate does not copy it

CA2 implements CAM-CTRL: multi-object track state, confidence, track-loss and drift flags,
control-output bindings, and schema. Tracking itself uses the existing SORT / 2D trackers
from the engine. CAM-TRACK and CAM-MARK stay at the CA1 skeleton until later phases.
