"""Local AI ▸ Local AI Servers (CFA4-AG-UI-INTEGRATION-001 F5): the page uses only the
``ai.provider.*`` commands, searches only on the button, and declares a server local only through
the user-gesture path, with a check box that the control channel cannot operate."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.human_only import HUMAN_ONLY_PROPERTY  # noqa: E402
from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_ai_servers import AI_SERVERS_PAGE, error_text, status_text  # noqa: E402

from test_qt_settings_overview import audio, find  # noqa: E402
from test_qt_settings_runtime import AiEngine  # noqa: E402

SERVER = {"id": "server", "name": "Ollama", "address": "http://127.0.0.1:11434", "runsHere": False}


class ServerEngine(AiEngine):
    def __init__(self) -> None:
        super().__init__()
        self.human: list[tuple[str, dict[str, Any]]] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if not command.startswith("ai.provider."):
            return super().execute(command, params, on_reply, on_error)
        self.sent.append((command, params or {}))
        replies: dict[str, Any] = {
            "ai.provider.list": {"endpoints": [SERVER], "hostInstalled": True},
            "ai.provider.discover": {"servers": [{"url": "http://127.0.0.1:1234", "usualName": "LM Studio", "added": False}]},
            "ai.provider.status": {"health": "reachable", "models": [{"id": "llama", "class": "gateway"}, {"id": "big:cloud", "class": "external"}]},
        }
        on_reply(replies.get(command, {}), None)
        return len(self.sent)

    def execute_human(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.human.append((command, params or {}))
        on_reply({}, None)
        return len(self.human)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def commands(engine: ServerEngine) -> list[str]:
    return [c for c, _p in engine.sent if c.startswith("ai.provider.")]


def test_opening_the_page_searches_nothing_and_the_declaration_is_human_only(app: Any) -> None:
    engine = ServerEngine()
    d = PreferencesDialog(None, engine, AI_SERVERS_PAGE, devices=audio)
    assert commands(engine) == ["ai.provider.list"]
    check = find(d, QtWidgets.QCheckBox, "settings.aiServers.server.server.runsHere")
    assert check.property(HUMAN_ONLY_PROPERTY) and not check.isChecked()
    check.click()
    assert engine.human == [("ai.provider.declareLocal", {"id": "server", "runsHere": True})]
    assert "ai.provider.declareLocal" not in commands(engine)
    d.close()


def test_search_and_models_run_only_from_their_buttons(app: Any) -> None:
    engine = ServerEngine()
    d = PreferencesDialog(None, engine, AI_SERVERS_PAGE, devices=audio)
    find(d, QtWidgets.QPushButton, "settings.aiServers.search").click()
    find(d, QtWidgets.QPushButton, "settings.aiServers.found.0.add").click()
    assert ("ai.provider.add", {"name": "LM Studio", "url": "http://127.0.0.1:1234"}) in engine.sent
    find(d, QtWidgets.QPushButton, "settings.aiServers.server.server.models").click()
    assert "big:cloud (runs in a cloud)" in find(d, QtWidgets.QLabel, "settings.aiServers.server.server.status").text()
    d.close()


def test_errors_and_states_are_sentences() -> None:
    assert "address on this computer" in error_text("AI_PROVIDER_ADDRESS: x")
    assert error_text("AI_PROVIDER_HOST: x") == "The request to the AI server failed."
    assert status_text({"health": "needs_key"}).startswith("The server asks for a key")
    assert status_text({"health": "unreachable"}) == "The server does not answer."
