"""CA3 acceptance: CAM-MARK panel wiring, automation ids, i18n, unit labels."""

from __future__ import annotations

import ast
import os
from pathlib import Path
from typing import Any

import pytest

from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]
PANEL = ROOT / "python" / "cfa4_qt" / "panels" / "camera_mark_panel.py"
CA3_STRINGS = (
    "Plan View, Inventory and camera marks. Viewfinder and shot list start in a later phase.",
    "Zoom out",
    "Zoom in",
    "Add plan",
    "Wall",
    "Rail",
    "Road",
    "Sidewalk",
    "Floor",
    "Measure",
    "Place element",
    "Library",
    "Place from Library",
    "Focal length",
    "Sensor width",
    "Sensor height",
    "Camera heading",
    "Place camera",
    "Place actor",
    "Place equipment",
    "Set path key",
    "Import JSON",
)


def _object_names(path: Path) -> set[str]:
    tree = ast.parse(path.read_text(encoding="utf-8"))
    names: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute) and node.func.attr == "setObjectName":
            if node.args and isinstance(node.args[0], ast.Constant) and isinstance(node.args[0].value, str):
                names.add(node.args[0].value)
    return names


def test_ca3_panel_has_plan_inventory_library_and_camera_controls() -> None:
    names = _object_names(PANEL)
    for needed in (
        "camera.mark.plan",
        "camera.mark.units",
        "camera.mark.inventory",
        "camera.mark.library",
        "camera.mark.zoom.in",
        "camera.mark.zoom.out",
        "camera.mark.fit",
        "camera.mark.camera.add",
        "camera.mark.element.add",
        "camera.mark.import",
    ):
        assert needed in names, needed
    src = PANEL.read_text(encoding="utf-8")
    assert "camera.mark.plan.get" in src
    assert "camera.mark.plan.add" in src
    assert "camera.mark.import.json" in src
    assert "Camera Mark Visualizer" not in src
    assert "cameramarkvisualizer" not in src.lower()


def test_hungarian_catalog_has_the_ca3_strings() -> None:
    hu = Translator("hu")
    missing = [s for s in CA3_STRINGS if not hu.has(s)]
    assert not missing, missing


@pytest.mark.parametrize("code", sorted(set(LANGUAGES) - {"en", "en-gb", "en-au"}))
def test_finished_catalogs_have_the_ca3_strings(code: str) -> None:
    tr = Translator(code)
    missing = [s for s in CA3_STRINGS if not tr.has(s)]
    assert not missing, (code, missing)


def test_qt_mark_panel_refreshes_from_plan_get() -> None:
    pytest.importorskip("PySide6")
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6 import QtWidgets

    from cfa4_qt.panels.camera_mark_panel import CameraMarkPanel

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    _ = app
    seen: list[str] = []

    class FakeEngine:
        def execute(
            self,
            command: str,
            params: dict[str, Any] | None = None,
            on_reply: Any = None,
            on_error: Any = None,
        ) -> int:
            seen.append(command)
            reply: dict[str, Any] = {}
            if command == "camera.mark.plan.get":
                reply = {
                    "display_unit": "feet",
                    "active_plan": 1,
                    "viewport": {"zoom": 1.0, "fit": True},
                    "plans": [{"id": 1, "name": "Stage", "grid_m": 1.0, "width_m": 12.0, "height_m": 8.0}],
                    "elements": [],
                    "library": [{"id": 2, "name": "Wall 4 m", "kind": "wall"}],
                    "cameras": [],
                    "markers": [],
                }
            elif command == "camera.mark.shot.list":
                reply = {"shots": [], "display_unit": "feet"}
            elif command == "camera.mark.viewfinder.preview":
                reply = {"preview": None, "cameras": 0}
            elif command == "camera.mark.plan.add":
                reply = {"id": 1}
            if on_reply is not None:
                on_reply(reply, None)
            return 1

    class FakeWin:
        engine = FakeEngine()

    panel = CameraMarkPanel(FakeWin())
    assert panel.objectName() == "dialog.camera.mark"
    assert panel.units.currentData() == "feet"
    assert panel.library.count() == 1
    assert "camera.mark.plan.get" in seen
    panel.close()
