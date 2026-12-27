"""The Live Graphics data source dialog (PS-1) with a fake engine: what it reads and binds."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.live_data import LiveDataDialog
from PySide6.QtWidgets import QApplication


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []

    def execute(self, cid: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((cid, params))
        if cid == "live.data.read":
            on_reply(
                {
                    "controls": [{"id": "name", "name": "Name", "kind": "text"}, {"id": "role", "name": "Role", "kind": "text"}],
                    "binding": {"path": "/tmp/a.csv", "row": 1, "fields": {"name": "who"}, "auto": True},
                    "fields": ["who", "what"],
                    "rows": 3,
                    "error": None,
                },
                None,
            )
        else:
            on_reply({}, None)


def test_the_dialog_shows_and_writes_the_binding() -> None:
    _app = QApplication.instance() or QApplication([])
    engine = FakeEngine()
    dialog = LiveDataDialog(engine, 7)  # type: ignore[arg-type]
    assert dialog.path.text() == "/tmp/a.csv" and dialog.row.value() == 2 and dialog.auto.isChecked()
    assert dialog.combos["name"].currentData() == "who" and dialog.combos["role"].currentData() is None
    bound: list[bool] = []
    dialog.bound.connect(lambda: bound.append(True))
    dialog.bind()
    assert engine.calls[-1] == ("live.data.bind", {"clip": 7, "path": "/tmp/a.csv", "fields": {"name": "who"}, "row": 1, "auto": True})
    assert bound == [True]
    # nothing mapped: the binding is removed
    dialog.combos["name"].setCurrentIndex(0)
    assert dialog.params()["path"] == ""
