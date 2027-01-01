"""Local AI ▸ Inference Runtime (MAGNITUDE-RUNTIME-ADOPTION-001 F6): the page warns, lists
Experimental and unavailable capabilities, and drives the runtime only through the engine
commands ``aiRuntime.status|start|stop`` (never HTTP). Without an installed runtime, or an engine
that does not know the commands, the switch stays off and disabled."""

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
from cfa4_qt.panels.settings_ai_servers import AI_SERVERS_PAGE  # noqa: E402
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
    assert groups["ai"] == ["mediaAnalysis", AI_SERVERS_PAGE, RUNTIME_PAGE]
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
    # the only thing asked of the engine is the runtime's status
    assert [c for c, _p in engine.sent if "runtime" in c.lower()] == ["aiRuntime.status"]
    d.close()


class RuntimeEngine(AiEngine):
    """An engine that answers ``aiRuntime.*`` from a small script."""

    def __init__(self, state: dict[str, Any], start_error: str | None = None) -> None:
        super().__init__()
        self.state = state
        self.start_error = start_error

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if not command.startswith("aiRuntime."):
            return super().execute(command, params, on_reply, on_error)
        self.sent.append((command, params or {}))
        if command == "aiRuntime.start":
            if self.start_error:
                on_error(self.start_error)
                return len(self.sent)
            self.state = {"state": "running", "installed": True}
        elif command == "aiRuntime.stop":
            self.state = {"state": "stopped", "installed": True}
        on_reply(self.state, None)
        return len(self.sent)


def _boxes(d: Any) -> tuple[Any, Any, Any, Any]:
    return (
        find(d, QtWidgets.QLabel, "settings.runtime.status"),
        find(d, QtWidgets.QCheckBox, "settings.runtime.confirm"),
        find(d, QtWidgets.QCheckBox, "settings.runtime.enable"),
        find(d, QtWidgets.QLabel, "settings.runtime.error"),
    )


def test_an_installed_runtime_needs_the_confirmation_then_starts_and_stops_through_the_engine(app: Any) -> None:
    engine = RuntimeEngine({"state": "stopped", "installed": True})
    d = PreferencesDialog(None, engine, RUNTIME_PAGE, devices=audio)
    status, confirm, enable, _err = _boxes(d)
    assert "installed and off" in status.text()
    assert confirm.isEnabled() and not enable.isEnabled()
    confirm.setChecked(True)
    assert enable.isEnabled() and not enable.isChecked()
    enable.setChecked(True)
    assert ("aiRuntime.start", {"confirmExpert": True}) in engine.sent
    assert enable.isChecked() and "running" in status.text()
    enable.setChecked(False)
    assert "aiRuntime.stop" in [c for c, _p in engine.sent]
    assert not enable.isChecked() and "installed and off" in status.text()
    d.close()


def test_a_failed_start_shows_a_translated_sentence_for_the_code_and_leaves_the_switch_off(app: Any) -> None:
    engine = RuntimeEngine({"state": "stopped", "installed": True}, start_error="AI_RUNTIME_START_FAILED: the AI service did not report ready")
    d = PreferencesDialog(None, engine, RUNTIME_PAGE, devices=audio)
    _status, confirm, enable, err = _boxes(d)
    confirm.setChecked(True)
    enable.setChecked(True)
    assert "did not answer" in err.text() and "did not report ready" not in err.text() and err.isVisibleTo(d)
    assert not enable.isChecked()
    d.close()


def test_an_engine_that_does_not_know_the_commands_shows_not_installed(app: Any) -> None:
    class Old(AiEngine):
        def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
            if command.startswith("aiRuntime."):
                on_error("unknown command")
                return 0
            return super().execute(command, params, on_reply, on_error)

    d = PreferencesDialog(None, Old(), RUNTIME_PAGE, devices=audio)
    status, confirm, enable, _err = _boxes(d)
    assert "not installed" in status.text() and not confirm.isEnabled() and not enable.isEnabled()
    d.close()
