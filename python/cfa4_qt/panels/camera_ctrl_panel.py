"""Tools ▸ Camera Tools ▸ Object Tracking and Control… (CFA4-CAMERA-APPS-001 CA2).

CAM-CTRL panel: source, tracking boxes, track list, sandboxed script editor, output log.
Every action goes through ``camera.ctrl.*`` engine commands. Every widget has an automation
id (``camera.ctrl.*``) and the state reads and sets as JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

from pathlib import Path
from typing import Any

from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QFileDialog,
    QHBoxLayout,
    QLabel,
    QLineEdit,
    QListWidget,
    QPlainTextEdit,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..camera_ctrl_script import ScriptError, run_script
from ..i18n import tr


class CameraCtrlPanel(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.camera.ctrl")
        self.setWindowTitle(tr("Object Tracking and Control"))
        self.setModal(False)
        self.resize(560, 640)

        root = QVBoxLayout(self)
        self.hint = QLabel(tr("Follow objects in the picture, run a script, and fire control commands."))
        self.hint.setObjectName("camera.ctrl.hint")
        self.hint.setWordWrap(True)
        root.addWidget(self.hint)

        root.addWidget(QLabel(tr("Clip or camera")))
        self.source = QComboBox()
        self.source.setObjectName("camera.ctrl.source")
        self.source.setEditable(True)
        root.addWidget(self.source)

        root.addWidget(QLabel(tr("Tracking boxes")))
        box_row = QHBoxLayout()
        self.box_x = QLineEdit("40")
        self.box_x.setObjectName("camera.ctrl.box.x")
        self.box_y = QLineEdit("50")
        self.box_y.setObjectName("camera.ctrl.box.y")
        self.box_w = QLineEdit("24")
        self.box_w.setObjectName("camera.ctrl.box.w")
        self.box_h = QLineEdit("24")
        self.box_h.setObjectName("camera.ctrl.box.h")
        for widget, label in (
            (self.box_x, tr("Position X")),
            (self.box_y, tr("Position Y")),
            (self.box_w, tr("Width")),
            (self.box_h, tr("Height")),
        ):
            box_row.addWidget(QLabel(label))
            box_row.addWidget(widget)
        self.add_box_button = QPushButton(tr("Add box"))
        self.add_box_button.setObjectName("camera.ctrl.box.add")
        self.add_box_button.clicked.connect(lambda _c=False: self.add_box())
        box_row.addWidget(self.add_box_button)
        root.addLayout(box_row)
        self.boxes = QListWidget()
        self.boxes.setObjectName("camera.ctrl.boxes")
        root.addWidget(self.boxes, 1)

        track_row = QHBoxLayout()
        self.start_button = QPushButton(tr("Start tracking"))
        self.start_button.setObjectName("camera.ctrl.track.start")
        self.start_button.clicked.connect(lambda _c=False: self.start_tracking())
        self.stop_button = QPushButton(tr("Stop tracking"))
        self.stop_button.setObjectName("camera.ctrl.track.stop")
        self.stop_button.clicked.connect(lambda _c=False: self.stop_tracking())
        self.clear_button = QPushButton(tr("Clear tracks"))
        self.clear_button.setObjectName("camera.ctrl.track.clear")
        self.clear_button.clicked.connect(lambda _c=False: self.clear_tracks())
        track_row.addWidget(self.start_button)
        track_row.addWidget(self.stop_button)
        track_row.addWidget(self.clear_button)
        root.addLayout(track_row)

        root.addWidget(QLabel(tr("Track list")))
        self.tracks = QListWidget()
        self.tracks.setObjectName("camera.ctrl.tracks")
        root.addWidget(self.tracks, 1)

        root.addWidget(QLabel(tr("Script")))
        self.script = QPlainTextEdit()
        self.script.setObjectName("camera.ctrl.script")
        self.script.setReadOnly(False)
        root.addWidget(self.script, 1)
        script_row = QHBoxLayout()
        self.load_button = QPushButton(tr("Load script…"))
        self.load_button.setObjectName("camera.ctrl.script.load")
        self.load_button.clicked.connect(lambda _c=False: self.load_script())
        self.run_button = QPushButton(tr("Run script"))
        self.run_button.setObjectName("camera.ctrl.script.run")
        self.run_button.clicked.connect(lambda _c=False: self.run_user_script())
        self.script_stop_button = QPushButton(tr("Stop script"))
        self.script_stop_button.setObjectName("camera.ctrl.script.stop")
        self.script_stop_button.clicked.connect(lambda _c=False: self.stop_script())
        script_row.addWidget(self.load_button)
        script_row.addWidget(self.run_button)
        script_row.addWidget(self.script_stop_button)
        root.addLayout(script_row)

        bind_row = QHBoxLayout()
        self.bind_event = QComboBox()
        self.bind_event.setObjectName("camera.ctrl.binding.event")
        self.bind_event.addItems(["lock", "loss", "drift", "zone", "delta"])
        self.bind_command = QLineEdit("markers.add")
        self.bind_command.setObjectName("camera.ctrl.binding.command")
        self.bind_button = QPushButton(tr("Set binding"))
        self.bind_button.setObjectName("camera.ctrl.binding.set")
        self.bind_button.clicked.connect(lambda _c=False: self.set_binding())
        bind_row.addWidget(QLabel(tr("Event")))
        bind_row.addWidget(self.bind_event)
        bind_row.addWidget(QLabel(tr("Command")))
        bind_row.addWidget(self.bind_command)
        bind_row.addWidget(self.bind_button)
        root.addLayout(bind_row)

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

    def _append_log(self, line: str) -> None:
        current = self.log.toPlainText()
        self.log.setPlainText((current + "\n" + line).strip())

    def add_box(self) -> None:
        try:
            x = float(self.box_x.text())
            y = float(self.box_y.text())
            w = float(self.box_w.text())
            h = float(self.box_h.text())
        except ValueError:
            self.status.setText(tr("The box is empty or not a number."))
            return
        if w <= 0 or h <= 0:
            self.status.setText(tr("The box is empty or not a number."))
            return
        self.boxes.addItem(f"{x:g},{y:g},{w:g},{h:g}")

    def _boxes_payload(self) -> list[dict[str, float | int]]:
        out: list[dict[str, float | int]] = []
        for i in range(self.boxes.count()):
            item = self.boxes.item(i)
            if item is None:
                continue
            parts = item.text().split(",")
            if len(parts) != 4:
                continue
            try:
                x, y, w, h = (float(p) for p in parts)
            except ValueError:
                continue
            out.append({"id": i + 1, "x": x, "y": y, "w": w, "h": h})
        return out

    def start_tracking(self) -> None:
        source = self.source.currentText().strip() or "synthetic"
        params: dict[str, Any] = {"source": source, "boxes": self._boxes_payload(), "frames": 120, "fps": 30}
        if source == "synthetic":
            params["synthetic"] = {"width": 160, "height": 120}

        def got(result: Any, _blob: bytes | None) -> None:
            self.status.setText(tr("Tracking started"))
            self._fill_tracks(result)
            self.refresh()

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.ctrl.track.start", params, on_reply=got, on_error=failed)

    def stop_tracking(self) -> None:
        def got(_result: Any, _blob: bytes | None) -> None:
            self.status.setText(tr("Tracking stopped"))
            self.refresh()

        self.engine.execute("camera.ctrl.track.stop", {}, on_reply=got, on_error=lambda m: self.status.setText(m))

    def clear_tracks(self) -> None:
        self.engine.execute("camera.ctrl.track.clear", {}, on_reply=lambda _r, _b: self.refresh(), on_error=lambda m: self.status.setText(m))

    def load_script(self) -> None:
        path, _filt = QFileDialog.getOpenFileName(self, tr("Load a Python script"), "", "Python (*.py);;All (*)")
        if not path:
            return
        try:
            text = Path(path).read_text(encoding="utf-8")
        except OSError as exc:
            self.status.setText(str(exc))
            return
        self.script.setPlainText(text)
        self._append_log(path)

    def _execute_sync(self, command: str, params: dict[str, Any]) -> Any:
        holder: dict[str, Any] = {}

        def got(result: Any, _blob: bytes | None) -> None:
            holder["result"] = result

        def failed(message: str) -> None:
            holder["error"] = message

        self.engine.execute(command, params, on_reply=got, on_error=failed)
        if "error" in holder:
            raise ScriptError(str(holder["error"]))
        return holder.get("result")

    def run_user_script(self) -> None:
        source = self.script.toPlainText()

        def armed(_result: Any, _blob: bytes | None) -> None:
            try:
                lines = run_script(source, self._execute_sync)
            except ScriptError as exc:
                self.status.setText(tr("Script failed") + ": " + str(exc))
                self._append_log(str(exc))
                self.engine.execute("camera.ctrl.script.stop", {}, on_reply=lambda _r, _b: None, on_error=lambda _m: None)
                return
            for line in lines:
                self._append_log(line)
            self.status.setText("")
            self.engine.execute("camera.ctrl.script.stop", {}, on_reply=lambda _r, _b: None, on_error=lambda _m: None)

        def failed(message: str) -> None:
            self.status.setText(tr("Script failed") + ": " + message)

        self.engine.execute("camera.ctrl.script.run", {"source": source}, on_reply=armed, on_error=failed)

    def stop_script(self) -> None:
        def got(_result: Any, _blob: bytes | None) -> None:
            self.status.setText(tr("Script stopped"))

        self.engine.execute("camera.ctrl.script.stop", {}, on_reply=got, on_error=lambda m: self.status.setText(m))

    def set_binding(self) -> None:
        params = {"event": self.bind_event.currentText(), "command": self.bind_command.text().strip()}
        self.engine.execute("camera.ctrl.binding.set", params, on_reply=lambda _r, _b: self.refresh(), on_error=lambda m: self.status.setText(m))

    def _fill_tracks(self, result: Any) -> None:
        self.tracks.clear()
        tracks = result.get("tracks") if isinstance(result, dict) else None
        for track in tracks if isinstance(tracks, list) else []:
            if not isinstance(track, dict):
                continue
            flags = []
            if track.get("lost"):
                flags.append(tr("Lost"))
            if track.get("drift"):
                flags.append(tr("Drift"))
            conf = track.get("confidence", "")
            label = str(track.get("label") or track.get("id") or "")
            extra = (" " + " ".join(flags)) if flags else ""
            self.tracks.addItem(f"{label} {tr('Confidence')} {conf}{extra}")

    def refresh(self) -> None:
        def got(result: Any, _blob: bytes | None) -> None:
            source = result.get("source") if isinstance(result, dict) else ""
            text = str(source or "")
            if text and self.source.findText(text) < 0:
                self.source.addItem(text)
            if text:
                self.source.setCurrentText(text)
            self.boxes.clear()
            boxes = result.get("boxes") if isinstance(result, dict) else None
            for box in boxes if isinstance(boxes, list) else []:
                if isinstance(box, dict):
                    self.boxes.addItem(f"{box.get('x', 0)},{box.get('y', 0)},{box.get('w', 0)},{box.get('h', 0)}")
            self._fill_tracks(result if isinstance(result, dict) else {})
            log = result.get("log") if isinstance(result, dict) else None
            if isinstance(log, list) and log:
                self.log.setPlainText("\n".join(str(x) for x in log))
            self.status.setText("")

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.ctrl.track.list", {}, on_reply=got, on_error=failed)

    def ui_state(self) -> dict[str, Any]:
        return {
            "source": self.source.currentText(),
            "boxes": [self.boxes.item(i).text() for i in range(self.boxes.count()) if self.boxes.item(i) is not None],
            "tracks": [self.tracks.item(i).text() for i in range(self.tracks.count()) if self.tracks.item(i) is not None],
            "script": self.script.toPlainText(),
            "log": self.log.toPlainText(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "source" in patch:
            self.source.setCurrentText(str(patch["source"]))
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
