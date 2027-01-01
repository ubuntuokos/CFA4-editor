"""The object list of the 3D View (CFA4-THREEJS-PLAN-001 G3): the project's scene nodes, with
placing an asset, removing a node, visibility and position / rotation / scale. Every change is one
``scene3d.addNode`` / ``setNode`` / ``removeNode`` command; the widget stores nothing.

Automation ids: ``scene3d.view.objects.*``; state as JSON (``ui_state`` / ``set_ui_state``).
"""

from __future__ import annotations

import math
from collections.abc import Callable
from typing import Any

from PySide6.QtCore import Qt
from PySide6.QtGui import QQuaternion
from PySide6.QtWidgets import (
    QCheckBox,
    QComboBox,
    QDoubleSpinBox,
    QGridLayout,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from ..i18n import N_, tr

ROWS = (
    ("translation", N_("Position"), 0.1, -1_000_000.0, 1_000_000.0, 0.0),
    ("rotation", N_("Rotation"), 5.0, -360.0, 360.0, 0.0),
    ("scale", N_("Scale"), 0.1, -10_000.0, 10_000.0, 1.0),
)
UUID_ROLE = int(Qt.ItemDataRole.UserRole)


def numbers(value: Any, count: int, default: float) -> list[float]:
    """``count`` finite numbers out of ``value``; anything else gives the defaults."""
    if isinstance(value, list) and len(value) == count:
        if all(isinstance(x, (int, float)) and not isinstance(x, bool) and math.isfinite(x) for x in value):
            return [float(x) for x in value]
    return [default] * count


class Scene3dObjects(QWidget):
    def __init__(self, win: Any, changed: Callable[[], None]) -> None:
        super().__init__()
        self.engine = win.engine
        self.changed = changed
        self._nodes: dict[str, dict[str, Any]] = {}
        self._select_next: str | None = None
        self.setObjectName("scene3d.view.objects")
        self.setFixedWidth(280)

        root = QVBoxLayout(self)
        root.setContentsMargins(0, 0, 0, 0)
        root.addWidget(QLabel(tr("Objects")))
        self.list = QListWidget()
        self.list.setObjectName("scene3d.view.objects.list")
        self.list.currentRowChanged.connect(lambda _row: self._show_current())
        root.addWidget(self.list, 1)

        add_row = QHBoxLayout()
        self.asset = QComboBox()
        self.asset.setObjectName("scene3d.view.objects.asset")
        add_row.addWidget(self.asset, 1)
        self.add_button = QPushButton(tr("Add"))
        self.add_button.setObjectName("scene3d.view.objects.add")
        self.add_button.clicked.connect(lambda _c=False: self.add())
        add_row.addWidget(self.add_button)
        root.addLayout(add_row)

        self.visible = QCheckBox(tr("Visible"))
        self.visible.setObjectName("scene3d.view.objects.visible")
        self.visible.clicked.connect(lambda on: self._set({"visible": bool(on)}))
        root.addWidget(self.visible)
        grid = QGridLayout()
        self.fields: dict[str, list[QDoubleSpinBox]] = {}
        for row, (key, label, step, low, high, _default) in enumerate(ROWS):
            grid.addWidget(QLabel(tr(label)), row, 0)
            boxes = []
            for axis, name in enumerate("xyz"):
                box = QDoubleSpinBox()
                box.setObjectName(f"scene3d.view.objects.{key}.{name}")
                box.setRange(low, high)
                box.setDecimals(3)
                box.setSingleStep(step)
                box.setKeyboardTracking(False)  # one command per entered value
                box.valueChanged.connect(lambda _v, k=key: self._transform(k))
                grid.addWidget(box, row, axis + 1)
                boxes.append(box)
            self.fields[key] = boxes
        root.addLayout(grid)
        self.remove_button = QPushButton(tr("Remove"))
        self.remove_button.setObjectName("scene3d.view.objects.remove")
        self.remove_button.clicked.connect(lambda _c=False: self.remove())
        root.addWidget(self.remove_button)
        self.status = QLabel("")
        self.status.setObjectName("scene3d.view.objects.status")
        self.status.setWordWrap(True)
        root.addWidget(self.status)
        self._show_current(redraw=False)

    def selected_uuid(self) -> str | None:
        item = self.list.currentItem()
        return None if item is None else str(item.data(UUID_ROLE))

    def move_along(self, axis: int, units: float) -> None:
        """Adds ``units`` to one translation coordinate of the selected node (the gizmo drag)."""
        node = self._nodes.get(self.selected_uuid() or "")
        if node is None or axis not in (0, 1, 2) or not math.isfinite(units) or units == 0.0:
            return
        raw = node.get("transform")
        value = numbers(raw.get("translation") if isinstance(raw, dict) else None, 3, 0.0)
        value[axis] += units
        self._set({"translation": value})

    def reload(self) -> None:
        self.engine.execute("scene3d.snapshot", {}, on_reply=self._loaded, on_error=self._failed)

    def _loaded(self, result: Any, _blob: bytes | None) -> None:
        scene = result.get("scene") if isinstance(result, dict) else None
        scene = scene if isinstance(scene, dict) else {}
        keep = self._select_next or self.selected_uuid()
        self._select_next = None

        asset = self.asset.currentData()
        self.asset.clear()
        for a in scene.get("assets") or []:
            if isinstance(a, dict) and isinstance(a.get("uuid"), str):
                self.asset.addItem(str(a.get("name", "")), a["uuid"])
        self.asset.setCurrentIndex(max(0, self.asset.findData(asset)))
        self.add_button.setEnabled(self.asset.count() > 0)

        self.list.blockSignals(True)
        self.list.clear()
        self._nodes = {}
        for n in scene.get("nodes") or []:
            if isinstance(n, dict) and isinstance(n.get("uuid"), str):
                self._nodes[n["uuid"]] = n
                item = QListWidgetItem(str(n.get("name", "")))
                item.setData(UUID_ROLE, n["uuid"])
                self.list.addItem(item)
                if n["uuid"] == keep:
                    self.list.setCurrentItem(item)
        self.list.blockSignals(False)
        self._show_current(redraw=False)
        self.changed()

    def _show_current(self, redraw: bool = True) -> None:
        node = self._nodes.get(self.selected_uuid() or "")
        for widget in [self.visible, self.remove_button, *(b for boxes in self.fields.values() for b in boxes)]:
            widget.setEnabled(node is not None)
        node = node or {}
        self.visible.setChecked(node.get("visible", True) is not False)
        raw = node.get("transform")
        t = raw if isinstance(raw, dict) else {}
        x, y, z, w = numbers(t.get("rotation"), 4, 0.0) if "rotation" in t else [0.0, 0.0, 0.0, 1.0]
        angles = QQuaternion(w, x, y, z).toEulerAngles()
        values = {
            "translation": numbers(t.get("translation"), 3, 0.0),
            "rotation": [angles.x(), angles.y(), angles.z()],
            "scale": numbers(t.get("scale"), 3, 1.0),
        }
        for key, boxes in self.fields.items():
            for box, value in zip(boxes, values[key], strict=True):
                box.blockSignals(True)
                box.setValue(value)
                box.blockSignals(False)
        if redraw:
            self.changed()

    def _transform(self, key: str) -> None:
        a, b, c = (box.value() for box in self.fields[key])
        value: list[float] = [a, b, c]
        if key == "rotation":
            q = QQuaternion.fromEulerAngles(a, b, c)
            value = [q.x(), q.y(), q.z(), q.scalar()]
        self._set({key: value})

    def _set(self, change: dict[str, Any]) -> None:
        uuid = self.selected_uuid()
        if uuid is None:
            return

        def done(_result: Any, _blob: bytes | None) -> None:
            self.status.setText("")
            self.reload()

        self.engine.execute("scene3d.setNode", {"uuid": uuid, **change}, on_reply=done, on_error=self._failed)

    def add(self) -> None:
        asset = self.asset.currentData()
        if asset is None:
            return

        def done(result: Any, _blob: bytes | None) -> None:
            uuid = result.get("uuid") if isinstance(result, dict) else None
            self._select_next = uuid if isinstance(uuid, str) else None
            self.status.setText("")
            self.reload()

        params = {"name": self.asset.currentText(), "assetUuid": asset}
        self.engine.execute("scene3d.addNode", params, on_reply=done, on_error=self._failed)

    def remove(self) -> None:
        uuid = self.selected_uuid()
        if uuid is None:
            return

        def done(_result: Any, _blob: bytes | None) -> None:
            self.status.setText("")
            self.reload()

        self.engine.execute("scene3d.removeNode", {"uuid": uuid}, on_reply=done, on_error=self._failed)

    def _failed(self, message: str) -> None:
        self.status.setText(message)

    def ui_state(self) -> dict[str, Any]:
        return {
            "objects": [self.list.item(i).text() for i in range(self.list.count())],
            "selected": self.selected_uuid(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "selected" in patch:
            for i in range(self.list.count()):
                if self.list.item(i).data(UUID_ROLE) == patch["selected"]:
                    self.list.setCurrentRow(i)
