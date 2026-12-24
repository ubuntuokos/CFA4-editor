# SPDX-License-Identifier: GPL-3.0-or-later
"""The Track Plane row of Corner Pin / Motion in Effect Controls (CFA4-CLASSIC-TRACKERS-001 T6b):
it starts ``tracking.plane``, follows the job in ``jobs.list`` and applies the result to its own
effect with ``tracking.applyToEffect``; a click while it runs stops the job."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.effect_controls import EffectControlsPanel  # noqa: E402


class FakeEngine:
    """Answers the commands of the row from a script; ``jobs`` is what ``jobs.list`` returns."""

    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.jobs: list[dict[str, Any]] = []
        self.fail: str | None = None

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((command, params))
        if self.fail is not None and command == "tracking.plane":
            on_error(self.fail)
        elif command == "tracking.plane":
            on_reply({"job": 7}, None)
        elif command == "jobs.list":
            on_reply(self.jobs, None)
        elif on_reply is not None:
            on_reply({}, None)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def _snapshot(*effects: str) -> dict[str, Any]:
    return {
        "clip": 3,
        "name": "C3",
        "start": 0,
        "end": 9000,
        "playhead": 100,
        "effects": [
            {"index": i, "effect": e, "name": e, "enabled": True, "params": [], "intrinsic": e == "motion"}
            for i, e in enumerate(effects)
        ],
    }


def _panel(*effects: str) -> tuple[EffectControlsPanel, FakeEngine, list[tuple[str, dict[str, Any]]]]:
    panel = EffectControlsPanel()
    engine = FakeEngine()
    panel.engine = engine
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel._show(_snapshot(*effects))
    return panel, engine, sent


def _rows(panel: EffectControlsPanel) -> list[Any]:
    return panel.findChildren(QtWidgets.QWidget, "effectControls.0.planeTrack") + panel.findChildren(
        QtWidgets.QWidget, "effectControls.1.planeTrack"
    )


def test_only_corner_pin_and_motion_get_the_row(app: Any) -> None:
    panel, _e, _s = _panel("motion", "corner_pin", "gaussian_blur")
    names = sorted(r.objectName() for r in _rows(panel))
    assert names == ["effectControls.0.planeTrack", "effectControls.1.planeTrack"]
    assert not panel.findChildren(QtWidgets.QWidget, "effectControls.2.planeTrack")
    panel.close()


def test_a_finished_track_is_applied_to_the_effect_it_was_started_on(app: Any) -> None:
    panel, engine, _s = _panel("motion", "corner_pin")
    motion, pin = sorted(_rows(panel), key=lambda r: r.objectName())
    pin.track("forward")
    assert engine.calls[0] == ("tracking.plane", {"clip": 3, "direction": "forward"})
    assert pin.job == 7
    engine.jobs = [{"id": 7, "finished": False, "done": 2, "total": 9}]
    pin.poll()
    assert "2/9" in pin.status.text()
    engine.jobs = [{"id": 7, "finished": True, "result": {"frames": 9}}]
    pin.poll()
    assert engine.calls[-1] == ("tracking.applyToEffect", {"clip": 3, "plane": 7, "to": "cornerPin"})
    assert pin.job is None and not pin.timer.isActive()
    motion.track("backward")
    engine.jobs = [{"id": 7, "finished": True, "result": {"frames": 3}}]
    motion.poll()
    assert engine.calls[-1] == ("tracking.applyToEffect", {"clip": 3, "plane": 7, "to": "motion"})
    panel.close()


def test_a_click_while_it_runs_stops_the_job_and_errors_are_shown(app: Any) -> None:
    panel, engine, sent = _panel("corner_pin")
    (row,) = _rows(panel)
    row.track("forward")
    row.track("forward")
    assert sent == [("jobs.cancel", {"job": 7})]
    engine.jobs = [{"id": 7, "finished": True, "result": {"error": "the plane is lost"}}]
    row.poll()
    assert row.status.text() == "the plane is lost" and row.job is None
    assert all(c != "tracking.applyToEffect" for c, _p in engine.calls)
    engine.fail = "this clip's plane is already being tracked"
    row.track("backward")
    assert row.job is None and "already" in row.status.text()
    panel.close()
