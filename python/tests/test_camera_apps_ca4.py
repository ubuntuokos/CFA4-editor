"""CA4 acceptance: CAM-MARK viewfinder, shots, checks, storyboard, export wiring."""

from __future__ import annotations

import ast
import os
from pathlib import Path
from typing import Any

import pytest

from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]
PANEL = ROOT / "python" / "cfa4_qt" / "panels" / "camera_mark_panel.py"
CA4_STRINGS = (
    "Plan, viewfinder, shot list, checks, timeline, storyboard and export.",
    "Add shot",
    "Remove shot",
    "Run checks",
    "Advisory only. Checks never block saving or editing.",
    "Add storyboard frame",
    "Export PDF",
    "Export CSV",
    "Export animatics",
    "Refresh preview",
    "Time of day",
    "Golden hour",
)


def _object_names(path: Path) -> set[str]:
    tree = ast.parse(path.read_text(encoding="utf-8"))
    names: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute) and node.func.attr == "setObjectName":
            if node.args and isinstance(node.args[0], ast.Constant) and isinstance(node.args[0].value, str):
                names.add(node.args[0].value)
    return names


def test_ca4_panel_has_viewfinder_shots_checks_timeline_storyboard_export() -> None:
    names = _object_names(PANEL)
    for needed in (
        "camera.mark.viewfinder",
        "camera.mark.shots",
        "camera.mark.checks",
        "camera.mark.timeline",
        "camera.mark.storyboard",
        "camera.mark.shot.add",
        "camera.mark.checks.run",
        "camera.mark.storyboard.add",
        "camera.mark.export.pdf",
        "camera.mark.export.csv",
        "camera.mark.export.video",
    ):
        assert needed in names, needed
    src = PANEL.read_text(encoding="utf-8")
    for command in (
        "camera.mark.viewfinder.preview",
        "camera.mark.shot.list",
        "camera.mark.shot.add",
        "camera.mark.shot.remove",
        "camera.mark.checks.run",
        "camera.mark.storyboard.add",
        "camera.mark.export.pdf",
        "camera.mark.export.csv",
        "camera.mark.export.video",
    ):
        assert command in src, command
    assert "Camera Mark Visualizer" not in src
    assert "OxiMedia" not in src


def test_hungarian_catalog_has_the_ca4_strings() -> None:
    hu = Translator("hu")
    missing = [s for s in CA4_STRINGS if not hu.has(s)]
    assert not missing, missing


@pytest.mark.parametrize("code", sorted(set(LANGUAGES) - {"en", "en-gb", "en-au"}))
def test_finished_catalogs_have_the_ca4_strings(code: str) -> None:
    tr = Translator(code)
    missing = [s for s in CA4_STRINGS if not tr.has(s)]
    assert not missing, (code, missing)


def test_qt_mark_panel_calls_ca4_commands() -> None:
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
                    "display_unit": "metres",
                    "active_plan": 1,
                    "viewport": {"zoom": 1.0, "fit": True},
                    "plans": [{"id": 1, "name": "Stage", "grid_m": 1.0, "width_m": 12.0, "height_m": 8.0}],
                    "elements": [],
                    "library": [],
                    "cameras": [{"id": 2, "name": "A"}],
                    "markers": [],
                    "shots": [],
                }
            elif command == "camera.mark.shot.list":
                reply = {"shots": [{"id": 3, "name": "Wide"}], "timeline": {"duration": 24, "looped": False}, "storyboard_sets": []}
            elif command == "camera.mark.viewfinder.preview":
                reply = {"hfov_deg": 39.6, "vfov_deg": 27.0, "focal_length_mm": 50.0, "png_base64": "aaa"}
            elif command == "camera.mark.checks.run":
                reply = {"findings": [{"rule_id": "continuity.180", "reason": "crossed"}], "advisory": True}
            if on_reply is not None:
                on_reply(reply, None)
            return 1

    class FakeWin:
        engine = FakeEngine()

    panel = CameraMarkPanel(FakeWin())
    assert "camera.mark.viewfinder.preview" in seen
    assert "camera.mark.shot.list" in seen
    assert "camera.mark.checks.run" in seen
    assert panel.shots.count() == 1
    assert panel.checks.count() == 1
    panel.close()
