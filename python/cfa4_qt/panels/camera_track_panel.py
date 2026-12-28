"""Tools ▸ Camera Tools ▸ Camera Tracking… (CFA4-CAMERA-APPS-001 CA1).

Skeleton panel for CAM-TRACK. It only calls ``camera.track.*`` engine commands. Calibration,
pose and reconstruction stay with CAMERA-INTELLIGENCE F2/F3; CA5 binds those results. Every
widget has an automation id (``camera.track.*``) and the state reads and sets as JSON.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import (
    QDialog,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import tr


class CameraTrackPanel(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.camera.track")
        self.setWindowTitle(tr("Camera Tracking"))
        self.setModal(False)
        self.resize(520, 420)

        root = QVBoxLayout(self)
        self.hint = QLabel(tr("This panel is a skeleton. Solving waits for tracking and reconstruction."))
        self.hint.setObjectName("camera.track.hint")
        self.hint.setWordWrap(True)
        root.addWidget(self.hint)

        root.addWidget(QLabel(tr("Clip or image sequence")))
        self.input = QLabel("")
        self.input.setObjectName("camera.track.input")
        root.addWidget(self.input)

        root.addWidget(QLabel(tr("Motion type")))
        self.motion = QLabel("")
        self.motion.setObjectName("camera.track.motion")
        root.addWidget(self.motion)

        root.addWidget(QLabel(tr("Calibration pattern")))
        self.calibration = QLabel("")
        self.calibration.setObjectName("camera.track.calibration")
        root.addWidget(self.calibration)

        root.addWidget(QLabel(tr("Result")))
        self.results = QListWidget()
        self.results.setObjectName("camera.track.results")
        root.addWidget(self.results, 1)

        root.addWidget(QLabel(tr("Metrics")))
        self.metrics = QLabel("")
        self.metrics.setObjectName("camera.track.metrics")
        root.addWidget(self.metrics)

        self.status = QLabel("")
        self.status.setObjectName("camera.track.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)

        buttons = QHBoxLayout()
        self.refresh_button = QPushButton(tr("Refresh"))
        self.refresh_button.setObjectName("camera.track.refresh")
        self.refresh_button.clicked.connect(lambda _c=False: self.refresh())
        close = QPushButton(tr("Close"))
        close.setObjectName("camera.track.close")
        close.clicked.connect(self.close)
        buttons.addWidget(self.refresh_button)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)
        self.refresh()

    def refresh(self) -> None:
        def got_status(result: Any, _blob: bytes | None) -> None:
            if isinstance(result, dict):
                self.input.setText(str(result.get("input") or ""))
                self.motion.setText(str(result.get("motion") or ""))
                self.calibration.setText(str(result.get("calibration") or ""))
                self.status.setText(str(result.get("state") or ""))

        def got_results(result: Any, _blob: bytes | None) -> None:
            self.results.clear()
            rows = result.get("results") if isinstance(result, dict) else None
            for row in rows if isinstance(rows, list) else []:
                if isinstance(row, dict):
                    self.results.addItem(str(row.get("ref") or ""))

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.track.solve.status", {}, on_reply=got_status, on_error=failed)
        self.engine.execute("camera.track.result.list", {}, on_reply=got_results, on_error=failed)

    def ui_state(self) -> dict[str, Any]:
        return {
            "input": self.input.text(),
            "motion": self.motion.text(),
            "calibration": self.calibration.text(),
            "results": [self.results.item(i).text() for i in range(self.results.count())],
            "metrics": self.metrics.text(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "input" in patch:
            self.input.setText(str(patch["input"]))
        if "motion" in patch:
            self.motion.setText(str(patch["motion"]))
        if "calibration" in patch:
            self.calibration.setText(str(patch["calibration"]))
        if "metrics" in patch:
            self.metrics.setText(str(patch["metrics"]))
        if "status" in patch:
            self.status.setText(str(patch["status"]))


def open_camera_track(win: Any) -> CameraTrackPanel:
    """Shows the panel (one per window) with a fresh status."""
    dlg = getattr(win, "camera_track_panel", None)
    if dlg is None:
        dlg = CameraTrackPanel(win, win)
        win.camera_track_panel = dlg
    dlg.refresh()
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    return dlg
