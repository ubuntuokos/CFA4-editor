"""Tools ▸ Camera Tools ▸ Camera Marks… (CFA4-CAMERA-APPS-001 CA3).

CAM-MARK base panel: 2D Plan View with grid, ft/m, zoom/fit, Inventory, Library, and
camera / FOV / marker placement. Every change goes through ``camera.mark.*`` engine
commands. Viewfinder, shot list, checks and export stay in CA4. Lengths stay in metres
in the project. Every widget has an automation id (``camera.mark.*``) and the state
reads and sets as JSON.
"""

from __future__ import annotations

import json
from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QPainter, QPaintEvent, QPen, QPolygonF
from PySide6.QtWidgets import (
    QComboBox,
    QDialog,
    QDoubleSpinBox,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, tr

UNITS = (("metres", N_("Metres")), ("feet", N_("Feet")))
INVENTORY = (
    ("wall", N_("Wall")),
    ("track", N_("Rail")),
    ("road", N_("Road")),
    ("sidewalk", N_("Sidewalk")),
    ("floor", N_("Floor")),
    ("measure", N_("Measure")),
    ("label", N_("Label")),
)
METRES_PER_FOOT = 0.3048


def _as_float(value: Any, default: float = 0.0) -> float:
    try:
        number = float(value)
    except (TypeError, ValueError):
        return default
    if number != number or number in (float("inf"), float("-inf")):
        return default
    return number


class PlanCanvas(QWidget):
    """Top-down plan with grid, elements, cameras, FOV cones and markers."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("camera.mark.plan")
        self.setMinimumSize(360, 280)
        self.snapshot: dict[str, Any] = {}
        self.unit = "metres"

    def set_snapshot(self, snapshot: dict[str, Any], unit: str) -> None:
        self.snapshot = snapshot
        self.unit = unit
        self.update()

    def paintEvent(self, _e: QPaintEvent) -> None:  # noqa: N802 (Qt)
        painter = QPainter(self)
        painter.fillRect(self.rect(), QColor(28, 30, 34))
        painter.setRenderHint(QPainter.RenderHint.Antialiasing, True)
        plan = self._active_plan()
        width_m = _as_float(plan.get("width_m"), 20.0) if plan else 20.0
        height_m = _as_float(plan.get("height_m"), 20.0) if plan else 20.0
        grid_m = _as_float(plan.get("grid_m"), 1.0) if plan else 1.0
        if grid_m <= 0.0:
            grid_m = 1.0
        viewport = self.snapshot.get("viewport") if isinstance(self.snapshot.get("viewport"), dict) else {}
        zoom = _as_float(viewport.get("zoom") if isinstance(viewport, dict) else 1.0, 1.0)
        if zoom <= 0.0:
            zoom = 1.0
        margin = 16.0
        fit_zoom = min((self.width() - 2 * margin) / max(width_m, 0.1), (self.height() - 2 * margin) / max(height_m, 0.1))
        scale = fit_zoom * zoom if viewport and not viewport.get("fit", True) else fit_zoom
        origin_x = margin
        origin_y = self.height() - margin

        def to_px(x_m: float, y_m: float) -> QPointF:
            return QPointF(origin_x + x_m * scale, origin_y - y_m * scale)

        painter.setPen(QPen(QColor(70, 74, 82), 1))
        x = 0.0
        while x <= width_m + 1e-9:
            painter.drawLine(to_px(x, 0.0), to_px(x, height_m))
            x += grid_m
        y = 0.0
        while y <= height_m + 1e-9:
            painter.drawLine(to_px(0.0, y), to_px(width_m, y))
            y += grid_m
        painter.setPen(QPen(QColor(180, 184, 190), 2))
        painter.drawRect(QRectF(to_px(0.0, height_m), to_px(width_m, 0.0)))

        plan_id = int(plan.get("id") or 0) if plan else 0
        for element in self.snapshot.get("elements") or []:
            if not isinstance(element, dict):
                continue
            if plan_id and int(element.get("plan_id") or 0) not in (0, plan_id):
                continue
            self._draw_element(painter, element, to_px)
        for camera in self.snapshot.get("cameras") or []:
            if not isinstance(camera, dict):
                continue
            if plan_id and int(camera.get("plan_id") or 0) not in (0, plan_id):
                continue
            self._draw_camera(painter, camera, to_px)
        for marker in self.snapshot.get("markers") or []:
            if not isinstance(marker, dict):
                continue
            if plan_id and int(marker.get("plan_id") or 0) not in (0, plan_id):
                continue
            self._draw_marker(painter, marker, to_px)
        painter.end()

    def _active_plan(self) -> dict[str, Any] | None:
        plans = self.snapshot.get("plans")
        if not isinstance(plans, list) or not plans:
            return None
        active = self.snapshot.get("active_plan")
        for plan in plans:
            if isinstance(plan, dict) and plan.get("id") == active:
                return plan
        first = plans[0]
        return first if isinstance(first, dict) else None

    def _draw_element(self, painter: QPainter, element: dict[str, Any], to_px: Any) -> None:
        kind = str(element.get("kind") or "wall")
        colours = {
            "wall": QColor(210, 210, 210),
            "track": QColor(180, 140, 80),
            "road": QColor(90, 90, 90),
            "sidewalk": QColor(160, 160, 150),
            "floor": QColor(70, 110, 90),
            "measure": QColor(80, 180, 220),
            "label": QColor(230, 210, 90),
        }
        painter.setPen(QPen(colours.get(kind, QColor(200, 200, 200)), 3))
        x1 = _as_float(element.get("x_m"))
        y1 = _as_float(element.get("y_m"))
        x2 = _as_float(element.get("x2_m"), x1)
        y2 = _as_float(element.get("y2_m"), y1)
        if kind == "floor":
            w = _as_float(element.get("width_m"), 1.0)
            h = _as_float(element.get("height_m"), 1.0)
            painter.drawRect(QRectF(to_px(x1, y1 + h), to_px(x1 + w, y1)))
        elif kind == "label":
            painter.drawText(to_px(x1, y1), str(element.get("text") or element.get("name") or ""))
        else:
            painter.drawLine(to_px(x1, y1), to_px(x2, y2))

    def _draw_camera(self, painter: QPainter, camera: dict[str, Any], to_px: Any) -> None:
        x = _as_float(camera.get("x_m"))
        y = _as_float(camera.get("y_m"))
        painter.setPen(QPen(QColor(80, 170, 255), 2))
        painter.setBrush(QColor(80, 170, 255))
        centre = to_px(x, y)
        painter.drawEllipse(centre, 5, 5)
        fov = camera.get("fov") if isinstance(camera.get("fov"), dict) else None
        if fov:
            left = to_px(_as_float(fov.get("left_x_m")), _as_float(fov.get("left_y_m")))
            right = to_px(_as_float(fov.get("right_x_m")), _as_float(fov.get("right_y_m")))
            painter.setBrush(QColor(80, 170, 255, 50))
            painter.drawPolygon(QPolygonF([centre, left, right]))
        painter.drawText(centre + QPointF(8, -8), str(camera.get("name") or ""))

    def _draw_marker(self, painter: QPainter, marker: dict[str, Any], to_px: Any) -> None:
        kind = str(marker.get("kind") or "actor")
        colour = QColor(230, 90, 90) if kind == "actor" else QColor(200, 120, 220)
        painter.setPen(QPen(colour, 2))
        painter.setBrush(colour)
        centre = to_px(_as_float(marker.get("x_m")), _as_float(marker.get("y_m")))
        painter.drawRect(QRectF(centre.x() - 4, centre.y() - 4, 8, 8))
        painter.drawText(centre + QPointF(8, -8), str(marker.get("name") or ""))


class CameraMarkPanel(QDialog):
    def __init__(self, win: Any, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.win = win
        self.engine = win.engine
        self.setObjectName("dialog.camera.mark")
        self.setWindowTitle(tr("Camera Marks"))
        self.setModal(False)
        self.resize(920, 640)
        self._snapshot: dict[str, Any] = {}

        root = QVBoxLayout(self)
        self.hint = QLabel(tr("Plan View, Inventory and camera marks. Viewfinder and shot list start in a later phase."))
        self.hint.setObjectName("camera.mark.hint")
        self.hint.setWordWrap(True)
        root.addWidget(self.hint)

        unit_row = QHBoxLayout()
        unit_row.addWidget(QLabel(tr("Units")))
        self.units = QComboBox()
        self.units.setObjectName("camera.mark.units")
        for key, label in UNITS:
            self.units.addItem(tr(label), key)
        self.units.currentIndexChanged.connect(lambda _i=0: self._set_units())
        unit_row.addWidget(self.units)
        self.zoom_out = QPushButton(tr("Zoom out"))
        self.zoom_out.setObjectName("camera.mark.zoom.out")
        self.zoom_out.clicked.connect(lambda _c=False: self._zoom(0.8))
        self.fit_button = QPushButton(tr("Fit"))
        self.fit_button.setObjectName("camera.mark.fit")
        self.fit_button.clicked.connect(lambda _c=False: self._fit())
        self.zoom_in = QPushButton(tr("Zoom in"))
        self.zoom_in.setObjectName("camera.mark.zoom.in")
        self.zoom_in.clicked.connect(lambda _c=False: self._zoom(1.25))
        unit_row.addWidget(self.zoom_out)
        unit_row.addWidget(self.fit_button)
        unit_row.addWidget(self.zoom_in)
        self.add_plan = QPushButton(tr("Add plan"))
        self.add_plan.setObjectName("camera.mark.plan.add")
        self.add_plan.clicked.connect(lambda _c=False: self._add_plan())
        unit_row.addWidget(self.add_plan)
        unit_row.addStretch(1)
        root.addLayout(unit_row)

        body = QHBoxLayout()
        left = QVBoxLayout()
        left.addWidget(QLabel(tr("Inventory")))
        self.inventory = QListWidget()
        self.inventory.setObjectName("camera.mark.inventory")
        for kind, label in INVENTORY:
            self.inventory.addItem(tr(label))
            item = self.inventory.item(self.inventory.count() - 1)
            if item is not None:
                item.setData(int(Qt.ItemDataRole.UserRole), kind)
        left.addWidget(self.inventory, 1)
        self.place_element = QPushButton(tr("Place element"))
        self.place_element.setObjectName("camera.mark.element.add")
        self.place_element.clicked.connect(lambda _c=False: self._place_element())
        left.addWidget(self.place_element)
        self.remove_element = QPushButton(tr("Remove"))
        self.remove_element.setObjectName("camera.mark.element.remove")
        self.remove_element.clicked.connect(lambda _c=False: self._remove_element())
        left.addWidget(self.remove_element)
        left.addWidget(QLabel(tr("Library")))
        self.library = QListWidget()
        self.library.setObjectName("camera.mark.library")
        left.addWidget(self.library, 1)
        self.place_library = QPushButton(tr("Place from Library"))
        self.place_library.setObjectName("camera.mark.library.place")
        self.place_library.clicked.connect(lambda _c=False: self._place_library())
        left.addWidget(self.place_library)
        body.addLayout(left, 1)

        centre = QVBoxLayout()
        centre.addWidget(QLabel(tr("Plan View")))
        self.plan = PlanCanvas()
        centre.addWidget(self.plan, 1)
        body.addLayout(centre, 3)

        right = QVBoxLayout()
        right.addWidget(QLabel(tr("Camera")))
        self.focal = QDoubleSpinBox()
        self.focal.setObjectName("camera.mark.focal")
        self.focal.setRange(1.0, 1200.0)
        self.focal.setValue(50.0)
        self.focal.setSuffix(" mm")
        right.addWidget(QLabel(tr("Focal length")))
        right.addWidget(self.focal)
        self.sensor_w = QDoubleSpinBox()
        self.sensor_w.setObjectName("camera.mark.sensor.width")
        self.sensor_w.setRange(1.0, 100.0)
        self.sensor_w.setValue(36.0)
        self.sensor_w.setSuffix(" mm")
        right.addWidget(QLabel(tr("Sensor width")))
        right.addWidget(self.sensor_w)
        self.sensor_h = QDoubleSpinBox()
        self.sensor_h.setObjectName("camera.mark.sensor.height")
        self.sensor_h.setRange(1.0, 100.0)
        self.sensor_h.setValue(24.0)
        self.sensor_h.setSuffix(" mm")
        right.addWidget(QLabel(tr("Sensor height")))
        right.addWidget(self.sensor_h)
        self.heading = QDoubleSpinBox()
        self.heading.setObjectName("camera.mark.heading")
        self.heading.setRange(-360.0, 360.0)
        self.heading.setValue(0.0)
        right.addWidget(QLabel(tr("Camera heading")))
        right.addWidget(self.heading)
        self.place_camera = QPushButton(tr("Place camera"))
        self.place_camera.setObjectName("camera.mark.camera.add")
        self.place_camera.clicked.connect(lambda _c=False: self._place_camera())
        right.addWidget(self.place_camera)
        self.place_actor = QPushButton(tr("Place actor"))
        self.place_actor.setObjectName("camera.mark.marker.actor")
        self.place_actor.clicked.connect(lambda _c=False: self._place_marker("actor"))
        right.addWidget(self.place_actor)
        self.place_equipment = QPushButton(tr("Place equipment"))
        self.place_equipment.setObjectName("camera.mark.marker.equipment")
        self.place_equipment.clicked.connect(lambda _c=False: self._place_marker("equipment"))
        right.addWidget(self.place_equipment)
        self.set_key = QPushButton(tr("Set path key"))
        self.set_key.setObjectName("camera.mark.camera.key")
        self.set_key.clicked.connect(lambda _c=False: self._set_path_key())
        right.addWidget(self.set_key)
        self.import_json = QPushButton(tr("Import JSON"))
        self.import_json.setObjectName("camera.mark.import")
        self.import_json.clicked.connect(lambda _c=False: self._import_round_trip())
        right.addWidget(self.import_json)
        right.addStretch(1)
        body.addLayout(right, 1)
        root.addLayout(body, 1)

        later = QHBoxLayout()
        later.addWidget(QLabel(tr("Viewfinder")))
        self.viewfinder = QLabel("")
        self.viewfinder.setObjectName("camera.mark.viewfinder")
        later.addWidget(self.viewfinder)
        later.addWidget(QLabel(tr("Shot list")))
        self.shots = QListWidget()
        self.shots.setObjectName("camera.mark.shots")
        later.addWidget(self.shots, 1)
        later.addWidget(QLabel(tr("Checks")))
        self.checks = QListWidget()
        self.checks.setObjectName("camera.mark.checks")
        later.addWidget(self.checks, 1)
        root.addLayout(later)

        self.status = QLabel("")
        self.status.setObjectName("camera.mark.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)

        buttons = QHBoxLayout()
        self.refresh_button = QPushButton(tr("Refresh"))
        self.refresh_button.setObjectName("camera.mark.refresh")
        self.refresh_button.clicked.connect(lambda _c=False: self.refresh())
        close = QPushButton(tr("Close"))
        close.setObjectName("camera.mark.close")
        close.clicked.connect(self.close)
        buttons.addWidget(self.refresh_button)
        buttons.addStretch(1)
        buttons.addWidget(close)
        root.addLayout(buttons)
        self.refresh()

    def refresh(self) -> None:
        def got_plan(result: Any, _blob: bytes | None) -> None:
            self._snapshot = result if isinstance(result, dict) else {}
            unit = str(self._snapshot.get("display_unit") or "metres")
            self.units.blockSignals(True)
            self.units.setCurrentIndex(1 if unit == "feet" else 0)
            self.units.blockSignals(False)
            self.plan.set_snapshot(self._snapshot, unit)
            self.library.clear()
            for item in self._snapshot.get("library") or []:
                if isinstance(item, dict):
                    self.library.addItem(str(item.get("name") or item.get("id") or ""))
                    row = self.library.item(self.library.count() - 1)
                    if row is not None:
                        row.setData(int(Qt.ItemDataRole.UserRole), item.get("id"))
            self.status.setText("")

        def got_shots(result: Any, _blob: bytes | None) -> None:
            self.shots.clear()
            rows = result.get("shots") if isinstance(result, dict) else None
            for row in rows if isinstance(rows, list) else []:
                if isinstance(row, dict):
                    self.shots.addItem(str(row.get("name") or row.get("id") or ""))

        def got_preview(result: Any, _blob: bytes | None) -> None:
            cameras = result.get("cameras") if isinstance(result, dict) else 0
            self.viewfinder.setText(str(cameras if isinstance(cameras, int) else 0))

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute("camera.mark.plan.get", {}, on_reply=got_plan, on_error=failed)
        self.engine.execute("camera.mark.shot.list", {}, on_reply=got_shots, on_error=failed)
        self.engine.execute("camera.mark.viewfinder.preview", {}, on_reply=got_preview, on_error=failed)

    def _run(self, command: str, params: dict[str, Any]) -> None:
        def ok(_result: Any, _blob: bytes | None) -> None:
            self.refresh()

        def failed(message: str) -> None:
            self.status.setText(message)

        self.engine.execute(command, params, on_reply=ok, on_error=failed)

    def _active_plan_id(self) -> int:
        active = self._snapshot.get("active_plan")
        return int(active) if isinstance(active, int) else 0

    def _set_units(self) -> None:
        unit = self.units.currentData()
        if unit not in ("metres", "feet"):
            return
        self._run("camera.mark.import.json", {"merge": True, "json": json.dumps({"display_unit": unit})})

    def _zoom(self, factor: float) -> None:
        self._run("camera.mark.plan.add", {"zoom_factor": factor})

    def _fit(self) -> None:
        self._run("camera.mark.plan.add", {"fit": True, "view_w": float(self.plan.width()), "view_h": float(self.plan.height())})

    def _add_plan(self) -> None:
        self._run("camera.mark.plan.add", {"name": "Plan"})

    def _place_element(self) -> None:
        item = self.inventory.currentItem()
        kind = item.data(int(Qt.ItemDataRole.UserRole)) if item is not None else "wall"
        self._run(
            "camera.mark.element.add",
            {"kind": kind or "wall", "plan_id": self._active_plan_id(), "x_m": 1.0, "y_m": 1.0, "x2_m": 5.0, "y2_m": 1.0},
        )

    def _remove_element(self) -> None:
        elements = self._snapshot.get("elements")
        if not isinstance(elements, list) or not elements:
            return
        last = elements[-1]
        if isinstance(last, dict) and last.get("id"):
            self._run("camera.mark.element.remove", {"id": last["id"]})

    def _place_library(self) -> None:
        item = self.library.currentItem()
        if item is None:
            return
        library_id = item.data(int(Qt.ItemDataRole.UserRole))
        self._run("camera.mark.element.add", {"library_id": library_id, "plan_id": self._active_plan_id(), "x_m": 2.0, "y_m": 2.0})

    def _place_camera(self) -> None:
        self._run(
            "camera.mark.camera.add",
            {
                "kind": "camera",
                "plan_id": self._active_plan_id(),
                "x_m": 2.0,
                "y_m": 2.0,
                "heading_deg": float(self.heading.value()),
                "focal_length_mm": float(self.focal.value()),
                "sensor_width_mm": float(self.sensor_w.value()),
                "sensor_height_mm": float(self.sensor_h.value()),
            },
        )

    def _place_marker(self, kind: str) -> None:
        self._run("camera.mark.camera.add", {"kind": kind, "plan_id": self._active_plan_id(), "x_m": 3.0, "y_m": 3.0})

    def _set_path_key(self) -> None:
        cameras = self._snapshot.get("cameras")
        if not isinstance(cameras, list) or not cameras:
            return
        last = cameras[-1]
        if not isinstance(last, dict) or not last.get("id"):
            return
        self._run(
            "camera.mark.camera.set",
            {
                "id": last["id"],
                "key": {
                    "time": 0,
                    "x_m": last.get("x_m") or 0.0,
                    "y_m": last.get("y_m") or 0.0,
                    "heading_deg": last.get("heading_deg") or 0.0,
                    "focal_length_mm": last.get("focal_length_mm") or 50.0,
                },
            },
        )

    def _import_round_trip(self) -> None:
        payload = {
            "display_unit": self._snapshot.get("display_unit") or "metres",
            "active_plan": self._snapshot.get("active_plan") or 0,
            "viewport": self._snapshot.get("viewport") or {},
            "plans": self._snapshot.get("plans") or [],
            "elements": self._snapshot.get("elements") or [],
            "library": self._snapshot.get("library") or [],
            "cameras": [
                {k: v for k, v in cam.items() if k != "fov"} for cam in (self._snapshot.get("cameras") or []) if isinstance(cam, dict)
            ],
            "markers": self._snapshot.get("markers") or [],
        }
        self._run("camera.mark.import.json", {"json": json.dumps(payload)})

    def ui_state(self) -> dict[str, Any]:
        return {
            "units": self.units.currentData(),
            "plan": self._snapshot,
            "inventory": [self.inventory.item(i).text() for i in range(self.inventory.count())],
            "library": [self.library.item(i).text() for i in range(self.library.count())],
            "viewfinder": self.viewfinder.text(),
            "shots": [self.shots.item(i).text() for i in range(self.shots.count())],
            "checks": [self.checks.item(i).text() for i in range(self.checks.count())],
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "units" in patch:
            i = self.units.findData(patch["units"])
            if i >= 0:
                self.units.setCurrentIndex(i)
        if "viewfinder" in patch:
            self.viewfinder.setText(str(patch["viewfinder"]))
        if "status" in patch:
            self.status.setText(str(patch["status"]))


def open_camera_mark(win: Any) -> CameraMarkPanel:
    """Shows the panel (one per window) with a fresh plan."""
    dlg = getattr(win, "camera_mark_panel", None)
    if dlg is None:
        dlg = CameraMarkPanel(win, win)
        win.camera_mark_panel = dlg
    dlg.refresh()
    dlg.show()
    dlg.raise_()
    dlg.activateWindow()
    return dlg
