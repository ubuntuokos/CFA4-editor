"""3D View (CFA4-THREEJS-PLAN-001 G3): the project's 3D assets drawn by the engine's
``viewport3d.render``. Drag turns the free view, the wheel zooms it; "Project camera" looks through
the project's camera instead. The object list places assets as scene nodes and moves, rotates,
scales and hides them with ``scene3d.*`` commands (undoable); the selection only highlights.

Every widget has an automation id (``scene3d.view.*``) and the state reads and sets as JSON
(``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

import math
from typing import Any

from PySide6.QtCore import QPointF, Qt
from PySide6.QtGui import QImage, QMouseEvent, QPixmap, QWheelEvent
from PySide6.QtWidgets import QCheckBox, QDialog, QDoubleSpinBox, QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..i18n import N_, tr
from .scene3d_objects import Scene3dObjects

TICKS_PER_SECOND = 254_016_000_000
WIDTH, HEIGHT = 640, 360
WARNINGS = {
    "unreadable": N_("Cannot be read"),
    "no-geometry": N_("No geometry to draw"),
    "static-pose": N_("Shown without animation"),
    "no-animation": N_("The active animation is missing"),
    "too-large": N_("Too large for the preview"),
}


class ViewSurface(QLabel):
    """The frame; drag and wheel move the free view."""

    def __init__(self, view: Scene3dViewDialog) -> None:
        super().__init__()
        self.view = view
        self._last: QPointF | None = None
        self.setMinimumSize(WIDTH, HEIGHT)
        self.setAlignment(Qt.AlignmentFlag.AlignCenter)
        self.setWordWrap(True)

    def mousePressEvent(self, ev: QMouseEvent) -> None:
        if ev.button() == Qt.MouseButton.LeftButton:
            self._last = ev.position()

    def mouseMoveEvent(self, ev: QMouseEvent) -> None:
        if self._last is None:
            return
        moved = ev.position() - self._last
        self._last = ev.position()
        self.view.turn(-moved.x() * 0.5, moved.y() * 0.5)

    def mouseReleaseEvent(self, ev: QMouseEvent) -> None:
        self._last = None

    def wheelEvent(self, ev: QWheelEvent) -> None:
        self.view.zoom_by(math.pow(1.001, ev.angleDelta().y()))


class Scene3dViewDialog(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.engine = win.engine
        self.setObjectName("dialog.scene3d.view")
        self.setWindowTitle(tr("3D View"))
        self.setModal(False)
        self.yaw, self.pitch, self.zoom = 0.0, 0.0, 1.0
        self._busy = False
        self._again = False

        columns = QHBoxLayout(self)
        root = QVBoxLayout()
        columns.addLayout(root, 1)
        self.objects = Scene3dObjects(win, self.refresh)
        columns.addWidget(self.objects)
        self.surface = ViewSurface(self)
        self.surface.setObjectName("scene3d.view.surface")
        root.addWidget(self.surface, 1)
        hint = QLabel(tr("Drag to rotate, scroll to zoom."))
        hint.setObjectName("scene3d.view.hint")
        root.addWidget(hint)
        self.warnings = QLabel("")
        self.warnings.setObjectName("scene3d.view.warnings")
        self.warnings.setWordWrap(True)
        root.addWidget(self.warnings)

        row = QHBoxLayout()
        self.project_camera = QCheckBox(tr("Project camera"))
        self.project_camera.setObjectName("scene3d.view.projectCamera")
        self.project_camera.toggled.connect(lambda _on: self.refresh())
        row.addWidget(self.project_camera)
        row.addStretch(1)
        row.addWidget(QLabel(tr("Time (s):")))
        self.time = QDoubleSpinBox()
        self.time.setObjectName("scene3d.view.time")
        self.time.setRange(0.0, 86_400.0)
        self.time.setSingleStep(0.1)
        self.time.valueChanged.connect(lambda _v: self.refresh())
        row.addWidget(self.time)
        self.refresh_button = QPushButton(tr("Refresh"))
        self.refresh_button.setObjectName("scene3d.view.refresh")
        self.refresh_button.clicked.connect(lambda _c=False: self.reload())
        row.addWidget(self.refresh_button)
        close = QPushButton(tr("Close"))
        close.setObjectName("scene3d.view.close")
        close.clicked.connect(self.close)
        row.addWidget(close)
        root.addLayout(row)

    def reload(self) -> None:
        """Reads the project's objects again (after an edit elsewhere) and draws."""
        self.objects.reload()
        self.refresh()

    def turn(self, yaw: float, pitch: float) -> None:
        self.yaw = math.fmod(self.yaw + yaw, 360.0)
        self.pitch = max(-85.0, min(85.0, self.pitch + pitch))
        self._free_view()

    def zoom_by(self, factor: float) -> None:
        self.zoom = max(0.1, min(20.0, self.zoom * factor))
        self._free_view()

    def _free_view(self) -> None:
        """Moving the view leaves the project camera."""
        if self.project_camera.isChecked():
            self.project_camera.setChecked(False)  # refreshes
        else:
            self.refresh()

    def params(self) -> dict[str, Any]:
        p: dict[str, Any] = {"width": WIDTH, "height": HEIGHT, "time": round(self.time.value() * TICKS_PER_SECOND)}
        if self.objects.selected_uuid() is not None:
            p["selection"] = [self.objects.selected_uuid()]
        if not self.project_camera.isChecked():
            p["orbit"] = {"yaw": self.yaw, "pitch": self.pitch, "zoom": self.zoom}
        return p

    def refresh(self) -> None:
        """Asks for a frame; while one is on its way only the latest wish is kept."""
        if self._busy:
            self._again = True
            return
        self._busy = True
        self.engine.call("viewport3d.render", self.params(), on_reply=self._on_frame, on_error=self._on_error)

    def _on_frame(self, result: Any, data: bytes | None) -> None:
        self._busy = False
        if isinstance(result, dict) and data:
            w, h = result.get("w"), result.get("h")
            if isinstance(w, int) and isinstance(h, int) and w > 0 and h > 0 and len(data) == w * h * 4:
                image = QImage(data, w, h, w * 4, QImage.Format.Format_RGBA8888).copy()
                self.surface.setPixmap(QPixmap.fromImage(image))
            found = result.get("warnings")
            lines = {
                tr(WARNINGS[code])
                for x in (found if isinstance(found, list) else [])
                if isinstance(x, dict) and isinstance(code := x.get("code"), str) and code in WARNINGS
            }
            self.warnings.setText("\n".join(sorted(lines)))
        self._pump()

    def _on_error(self, message: str) -> None:
        self._busy = False
        self.surface.setText(message)
        self._pump()

    def _pump(self) -> None:
        if self._again:
            self._again = False
            self.refresh()

    def ui_state(self) -> dict[str, Any]:
        return {
            "yaw": self.yaw,
            "pitch": self.pitch,
            "zoom": self.zoom,
            "time": self.time.value(),
            "projectCamera": self.project_camera.isChecked(),
            "warnings": self.warnings.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        def number(key: str, current: float) -> float:
            v = patch.get(key)
            return float(v) if isinstance(v, (int, float)) and not isinstance(v, bool) and math.isfinite(v) else current

        self.yaw = math.fmod(number("yaw", self.yaw), 360.0)
        self.pitch = max(-85.0, min(85.0, number("pitch", self.pitch)))
        self.zoom = max(0.1, min(20.0, number("zoom", self.zoom)))
        if "time" in patch:
            self.time.setValue(number("time", self.time.value()))
        if "projectCamera" in patch:
            self.project_camera.setChecked(bool(patch["projectCamera"]))
        self.refresh()
