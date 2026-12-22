"""CA5 CAM-TRACK panel: selectors, solve controls, metrics, export, i18n keys."""

from __future__ import annotations

import ast
import os
from pathlib import Path
from typing import Any

import pytest

from cfa4_qt.i18n import LANGUAGES, Translator

ROOT = Path(__file__).resolve().parents[2]
PANEL = ROOT / "python" / "cfa4_qt" / "panels" / "camera_track_panel.py"
CA5_STRINGS = (
    "Solve the camera path from the selected clip or image sequence.",
    "Browse…",
    "Tripod",
    "Handheld",
    "Path",
    "None",
    "Checkerboard",
    "Charuco",
    "AprilTag",
    "Start Solve",
    "Stop Solve",
    "Export JSON",
    "Export CSV",
    "Choose clip or image sequence",
    "Reprojection RMS",
    "Track survival",
    "Drift",
    "Pose count",
    "Point count",
    "Exported {format} ({bytes} bytes)",
)


def test_ca5_panel_has_solve_and_export_controls() -> None:
    src = PANEL.read_text(encoding="utf-8")
    tree = ast.parse(src)
    names: set[str] = set()
    commands: set[str] = set()
    for node in ast.walk(tree):
        if isinstance(node, ast.Call) and isinstance(node.func, ast.Attribute) and node.func.attr == "setObjectName":
            if node.args and isinstance(node.args[0], ast.Constant) and isinstance(node.args[0].value, str):
                names.add(node.args[0].value)
        if isinstance(node, ast.Constant) and isinstance(node.value, str) and node.value.startswith("camera.track."):
            commands.add(node.value)
    for needed in (
        "camera.track.input",
        "camera.track.motion",
        "camera.track.calibration",
        "camera.track.start",
        "camera.track.stop",
        "camera.track.metrics",
        "camera.track.export.json",
        "camera.track.export.csv",
    ):
        assert needed in names, needed
    assert "camera.track.solve.start" in src
    assert "camera.track.solve.stop" in src
    assert "camera.track.export" in src
    assert "reconstruct" not in src.lower() or "reconstruction stay" in src


def test_hungarian_catalog_has_the_ca5_strings() -> None:
    hu = Translator("hu")
    missing = [s for s in CA5_STRINGS if not hu.has(s)]
    assert not missing, missing


@pytest.mark.parametrize("code", sorted(set(LANGUAGES) - {"en", "en-gb", "en-au"}))
def test_finished_catalogs_have_the_ca5_strings(code: str) -> None:
    tr = Translator(code)
    missing = [s for s in CA5_STRINGS if not tr.has(s)]
    assert not missing, (code, missing)


def test_qt_panel_calls_engine_only() -> None:
    pytest.importorskip("PySide6")
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6 import QtWidgets

    from cfa4_qt.panels.camera_track_panel import CameraTrackPanel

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
            if command == "camera.track.solve.status":
                reply = {
                    "state": "idle",
                    "input": "",
                    "motion": "tripod",
                    "calibration": "none",
                    "metrics": {"reprojection_rms": 0.2, "track_survival": 0.99, "drift_px_per_100": 0.4, "pose_count": 6, "point_count": 36},
                }
            elif command == "camera.track.result.list":
                reply = {"results": [{"ref": "cam-track-1"}]}
            elif command == "camera.track.solve.start":
                reply = {"state": "running"}
            elif command == "camera.track.solve.stop":
                reply = {"state": "stopped"}
            elif command == "camera.track.export":
                reply = {"format": (params or {}).get("format"), "bytes": 12, "body": "{}"}
            if on_reply is not None:
                on_reply(reply, None)
            return 1

    class FakeWin:
        engine = FakeEngine()

    panel = CameraTrackPanel(FakeWin())
    assert panel.start_button.objectName() == "camera.track.start"
    assert panel.export_json_button.objectName() == "camera.track.export.json"
    panel.input.setText("/tmp/seq")
    panel.start_solve()
    panel.export("json")
    panel.stop_solve()
    assert "camera.track.solve.start" in seen
    assert "camera.track.export" in seen
    assert "camera.track.solve.stop" in seen
    panel.close()
