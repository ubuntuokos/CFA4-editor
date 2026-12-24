"""Audio sync is analysed first: the dialog shows the report and applies on a second click."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")


class FakeEngine:
    def __init__(self, report: dict[str, Any]) -> None:
        self.report = report
        self.executed: list[dict[str, Any]] = []

    def call(self, *_a: Any, **_k: Any) -> None:
        pass

    def execute(self, _command: str, params: dict[str, Any], on_reply: Any, on_error: Any) -> None:
        self.executed.append(params)
        if params.get("dryRun"):
            on_reply(self.report, None)


def test_audio_sync_shows_the_report_before_applying() -> None:
    from cfa4_qt.panels.multicam import SyncDialog

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    drift = {"noticeable": True, "correctable": True, "ppm": 99.4, "errorSeconds": 0.06, "spanSeconds": 600.0}
    engine = FakeEngine({"clips": [{"name": "A"}, {"name": "B", "audio": {"lagSamples": 96000, "reliable": False}, "drift": drift}]})
    parent = QtWidgets.QWidget()
    d = SyncDialog(parent, engine, "synchronize", lambda _m: None)  # type: ignore[arg-type]
    d.method_buttons["audio"].setChecked(True)
    d.apply()
    assert engine.executed[-1]["dryRun"] is True
    text = d.results.text()
    assert "B: offset" in text and "unreliable" in text and "clock drift" in text
    assert d.ok.text() == "Apply Anyway"
    assert not d.correct_drift.isHidden() and not d.correct_drift.isChecked()
    d.correct_drift.setChecked(True)
    d.apply()
    assert "dryRun" not in engine.executed[-1] and engine.executed[-1]["correctDrift"] is True
    # changing an input asks for a new analysis
    d.offset.setValue(3)
    assert not d.previewed and d.results.isHidden() and not d.correct_drift.isChecked()
    d.close()
    app.processEvents()
