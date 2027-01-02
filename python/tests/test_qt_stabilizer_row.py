# SPDX-License-Identifier: GPL-3.0-or-later
"""The analysis row of the Warp Stabilizer in Effect Controls (CFA4-STABILIZER-001 S8): it starts
``stabilizer.analyze``, follows the job with ``stabilizer.status``, a click while it runs stops it
with ``jobs.cancel``, and it shows the analysis cache and a help line for the chosen Method."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.effect_controls import STABILIZER_HELP, EffectControlsPanel, size_text  # noqa: E402


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.status: dict[str, Any] = {"analysing": False, "done": 0, "total": 0, "cacheFiles": 2, "cacheBytes": 3 * 1024 * 1024}
        self.fail: str | None = None

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((command, params))
        if command == "stabilizer.analyze":
            if self.fail is not None:
                on_error(self.fail)
            else:
                on_reply({"job": 5}, None)
        elif command == "stabilizer.status":
            on_reply(self.status, None)
        elif on_reply is not None:
            on_reply({}, None)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def _panel(method: str = "Perspective") -> tuple[EffectControlsPanel, FakeEngine, list[tuple[str, dict[str, Any]]]]:
    panel = EffectControlsPanel()
    engine = FakeEngine()
    panel.engine = engine
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    effects = [
        {"index": 0, "effect": "warp_stabilizer", "name": "Warp Stabilizer", "enabled": True, "intrinsic": False,
         "params": [{"id": "method", "kind": "choice", "value": method, "choices": list(STABILIZER_HELP)}]},
        {"index": 1, "effect": "gaussian_blur", "name": "Blur", "enabled": True, "params": []},
    ]
    panel._show({"clip": 3, "name": "C3", "start": 0, "end": 9000, "playhead": 100, "effects": effects})
    return panel, engine, sent


def test_only_the_warp_stabilizer_gets_the_row_and_shows_the_cache(app: Any) -> None:
    panel, engine, _s = _panel()
    assert list(panel.stabilizer_rows) == [(3, 0)]
    row = panel.stabilizer_rows[(3, 0)]
    assert engine.calls[0] == ("stabilizer.status", {})
    assert "2" in row.status.text() and "3.0 MB" in row.status.text()
    panel.close()


def test_the_help_line_follows_the_method(app: Any) -> None:
    panel, _e, _s = _panel("Subspace Warp")
    row = panel.stabilizer_rows[(3, 0)]
    assert row.help.text().startswith("Subspace Warp:")
    row.set_method("Position")
    assert row.help.text().startswith("Position:")
    row.set_method("nonsense")
    assert row.help.text() == ""
    panel.close()


def test_analysis_progress_finish_and_stop(app: Any) -> None:
    panel, engine, sent = _panel()
    row = panel.stabilizer_rows[(3, 0)]
    row.toggle()
    assert ("stabilizer.analyze", {"clip": 3, "effect": 0}) in engine.calls
    assert row.job == 5 and row.timer.isActive()
    engine.status = {"analysing": True, "done": 4, "total": 40, "cacheFiles": 0, "cacheBytes": 0}
    row.poll()
    assert "4/40" in row.status.text() and row.job == 5
    row.toggle()
    assert sent == [("jobs.cancel", {"job": 5})]
    engine.status = {"analysing": False, "done": 4, "total": 40, "cacheFiles": 0, "cacheBytes": 0}
    row.poll()
    assert row.job is None and not row.timer.isActive()
    assert row.status.text().startswith("Analysis stopped")
    row.toggle()
    engine.status = {"analysing": False, "done": 40, "total": 40, "cacheFiles": 1, "cacheBytes": 900}
    row.poll()
    assert row.job is None and "900 B" in row.status.text() and "stopped" not in row.status.text()
    panel.close()


def test_an_error_is_shown_and_sizes_are_short(app: Any) -> None:
    panel, engine, _s = _panel()
    row = panel.stabilizer_rows[(3, 0)]
    engine.fail = "the Warp Stabilizer is switched off"
    row.toggle()
    assert row.job is None and "switched off" in row.status.text()
    assert size_text(0) == "0 B" and size_text(2048) == "2.0 KB" and size_text(5 * 1024**3) == "5.0 GB"
    panel.close()


def test_the_3d_camera_fallback_is_shown_and_only_for_that_method(app: Any) -> None:
    panel, engine, _s = _panel("3-D Camera")
    row = panel.stabilizer_rows[(3, 0)]
    assert row.watch.isActive() and row.fallback.isHidden() and row.height() == row.fallback.y() + row.fallback.height()
    for reason, start in (("lowParallax", "No camera parallax"), ("noPose", "No camera pose")):
        engine.status = {"analysing": False, "done": 0, "total": 0, "cacheFiles": 0, "cacheBytes": 0, "cameraFallback": reason}
        row.ask_status()
        assert row.fallback.text().startswith(start) and not row.fallback.isHidden()
    engine.status = {"analysing": False, "done": 0, "total": 0, "cacheFiles": 0, "cacheBytes": 0, "cameraFallback": None}
    row.ask_status()
    assert row.fallback.text() == "" and row.fallback.isHidden()
    # a value the engine invents is ignored, and another method shows nothing and stops watching
    engine.status = {"cameraFallback": "whatever"}
    row.ask_status()
    assert row.fallback.text() == ""
    engine.status = {"cameraFallback": "noPose"}
    row.set_method("Subspace Warp")
    row.ask_status()
    assert row.fallback.text() == "" and not row.watch.isActive()
    assert row.height() < row.fallback.y() + row.fallback.height()
    panel.close()
