"""CA1 acceptance: panel skeletons, automation ids, and i18n keys (no engine required)."""

from __future__ import annotations

import ast
import os
from pathlib import Path
from typing import Any

import pytest

from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]
PANELS = {
    "camera_ctrl_panel.py": "camera.ctrl.",
    "camera_track_panel.py": "camera.track.",
    "camera_mark_panel.py": "camera.mark.",
}
PANEL_STRINGS = (
    "Object Tracking and Control",
    "Camera Tracking",
    "Camera Marks",
    "Camera Tools",
    "Object Tracking and Control…",
    "Camera Tracking…",
    "Camera Marks…",
    "Tracking boxes",
    "Track list",
    "Script",
    "Output log",
    "Clip or image sequence",
    "Motion type",
    "Calibration pattern",
    "Metrics",
    "Plan View",
    "Inventory",
    "Viewfinder",
    "Shot list",
    "Checks",
    "Units",
    "Metres",
    "Feet",
    "This panel is a skeleton. Tracking starts in a later phase.",
    "This panel is a skeleton. Solving waits for tracking and reconstruction.",
    "This panel is a skeleton. Plan tools start in a later phase.",
    "Start Object Tracking",
    "Stop Object Tracking",
    "List Object Tracks",
    "Clear Object Tracks",
    "Run Object Tracking Script",
    "Stop Object Tracking Script",
    "Set Object Tracking Binding",
    "List Object Tracking Bindings",
    "Start Camera Track Solve",
    "Camera Track Solve Status",
    "Stop Camera Track Solve",
    "Get Camera Track Result",
    "List Camera Track Results",
    "Export Camera Track",
    "Add Camera Mark Plan",
    "Add Camera Mark Element",
    "Set Camera Mark Element",
    "Remove Camera Mark Element",
    "Add Camera Mark Camera",
    "Set Camera Mark Camera",
    "Preview Camera Mark Viewfinder",
    "List Camera Mark Shots",
    "Add Camera Mark Shot",
    "Set Camera Mark Shot",
    "Remove Camera Mark Shot",
    "Run Camera Mark Checks",
    "Add Camera Mark Storyboard",
    "Export Camera Marks PDF",
    "Export Camera Marks CSV",
    "Export Camera Marks Video",
    "Import Camera Marks JSON",
)


def _object_names(path: Path) -> set[str]:
    tree = ast.parse(path.read_text(encoding="utf-8"))
    names: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute) and node.func.attr == "setObjectName":
            if node.args and isinstance(node.args[0], ast.Constant) and isinstance(node.args[0].value, str):
                names.add(node.args[0].value)
    return names


def test_panel_files_exist_and_carry_automation_ids() -> None:
    for filename, prefix in PANELS.items():
        path = ROOT / "python" / "cfa4_qt" / "panels" / filename
        assert path.is_file(), filename
        names = _object_names(path)
        assert any(n.startswith(prefix) for n in names), f"{filename} has no {prefix} automation ids"
        assert f"dialog.{prefix[:-1]}" in names


def test_tools_menu_registers_the_three_panels() -> None:
    src = (ROOT / "python" / "cfa4_qt" / "tools_menu.py").read_text(encoding="utf-8")
    assert "tools.camera.ctrl" in src
    assert "tools.camera.track" in src
    assert "tools.camera.mark" in src
    assert "menu.Tools.Camera" in src


def test_hungarian_catalog_has_the_ca1_strings() -> None:
    hu = Translator("hu")
    missing = [s for s in PANEL_STRINGS if not hu.has(s)]
    assert not missing, missing


@pytest.mark.parametrize("code", sorted(set(LANGUAGES) - {"en", "en-gb", "en-au"}))
def test_finished_catalogs_have_the_ca1_strings(code: str) -> None:
    tr = Translator(code)
    missing = [s for s in PANEL_STRINGS if not tr.has(s)]
    assert not missing, (code, missing)


def test_crate_modules_are_ctrl_track_mark() -> None:
    lib = (ROOT / "crates" / "camera-apps" / "src" / "lib.rs").read_text(encoding="utf-8")
    assert "pub mod ctrl;" in lib
    assert "pub mod track;" in lib
    assert "pub mod mark;" in lib
    assert (ROOT / "crates" / "camera-apps" / "src" / "ctrl.rs").is_file()
    assert (ROOT / "crates" / "camera-apps" / "src" / "track.rs").is_file()
    assert (ROOT / "crates" / "camera-apps" / "src" / "mark.rs").is_file()


def test_qt_panels_expose_automation_ids() -> None:
    pytest.importorskip("PySide6")
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6 import QtWidgets

    from cfa4_qt.panels.camera_ctrl_panel import CameraCtrlPanel
    from cfa4_qt.panels.camera_mark_panel import CameraMarkPanel
    from cfa4_qt.panels.camera_track_panel import CameraTrackPanel

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    _ = app

    class FakeEngine:
        def execute(
            self,
            command: str,
            params: dict[str, Any] | None = None,
            on_reply: Any = None,
            on_error: Any = None,
        ) -> int:
            reply: dict[str, Any] = {}
            if command == "camera.ctrl.track.list":
                reply = {"tracks": [], "boxes": [], "source": ""}
            elif command == "camera.track.solve.status":
                reply = {"state": "idle", "input": "", "motion": "tripod", "calibration": "none"}
            elif command == "camera.track.result.list":
                reply = {"results": []}
            elif command == "camera.mark.shot.list":
                reply = {"shots": [], "display_unit": "metres"}
            elif command == "camera.mark.viewfinder.preview":
                reply = {"preview": None, "cameras": 0}
            if on_reply is not None:
                on_reply(reply, None)
            return 1

    class FakeWin:
        engine = FakeEngine()

    win = FakeWin()
    ctrl = CameraCtrlPanel(win)
    track = CameraTrackPanel(win)
    mark = CameraMarkPanel(win)
    assert ctrl.objectName() == "dialog.camera.ctrl"
    assert track.objectName() == "dialog.camera.track"
    assert mark.objectName() == "dialog.camera.mark"
    assert ctrl.refresh_button.objectName() == "camera.ctrl.refresh"
    assert track.refresh_button.objectName() == "camera.track.refresh"
    assert mark.units.objectName() == "camera.mark.units"
    ctrl.close()
    track.close()
    mark.close()
