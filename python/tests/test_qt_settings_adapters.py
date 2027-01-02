"""Settings ▸ Adapters (CFA4-ADAPTER-REGISTRY-001 AR-5, AR-AC-07): the page builds against a fake
engine, shows the Registry's rows and changes an adapter only through ``adapter.*`` commands."""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_adapters import ADAPTERS_PAGE  # noqa: E402
from cfa4_qt.panels.settings_hardware import QT_ONLY_PAGES, arrange  # noqa: E402

from test_qt_settings_overview import StubEngine, audio, find  # noqa: E402

SCHEMA: dict[str, Any] = {
    "groups": [{"id": "general", "title": "General"}, {"id": "system", "title": "System"}],
    "categories": [{"id": "general", "title": "General", "group": "general", "rows": [], "defaults": {}}],
}


def row(adapter: str, state: str, compat: str = "compatible", route: str | None = None, code: str = "ADAPTER_OK") -> dict[str, Any]:
    return {"adapterId": adapter, "displayName": adapter, "kind": "FallbackMedia", "version": "1", "state": state,
            "reasonCode": code, "reasonDetail": "", "licenseSpdx": "GPL-3.0-or-later", "gpl3Compat": compat, "routeBackendId": route}


class AdapterEngine(StubEngine):
    def __init__(self, fail: str | None = None) -> None:
        super().__init__()
        self.fail = fail
        self.rows = [row("fallback.ffmpeg", "Enabled", route="ffmpeg"), row("x.blocked", "BlockedByLicense", "incompatible")]

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "prefs.schema" and on_reply:
            self.sent.append((command, params or {}))
            on_reply(SCHEMA, None)
            return len(self.sent)
        if not command.startswith("adapter."):
            return super().execute(command, params, on_reply, on_error)
        self.sent.append((command, params or {}))
        if command == "adapter.list":
            on_reply({"adapters": self.rows, "store": "memory"}, None)
        elif self.fail:
            on_error(self.fail)
        else:
            self.rows[0] = row("fallback.ffmpeg", "Disabled" if command == "adapter.disable" else "Enabled", route="ffmpeg")
            on_reply(self.rows[0], None)
        return len(self.sent)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_the_page_is_in_the_system_group_and_is_qt_only() -> None:
    groups = {g["id"]: [c["id"] for c in pages] for g, pages in arrange(SCHEMA) if g is not None}
    assert groups["system"][0] == ADAPTERS_PAGE
    assert ADAPTERS_PAGE in QT_ONLY_PAGES


def test_the_rows_are_shown_and_the_buttons_follow_the_selection(app: Any) -> None:
    engine = AdapterEngine()
    d = PreferencesDialog(None, engine, ADAPTERS_PAGE, devices=audio)
    table = find(d, QtWidgets.QTableWidget, "settings.adapters.table")
    enable = find(d, QtWidgets.QPushButton, "settings.adapters.enable")
    disable = find(d, QtWidgets.QPushButton, "settings.adapters.disable")
    assert table.rowCount() == 2 and not enable.isEnabled() and not disable.isEnabled()
    table.selectRow(1)
    assert not enable.isEnabled() and not disable.isEnabled()
    assert "not compatible" in find(d, QtWidgets.QLabel, "settings.adapters.reason").text()
    table.selectRow(0)
    assert disable.isEnabled() and not enable.isEnabled()
    disable.click()
    assert ("adapter.disable", {"adapterId": "fallback.ffmpeg"}) in engine.sent
    assert enable.isEnabled() and not disable.isEnabled()
    enable.click()
    assert ("adapter.enable", {"adapterId": "fallback.ffmpeg"}) in engine.sent
    d.close()


def test_a_refusal_is_shown(app: Any) -> None:
    engine = AdapterEngine("ADAPTER_HANDSHAKE_MISMATCH: no")
    d = PreferencesDialog(None, engine, ADAPTERS_PAGE, devices=audio)
    find(d, QtWidgets.QTableWidget, "settings.adapters.table").selectRow(0)
    find(d, QtWidgets.QPushButton, "settings.adapters.health").click()
    error = find(d, QtWidgets.QLabel, "settings.adapters.error")
    assert "did not match" in error.text() and error.isVisibleTo(d)
    d.close()
