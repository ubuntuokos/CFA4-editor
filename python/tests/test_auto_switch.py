"""Clip ▸ Multi-Camera ▸ Automatic Switching… (the dialog of ``multicam.autoSwitch``)."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.multicam_auto import AutoSwitchDialog

SETTINGS = {"frame_rate": {"num": 24, "den": 1}}
TPS = 254_016_000_000


@pytest.fixture(scope="module")
def app() -> Any:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.jobs: list[dict[str, Any]] = [{"id": 1, "progress": 1.0, "finished": True, "result": {}}]

    def execute(self, cmd: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((cmd, params))
        if cmd == "jobs.list":
            on_reply(self.jobs, None)
        elif cmd == "multicam.autoSwitch":
            if params == {"preview": True}:
                cameras = [{"camera": 1, "name": "A"}, {"camera": 2, "name": "B"}]
                on_reply({"clip": 7, "cameras": cameras, "tracks": [{"track": 0, "name": "A1"}, {"track": 1, "name": "A2"}], "speakers": []}, None)
            elif params.get("background"):
                on_reply({"job": 1}, None)
            elif on_reply is not None:
                on_reply({"start": {"name": "A"}, "cuts": [{"time": 4 * TPS, "name": "B"}]}, None)


def test_assign_preview_and_apply(app: Any) -> None:
    engine: Any = FakeEngine()
    messages: list[str] = []
    parent = QtWidgets.QWidget()
    dialog = AutoSwitchDialog(parent, engine, SETTINGS, messages.append)
    assert not dialog.by_speaker.isEnabled()
    assert not dialog.preview_button.isEnabled() and not dialog.apply_button.isEnabled()
    dialog.tracks[0].setCurrentIndex(1)
    dialog.tracks[1].setCurrentIndex(2)
    dialog.preview()
    mics = [{"track": 0, "camera": 1}, {"track": 1, "camera": 2}]
    assert engine.calls[-1][1]["microphones"] == mics and engine.calls[-1][1]["background"]
    dialog._poll()
    assert engine.calls[-1][1]["job"] == 1 and engine.calls[-1][1]["preview"]
    assert [dialog.cuts.item(i).text() for i in range(dialog.cuts.count())] == ["Starts on A", "00:00:04:00  B"]
    assert dialog.apply_button.isEnabled()
    # a changed setting needs a new preview, which reuses what was heard
    dialog.min_shot.setValue(3.0)
    assert not dialog.apply_button.isEnabled()
    dialog.preview()
    assert engine.calls[-1][1]["job"] == 1 and engine.calls[-1][1]["minShotSeconds"] == 3.0
    dialog.apply()
    assert engine.calls[-1][1] == {"minShotSeconds": 3.0, "preRollSeconds": 0.25, "clips": [7], "job": 1}
    assert messages == ["1 cut(s)"]


def test_closing_cancels_the_analysis(app: Any) -> None:
    engine: Any = FakeEngine()
    engine.jobs = [{"id": 1, "progress": 0.1, "finished": False}]
    parent = QtWidgets.QWidget()
    dialog = AutoSwitchDialog(parent, engine, SETTINGS, lambda _t: None)
    dialog.tracks[0].setCurrentIndex(1)
    dialog.preview()
    dialog.reject()
    assert engine.calls[-1] == ("jobs.cancel", {"job": 1})
