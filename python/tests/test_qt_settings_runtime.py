"""Local AI ▸ Inference Runtime (MAGNITUDE-RUNTIME-ADOPTION-001 F6): the page warns, shows the
runtime as off and its switch disabled, lists Experimental and unavailable capabilities, and
makes no engine call of its own."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings_hardware import QT_ONLY_PAGES, arrange  # noqa: E402
from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_runtime import RUNTIME_PAGE  # noqa: E402

from test_qt_settings_overview import StubEngine, audio, find  # noqa: E402

SCHEMA: dict[str, Any] = {
    "groups": [{"id": "general", "title": "General"}, {"id": "ai", "title": "Local AI"}],
    "categories": [
        {"id": "general", "title": "General", "group": "general", "rows": [], "defaults": {}},
        {"id": "mediaAnalysis", "title": "Media Analysis & Transcription", "group": "ai", "rows": [], "defaults": {}},
    ],
}


class AiEngine(StubEngine):
    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "prefs.schema" and on_reply:
            self.sent.append((command, params or {}))
            on_reply(SCHEMA, None)
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_the_page_is_added_last_to_the_local_ai_group_and_is_qt_only() -> None:
    groups = {g["id"]: [c["id"] for c in pages] for g, pages in arrange(SCHEMA) if g is not None}
    assert groups["ai"] == ["mediaAnalysis", RUNTIME_PAGE]
    assert RUNTIME_PAGE in QT_ONLY_PAGES


def test_the_page_warns_shows_the_runtime_off_and_keeps_the_switch_disabled(app: Any) -> None:
    engine = AiEngine()
    d = PreferencesDialog(None, engine, RUNTIME_PAGE, devices=audio)
    warn = find(d, QtWidgets.QLabel, "settings.runtime.warning")
    assert "Experimental, for expert use only" in warn.text() and warn.isVisibleTo(d)
    assert "not installed" in find(d, QtWidgets.QLabel, "settings.runtime.status").text()
    sw = find(d, QtWidgets.QCheckBox, "settings.runtime.enable")
    assert not sw.isChecked() and not sw.isEnabled()
    assert "Experimental" in find(d, QtWidgets.QLabel, "settings.runtime.capabilities.experimental").text()
    assert "Not available" in find(d, QtWidgets.QLabel, "settings.runtime.capabilities.unavailable").text()
    assert "no network access" in find(d, QtWidgets.QLabel, "settings.runtime.isolation").text()
    # nothing about a runtime was asked of the engine
    assert not [c for c, _p in engine.sent if "runtime" in c.lower() or "magnitude" in c.lower()]
    d.close()
