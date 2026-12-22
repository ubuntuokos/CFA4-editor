"""Tools ▸ Camera Tools ▸ Object Tracking and Control… (CFA4-CAMERA-APPS-001 CA1).

Skeleton panel for CAM-CTRL. It only calls ``camera.ctrl.*`` engine commands. Tracking, scripts
and bindings belong to CA2. Every widget has an automation id (``camera.ctrl.*``) and the state
reads and sets as JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

from typing import Any

from PySide6.QtWidgets import (
    QDialog,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QPlainTextEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import tr


class CameraCtrlPanel(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.camera.ctrl")
        self.setWindowTitle(tr("Object Tracking and Control"))
        self.setModal(False)
        self.resize(520, 480)

        root = QVBoxLayout(self)
        self.hint = QLabel(tr("This panel is a skeleton. Tracking starts in a later phase."))
        self.hint.setObjectName("camera.ctrl.hint")
        self.hint.setWordWrap(True)
        root.addWidget(self.hint)

        root.addWidget(QLabel(tr("Source")))
        self.source = QLabel("")
        self.source.setObjectName("camera.ctrl.source")
        root.addWidget(self.source)

        root.addWidget(QLabel(tr("Tracking boxes")))
        self.boxes = QListWidget()
        self.boxes.setObjectName("camera.ctrl.boxes")
        root.addWidget(self.boxes, 1)

        root.addWidget(QLabel(tr("Track list")))
        self.tracks = QListWidget()
        self.tracks.setObjectName("camera.ctrl.tracks")
        root.addWidget(self.tracks, 1)

        root.addWidget(QLabel(tr("Script")))
        self.script = QPlainTextEdit()
        self.script.setObjectName("camera.ctrl.script")
        self.script.setReadOnly(True)
        root.addWidget(self.script, 1)

        root.addWidget(QLabel(tr("Output log")))
        self.log = QPlainTextEdit()
        self.log.setObjectName("camera.ctrl.log")
        self.log.setReadOnly(True)
        root.addWidget(self.log, 1)

        self.status = QLabel("")
        self.status.setObjectName("camera.ctrl.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)

        buttons = QHBoxLayout()
        self.refresh_button = QPushButton(tr("Refresh"))
        self.refresh_button.setObjectName("camera.ctrl.refresh")
        self.refresh_button.clicked.connect(lambda _c=False: self.refresh())
        close = QPushButton(tr("Close"))
        close.setObjectName("camera.ctrl.close")
        close.clicked.connect(self.close)
        buttons.addWidget(self.refresh_button)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)
        self.refresh()

    def refresh(self) -> None:
        def got(result: Any, _blob: bytes | None) -> None:
            source = result.get("source") if isinstance(result, dict) else ""
            self.source.setText(str(source or ""))
            self.boxes.clear()
            boxes = result.get("boxes") if isinstance(result, dict) else None
            for box in boxes if isinstance(boxes, list) else []:
                if isinstance(box, dict):
                    self.boxes.addItem(str(box.get("id", "")))
            self.tracks.clear()
            tracks = result.get("tracks") if isinstance(result, dict) else None
            for track in tracks if isinstance(tracks, list) else []:
                if isinstance(track, dict):
                    self.tracks.addItem(str(track.get("label") or track.get("id") or ""))
            self.status.setText("")

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.ctrl.track.list", {}, on_reply=got, on_error=failed)

    def ui_state(self) -> dict[str, Any]:
        return {
            "source": self.source.text(),
            "boxes": [self.boxes.item(i).text() for i in range(self.boxes.count())],
            "tracks": [self.tracks.item(i).text() for i in range(self.tracks.count())],
            "script": self.script.toPlainText(),
            "log": self.log.toPlainText(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "source" in patch:
            self.source.setText(str(patch["source"]))
        if "script" in patch:
            self.script.setPlainText(str(patch["script"]))
        if "log" in patch:
            self.log.setPlainText(str(patch["log"]))
        if "status" in patch:
            self.status.setText(str(patch["status"]))


def open_camera_ctrl(win: Any) -> CameraCtrlPanel:
    """Shows the panel (one per window) with a fresh list."""
    dlg = getattr(win, "camera_ctrl_panel", None)
    if dlg is None:
        dlg = CameraCtrlPanel(win, win)
        win.camera_ctrl_panel = dlg
    dlg.refresh()
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    return dlg
