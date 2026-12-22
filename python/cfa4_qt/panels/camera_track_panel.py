"""Tools ▸ Camera Tools ▸ Camera Tracking… (CFA4-CAMERA-APPS-001 CA5).

CAM-TRACK panel. It only calls ``camera.track.*`` engine commands. Calibration, tracking and
reconstruction stay in Camera Core F2/F3. Every widget has an automation id (``camera.track.*``)
and the state reads and sets as JSON.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QTimer
from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, fmt, tr

MOTIONS = (("tripod", N_("Tripod")), ("handheld", N_("Handheld")), ("path", N_("Path")))
PATTERNS = (
    ("none", N_("None")),
    ("checkerboard", N_("Checkerboard")),
    ("charuco", N_("Charuco")),
    ("apriltag", N_("AprilTag")),
)


class CameraTrackPanel(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.camera.track")
        self.setWindowTitle(tr("Camera Tracking"))
        self.setModal(False)
        self.resize(560, 560)

        root = QVBoxLayout(self)
        self.hint = QLabel(tr("Solve the camera path from the selected clip or image sequence."))
        self.hint.setObjectName("camera.track.hint")
        self.hint.setWordWrap(True)
        root.addWidget(self.hint)

        root.addWidget(QLabel(tr("Clip or image sequence")))
        input_row = QHBoxLayout()
        self.input = QLineEdit()
        self.input.setObjectName("camera.track.input")
        self.browse_button = QPushButton(tr("Browse…"))
        self.browse_button.setObjectName("camera.track.browse")
        self.browse_button.clicked.connect(lambda _c=False: self.browse())
        input_row.addWidget(self.input, 1)
        input_row.addWidget(self.browse_button)
        root.addLayout(input_row)

        root.addWidget(QLabel(tr("Motion type")))
        self.motion = QComboBox()
        self.motion.setObjectName("camera.track.motion")
        for key, label in MOTIONS:
            self.motion.addItem(tr(label), key)
        root.addWidget(self.motion)

        root.addWidget(QLabel(tr("Calibration pattern")))
        self.calibration = QComboBox()
        self.calibration.setObjectName("camera.track.calibration")
        for key, label in PATTERNS:
            self.calibration.addItem(tr(label), key)
        root.addWidget(self.calibration)

        solve_row = QHBoxLayout()
        self.start_button = QPushButton(tr("Start Solve"))
        self.start_button.setObjectName("camera.track.start")
        self.start_button.clicked.connect(lambda _c=False: self.start_solve())
        self.stop_button = QPushButton(tr("Stop Solve"))
        self.stop_button.setObjectName("camera.track.stop")
        self.stop_button.clicked.connect(lambda _c=False: self.stop_solve())
        solve_row.addWidget(self.start_button)
        solve_row.addWidget(self.stop_button)
        root.addLayout(solve_row)

        root.addWidget(QLabel(tr("Result")))
        self.results = QListWidget()
        self.results.setObjectName("camera.track.results")
        root.addWidget(self.results, 1)

        root.addWidget(QLabel(tr("Metrics")))
        self.metrics = QLabel("")
        self.metrics.setObjectName("camera.track.metrics")
        self.metrics.setWordWrap(True)
        root.addWidget(self.metrics)

        export_row = QHBoxLayout()
        self.export_json_button = QPushButton(tr("Export JSON"))
        self.export_json_button.setObjectName("camera.track.export.json")
        self.export_json_button.clicked.connect(lambda _c=False: self.export("json"))
        self.export_csv_button = QPushButton(tr("Export CSV"))
        self.export_csv_button.setObjectName("camera.track.export.csv")
        self.export_csv_button.clicked.connect(lambda _c=False: self.export("csv"))
        export_row.addWidget(self.export_json_button)
        export_row.addWidget(self.export_csv_button)
        root.addLayout(export_row)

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

        self._timer = QTimer(self)
        self._timer.setInterval(400)
        self._timer.timeout.connect(self.refresh)
        self.refresh()

    def browse(self) -> None:
        path = QFileDialog.getExistingDirectory(self, tr("Choose clip or image sequence"), self.input.text())
        if path:
            self.input.setText(path)

    def start_solve(self) -> None:
        params = {
            "input": self.input.text(),
            "motion": self.motion.currentData() or "tripod",
            "calibration": self.calibration.currentData() or "none",
            "wait": False,
        }

        def started(result: Any, _blob: bytes | None) -> None:
            if isinstance(result, dict):
                self.status.setText(str(result.get("state") or ""))
            self._timer.start()
            self.refresh()

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.track.solve.start", params, on_reply=started, on_error=failed)

    def stop_solve(self) -> None:
        def stopped(result: Any, _blob: bytes | None) -> None:
            self._timer.stop()
            if isinstance(result, dict):
                self.status.setText(str(result.get("state") or ""))
            self.refresh()

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.track.solve.stop", {}, on_reply=stopped, on_error=failed)

    def export(self, kind: str) -> None:
        def done(result: Any, _blob: bytes | None) -> None:
            if isinstance(result, dict):
                self.status.setText(
                    fmt(
                        "Exported {format} ({bytes} bytes)",
                        format=str(result.get("format") or kind),
                        bytes=result.get("bytes") or 0,
                    )
                )

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.track.export", {"format": fmt}, on_reply=done, on_error=failed)

    def refresh(self) -> None:
        def got_status(result: Any, _blob: bytes | None) -> None:
            if isinstance(result, dict):
                if result.get("input"):
                    self.input.setText(str(result.get("input") or ""))
                motion = str(result.get("motion") or "")
                calib = str(result.get("calibration") or "")
                mi = self.motion.findData(motion)
                if mi >= 0:
                    self.motion.setCurrentIndex(mi)
                ci = self.calibration.findData(calib)
                if ci >= 0:
                    self.calibration.setCurrentIndex(ci)
                self.status.setText(str(result.get("state") or ""))
                metrics = result.get("metrics") if isinstance(result.get("metrics"), dict) else {}
                self.metrics.setText(self._metrics_text(metrics if isinstance(metrics, dict) else {}))
                if str(result.get("state") or "") != "running":
                    self._timer.stop()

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

    def _metrics_text(self, metrics: dict[str, Any]) -> str:
        parts = [
            f"{tr('Reprojection RMS')}: {metrics.get('reprojection_rms', '')}",
            f"{tr('Track survival')}: {metrics.get('track_survival', '')}",
            f"{tr('Drift')}: {metrics.get('drift_px_per_100', '')}",
            f"{tr('Pose count')}: {metrics.get('pose_count', '')}",
            f"{tr('Point count')}: {metrics.get('point_count', '')}",
        ]
        return " · ".join(parts)

    def ui_state(self) -> dict[str, Any]:
        return {
            "input": self.input.text(),
            "motion": self.motion.currentData(),
            "calibration": self.calibration.currentData(),
            "results": [self.results.item(i).text() for i in range(self.results.count())],
            "metrics": self.metrics.text(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "input" in patch:
            self.input.setText(str(patch["input"]))
        if "motion" in patch:
            i = self.motion.findData(str(patch["motion"]))
            if i >= 0:
                self.motion.setCurrentIndex(i)
        if "calibration" in patch:
            i = self.calibration.findData(str(patch["calibration"]))
            if i >= 0:
                self.calibration.setCurrentIndex(i)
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
