"""The scene and prefab rows of the 3D View object list (CFA4-THREEJS-PLAN-001 G3)."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

pytest.importorskip("PySide6")

from PySide6.QtWidgets import QApplication

from cfa4_qt.panels.scene3d_objects import Scene3dObjects


class Engine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.scene: dict[str, Any] = {"nodes": [{"uuid": "n1", "name": "Table"}], "prefabs": []}

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((command, params))
        if command == "scene3d.snapshot":
            on_reply({"scene": self.scene}, None)
            return
        if command == "scene3d.savePrefab":
            self.scene["prefabs"].append({"uuid": f"p{len(self.scene['prefabs']) + 1}", "name": "Table"})
            on_reply({"uuid": self.scene["prefabs"][-1]["uuid"]}, None)
            return
        on_reply({}, None)


class Win:
    def __init__(self) -> None:
        self.engine = Engine()


def test_a_node_is_saved_as_a_prefab_and_placed() -> None:
    app = QApplication.instance() or QApplication([])
    win = Win()
    objects = Scene3dObjects(win, lambda: None)
    objects.reload()
    assert not objects.place_button.isEnabled()
    objects.list.setCurrentRow(0)
    objects.save_prefab_button.click()
    objects.save_prefab_button.click()
    assert objects.prefab.currentData() == "p2"
    objects.place_button.click()
    assert ("scene3d.placePrefab", {"uuid": "p2"}) in win.engine.calls
    objects.drop_button.click()
    assert ("scene3d.removePrefab", {"uuid": "p2"}) in win.engine.calls
    assert objects.ui_state()["prefabs"] == ["Table", "Table"]
    assert app is not None


def test_scenes_are_added_renamed_opened_and_removed() -> None:
    app = QApplication.instance() or QApplication([])
    win = Win()
    objects = Scene3dObjects(win, lambda: None)
    objects.reload()
    assert not objects.drop_scene_button.isEnabled()
    objects.new_scene_button.click()
    assert win.engine.calls[-2] == ("scene3d.addScene", {"name": "Scene 2"})
    win.engine.scene |= {"scenes": [{"uuid": "a", "name": "Scene 1"}, {"uuid": "b", "name": "Scene 2"}], "active_scene": "b"}
    objects.reload()
    assert objects.scene.currentData() == "b"
    objects.scene.setEditText("Kitchen")
    objects.rename_scene()
    assert ("scene3d.renameScene", {"uuid": "b", "name": "Kitchen"}) in win.engine.calls
    objects.scene.setCurrentIndex(0)
    objects.scene.activated.emit(0)
    assert ("scene3d.openScene", {"uuid": "a"}) in win.engine.calls
    objects.drop_scene_button.click()
    assert ("scene3d.removeScene", {"uuid": "b"}) in win.engine.calls
    assert app is not None
