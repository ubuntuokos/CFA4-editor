"""The object list of the 3D View (CFA4-THREEJS-PLAN-001 G3): the project's scene nodes, with
the project's scenes, placing an asset, grouping, prefabs, removing a node, visibility and position / rotation / scale. Every change is one
``scene3d.addNode`` / ``setNode`` / ``removeNode`` / ``*Prefab`` / ``*Scene`` command; the widget stores nothing.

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


def tree(nodes: dict[str, dict[str, Any]]) -> list[tuple[str, int]]:
    """``(uuid, depth)`` in tree order; a node with a missing or circular parent is shown at the top."""
    children: dict[str, list[str]] = {}
    roots: list[str] = []
    for uuid, node in nodes.items():
        parent = node.get("parent")
        if isinstance(parent, str) and parent in nodes and parent != uuid:
            children.setdefault(parent, []).append(uuid)
        else:
            roots.append(uuid)
    out: list[tuple[str, int]] = []
    seen: set[str] = set()
    for start in [*roots, *nodes]:  # the second pass picks up nodes caught in a cycle
        stack = [(start, 0)]
        while stack:
            uuid, depth = stack.pop()
            if uuid not in seen:
                seen.add(uuid)
                out.append((uuid, depth))
                stack.extend((c, depth + 1) for c in reversed(children.get(uuid, [])))
    return out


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
        scene_row = QHBoxLayout()
        scene_row.addWidget(QLabel(tr("Scene")))
        self.scene = QComboBox()
        self.scene.setObjectName("scene3d.view.objects.scene")
        self.scene.setEditable(True)  # typing a name and leaving the box renames the scene
        self.scene.setInsertPolicy(QComboBox.InsertPolicy.NoInsert)
        self.scene.activated.connect(lambda _i: self.open_scene())
        typed = self.scene.lineEdit()
        if typed is not None:
            typed.editingFinished.connect(self.rename_scene)
        scene_row.addWidget(self.scene, 1)
        self.new_scene_button = QPushButton(tr("New"))
        self.new_scene_button.setObjectName("scene3d.view.objects.addScene")
        self.new_scene_button.clicked.connect(lambda _c=False: self.add_scene())
        scene_row.addWidget(self.new_scene_button)
        self.drop_scene_button = QPushButton(tr("Delete"))
        self.drop_scene_button.setObjectName("scene3d.view.objects.removeScene")
        self.drop_scene_button.clicked.connect(lambda _c=False: self.remove_scene())
        scene_row.addWidget(self.drop_scene_button)
        root.addLayout(scene_row)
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

        parent_row = QHBoxLayout()
        parent_row.addWidget(QLabel(tr("Group")))
        self.parent_box = QComboBox()
        self.parent_box.setObjectName("scene3d.view.objects.parent")
        self.parent_box.activated.connect(lambda _i: self._set({"parent": self.parent_box.currentData() or None}))
        parent_row.addWidget(self.parent_box, 1)
        root.addLayout(parent_row)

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
        self.save_prefab_button = QPushButton(tr("Save as prefab"))
        self.save_prefab_button.setObjectName("scene3d.view.objects.savePrefab")
        self.save_prefab_button.clicked.connect(lambda _c=False: self.save_prefab())
        root.addWidget(self.save_prefab_button)
        prefab_row = QHBoxLayout()
        self.prefab = QComboBox()
        self.prefab.setObjectName("scene3d.view.objects.prefab")
        prefab_row.addWidget(self.prefab, 1)
        self.place_button = QPushButton(tr("Place"))
        self.place_button.setObjectName("scene3d.view.objects.placePrefab")
        self.place_button.clicked.connect(lambda _c=False: self.place_prefab())
        prefab_row.addWidget(self.place_button)
        self.drop_button = QPushButton(tr("Delete"))
        self.drop_button.setObjectName("scene3d.view.objects.removePrefab")
        self.drop_button.clicked.connect(lambda _c=False: self.remove_prefab())
        prefab_row.addWidget(self.drop_button)
        root.addLayout(prefab_row)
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

        self._fill_scenes(scene)

        asset = self.asset.currentData()
        self.asset.clear()
        for a in scene.get("assets") or []:
            if isinstance(a, dict) and isinstance(a.get("uuid"), str):
                self.asset.addItem(str(a.get("name", "")), a["uuid"])
        self.asset.addItem(tr("(none)"), "")  # an empty node, to group others under
        self.asset.setCurrentIndex(max(0, self.asset.findData(asset)))

        prefab = self.prefab.currentData()
        self.prefab.clear()
        for p in scene.get("prefabs") or []:
            if isinstance(p, dict) and isinstance(p.get("uuid"), str):
                self.prefab.addItem(str(p.get("name", "")), p["uuid"])
        self.prefab.setCurrentIndex(max(0, self.prefab.findData(prefab)) if self.prefab.count() else -1)
        for widget in (self.prefab, self.place_button, self.drop_button):
            widget.setEnabled(self.prefab.count() > 0)

        self.list.blockSignals(True)
        self.list.clear()
        self._nodes = {}
        for n in scene.get("nodes") or []:
            if isinstance(n, dict) and isinstance(n.get("uuid"), str):
                self._nodes[n["uuid"]] = n
        for uuid, depth in tree(self._nodes):
            item = QListWidgetItem("    " * depth + str(self._nodes[uuid].get("name", "")))
            item.setData(UUID_ROLE, uuid)
            self.list.addItem(item)
            if uuid == keep:
                self.list.setCurrentItem(item)
        self.list.blockSignals(False)
        self._show_current(redraw=False)
        self.changed()

    def _fill_scenes(self, scene: dict[str, Any]) -> None:
        scenes = [s for s in scene.get("scenes") or [] if isinstance(s, dict) and isinstance(s.get("uuid"), str)]
        self.scene.clear()
        for s in scenes:
            self.scene.addItem(str(s.get("name", "")), s["uuid"])
        if not scenes:
            self.scene.addItem(tr("Scene") + " 1", "")  # a project with one scene has no list
        self.scene.setCurrentIndex(max(0, self.scene.findData(scene.get("active_scene", ""))))
        self.drop_scene_button.setEnabled(len(scenes) > 1)

    def open_scene(self) -> None:
        uuid = self.scene.currentData()
        if uuid:
            self._scene_command("scene3d.openScene", {"uuid": uuid})

    def add_scene(self) -> None:
        name = f"{tr('Scene')} {max(1, self.scene.count()) + 1}"
        self._scene_command("scene3d.addScene", {"name": name})

    def rename_scene(self) -> None:
        name = self.scene.currentText().strip()
        index = self.scene.currentIndex()
        if name and index >= 0 and name != self.scene.itemText(index):
            self.scene.setItemText(index, name)  # so that a second signal sends nothing
            uuid = self.scene.itemData(index)
            self._scene_command("scene3d.renameScene", {"uuid": uuid, "name": name} if uuid else {"name": name})

    def remove_scene(self) -> None:
        uuid = self.scene.currentData()
        if uuid:
            self._scene_command("scene3d.removeScene", {"uuid": uuid})

    def _scene_command(self, command: str, params: dict[str, Any]) -> None:
        def done(_result: Any, _blob: bytes | None) -> None:
            self.status.setText("")
            self.reload()

        self.engine.execute(command, params, on_reply=done, on_error=self._failed)

    def _show_current(self, redraw: bool = True) -> None:
        selected = self.selected_uuid() or ""
        node = self._nodes.get(selected)
        self._fill_parents(selected)
        for widget in [self.parent_box, self.visible, self.remove_button, self.save_prefab_button, *(b for boxes in self.fields.values() for b in boxes)]:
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

    def _fill_parents(self, uuid: str) -> None:
        """The nodes the selected one may go under: every node outside its own subtree."""
        self.parent_box.clear()
        self.parent_box.addItem(tr("(none)"), "")
        below: set[str] = set()
        for other, depth in tree(self._nodes):
            if other == uuid or (other in self._nodes and self._nodes[other].get("parent") in below | {uuid}):
                below.add(other)
                continue
            self.parent_box.addItem("    " * depth + str(self._nodes[other].get("name", "")), other)
        parent = self._nodes.get(uuid, {}).get("parent")
        self.parent_box.setCurrentIndex(max(0, self.parent_box.findData(parent)))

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
        params = {"name": self.asset.currentText(), "assetUuid": asset} if asset else {"name": tr("Group")}

        def done(result: Any, _blob: bytes | None) -> None:
            uuid = result.get("uuid") if isinstance(result, dict) else None
            self._select_next = uuid if isinstance(uuid, str) else None
            self.status.setText("")
            self.reload()

        self.engine.execute("scene3d.addNode", params, on_reply=done, on_error=self._failed)

    def remove(self) -> None:
        uuid = self.selected_uuid()
        if uuid is None:
            return

        def done(_result: Any, _blob: bytes | None) -> None:
            self.status.setText("")
            self.reload()

        self.engine.execute("scene3d.removeNode", {"uuid": uuid}, on_reply=done, on_error=self._failed)

    def save_prefab(self) -> None:
        uuid = self.selected_uuid()
        if uuid is None:
            return

        def done(result: Any, _blob: bytes | None) -> None:
            saved = result.get("uuid") if isinstance(result, dict) else None
            if isinstance(saved, str):
                self.prefab.addItem("", saved)  # the reload fills the name and keeps the choice
                self.prefab.setCurrentIndex(self.prefab.count() - 1)
            self.status.setText("")
            self.reload()

        self.engine.execute("scene3d.savePrefab", {"uuid": uuid}, on_reply=done, on_error=self._failed)

    def place_prefab(self) -> None:
        prefab = self.prefab.currentData()
        if not prefab:
            return

        def done(result: Any, _blob: bytes | None) -> None:
            uuid = result.get("uuid") if isinstance(result, dict) else None
            self._select_next = uuid if isinstance(uuid, str) else None
            self.status.setText("")
            self.reload()

        self.engine.execute("scene3d.placePrefab", {"uuid": prefab}, on_reply=done, on_error=self._failed)

    def remove_prefab(self) -> None:
        prefab = self.prefab.currentData()
        if not prefab:
            return

        def done(_result: Any, _blob: bytes | None) -> None:
            self.status.setText("")
            self.reload()

        self.engine.execute("scene3d.removePrefab", {"uuid": prefab}, on_reply=done, on_error=self._failed)

    def _failed(self, message: str) -> None:
        self.status.setText(message)

    def ui_state(self) -> dict[str, Any]:
        return {
            "objects": [self.list.item(i).text().strip() for i in range(self.list.count())],
            "selected": self.selected_uuid(),
            "prefabs": [self.prefab.itemText(i) for i in range(self.prefab.count())],
            "scenes": [self.scene.itemText(i) for i in range(self.scene.count())],
            "scene": self.scene.currentData(),
            "status": self.status.text(),
        }

    def set_ui_state(self, patch: dict[str, Any]) -> None:
        if "selected" in patch:
            for i in range(self.list.count()):
                if self.list.item(i).data(UUID_ROLE) == patch["selected"]:
                    self.list.setCurrentRow(i)
