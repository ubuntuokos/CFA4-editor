"""Settings ▸ System ▸ External Sources (CFA4-VIDEO-EXTERNAL-SOURCES-001 F3.5, PR-E). Offscreen."""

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
from cfa4_qt.panels.settings_external import EXTERNAL_PAGE  # noqa: E402
from cfa4_qt.panels.settings_hardware import QT_ONLY_PAGES, arrange  # noqa: E402

from test_qt_settings_overview import StubEngine, audio, find  # noqa: E402

SCHEMA: dict[str, Any] = {
    "groups": [
        {"id": "general", "title": "General"},
        {"id": "system", "title": "System"},
    ],
    "categories": [
        {"id": "general", "title": "General", "group": "general", "rows": [], "defaults": {}},
        {"id": "diagnostics", "title": "Logs and Diagnostics", "group": "system", "rows": [], "defaults": {}},
    ],
}


class ExternalEngine(StubEngine):
    """Stub engine backing external.status, prefs.set, external.log and external.log.clear."""

    def __init__(
        self,
        *,
        network: bool = False,
        download: bool = False,
        providers: dict[str, bool] | None = None,
        entries: list[dict[str, Any]] | None = None,
        fetch_available: bool = True,
    ) -> None:
        super().__init__()
        self.network = network
        self.download = download
        self.providers: dict[str, bool] = dict(providers or {})
        self.entries: list[dict[str, Any]] = list(entries or [])
        self.fetch_available = fetch_available
        self.human_sent: list[tuple[str, dict[str, Any]]] = []

    def execute(
        self,
        command: str,
        params: dict[str, Any] | None = None,
        on_reply: Any = None,
        on_error: Any = None,
    ) -> int:
        if command == "prefs.schema" and on_reply:
            self.sent.append((command, dict(params or {})))
            on_reply(SCHEMA, None)
            return len(self.sent)
        if command == "external.status" and on_reply:
            self.sent.append((command, dict(params or {})))
            fetch = (
                {"available": True, "path": "/usr/local/bin/cfa4-fetch"}
                if self.fetch_available
                else {"available": False, "reason": "not found"}
            )
            on_reply(
                {
                    "network": self.network,
                    "download": self.download and self.network,
                    "providers": dict(self.providers),
                    "fetch": fetch,
                },
                None,
            )
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)

    def human_execute(
        self,
        command: str,
        params: dict[str, Any] | None = None,
        on_reply: Any = None,
        on_error: Any = None,
    ) -> int:
        p = dict(params or {})
        self.human_sent.append((command, p))
        if command == "prefs.set":
            key = str(p.get("key") or "")
            val = bool(p.get("value"))
            if key == "external.network.enabled":
                self.network = val
                if not val:
                    self.download = False
            elif key == "external.download.enabled":
                self.download = val if self.network else False
            elif key.startswith("external.providers.") and key.endswith(".enabled"):
                pid = key.removeprefix("external.providers.").removesuffix(".enabled")
                self.providers[pid] = val
            if on_reply:
                on_reply({"ok": True}, None)
            return len(self.human_sent)
        if command == "external.log":
            if on_reply:
                on_reply({"path": "/tmp/external-requests.log", "entries": list(self.entries)}, None)
            return len(self.human_sent)
        if command == "external.log.clear":
            removed = 1 if self.entries else 0
            self.entries.clear()
            if on_reply:
                on_reply({"path": "/tmp/external-requests.log", "cleared": True, "removedFiles": removed}, None)
            return len(self.human_sent)
        if on_error:
            on_error(f"unknown human command: {command}")
        return len(self.human_sent)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_external_page_is_registered_in_system_group_and_qt_only() -> None:
    groups = {g["id"]: [c["id"] for c in pages] for g, pages in arrange(SCHEMA) if g is not None}
    assert EXTERNAL_PAGE in groups["system"]
    assert EXTERNAL_PAGE in QT_ONLY_PAGES


def test_defaults_all_switches_off_and_empty_log(app: Any) -> None:
    engine = ExternalEngine(providers={"oembed:pelda": False}, fetch_available=False)
    d = PreferencesDialog(None, engine, EXTERNAL_PAGE, devices=audio)
    scope = find(d, QtWidgets.QLabel, "settings.external.scope")
    assert "Protection scope:" in scope.text()
    fetch = find(d, QtWidgets.QLabel, "settings.external.fetch")
    assert "not installed" in fetch.text()

    net = find(d, QtWidgets.QCheckBox, "settings.external.network")
    dl = find(d, QtWidgets.QCheckBox, "settings.external.download")
    prov = find(d, QtWidgets.QCheckBox, "settings.external.provider.oembed:pelda")
    assert not net.isChecked()
    assert not dl.isChecked() and not dl.isEnabled()
    assert not prov.isChecked()

    empty = find(d, QtWidgets.QLabel, "settings.external.log.empty")
    table = find(d, QtWidgets.QTableWidget, "settings.external.log.table")
    assert not empty.isHidden()
    assert table.isHidden() and table.rowCount() == 0

    # external.log was fetched via human_execute, never via plain execute
    assert [c for c, _p in engine.human_sent] == ["external.log"]
    assert all(c != "external.log" for c, _p in engine.sent)
    d.close()


def test_switches_use_human_execute_and_enforce_network_download_dependency(app: Any) -> None:
    engine = ExternalEngine(providers={"oembed:pelda": False, "download:example": False})
    d = PreferencesDialog(None, engine, EXTERNAL_PAGE, devices=audio)
    net = find(d, QtWidgets.QCheckBox, "settings.external.network")
    dl = find(d, QtWidgets.QCheckBox, "settings.external.download")
    prov = find(d, QtWidgets.QCheckBox, "settings.external.provider.oembed:pelda")

    # Turning network on enables download
    net.setChecked(True)
    app.processEvents()
    assert dl.isEnabled()
    assert ("prefs.set", {"key": "external.network.enabled", "value": True}) in engine.human_sent

    # Turning download on sends human_execute prefs.set
    dl.setChecked(True)
    app.processEvents()
    assert dl.isChecked()
    assert ("prefs.set", {"key": "external.download.enabled", "value": True}) in engine.human_sent

    # Toggling provider sends human_execute prefs.set
    prov.setChecked(True)
    app.processEvents()
    assert ("prefs.set", {"key": "external.providers.oembed:pelda.enabled", "value": True}) in engine.human_sent

    # Turning network off disables and unchecks download
    net.setChecked(False)
    app.processEvents()
    assert not dl.isChecked() and not dl.isEnabled()
    assert ("prefs.set", {"key": "external.network.enabled", "value": False}) in engine.human_sent

    # Plain execute never received prefs.set for external switches
    assert all(c != "prefs.set" for c, _p in engine.sent)
    d.close()


def test_log_table_loads_and_clear_requires_confirmation(app: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    entries: list[dict[str, Any]] = [
        {
            "ts_utc": "2026-12-22T02:10:00Z",
            "request_id": "req-1",
            "provider": "oembed:pelda",
            "purpose": "oembed",
            "host": "example.org",
            "url": "https://example.org/oembed?v=1",
            "decision": "approved",
            "status": 200,
            "bytes": 512,
        },
        {
            "ts_utc": "2026-12-22T02:11:00Z",
            "request_id": "req-2",
            "provider": "oembed:pelda",
            "purpose": "download",
            "host": "example.org",
            "url": "https://example.org/file.bin",
            "decision": "refused_by_policy",
            "error": "external downloads are off",
        },
    ]
    engine = ExternalEngine(entries=entries)
    d = PreferencesDialog(None, engine, EXTERNAL_PAGE, devices=audio)
    table = find(d, QtWidgets.QTableWidget, "settings.external.log.table")
    empty = find(d, QtWidgets.QLabel, "settings.external.log.empty")
    clear_btn = find(d, QtWidgets.QPushButton, "settings.external.log.clear")
    refresh_btn = find(d, QtWidgets.QPushButton, "settings.external.log.refresh")

    assert not table.isHidden() and empty.isHidden()
    assert table.rowCount() == 2
    assert table.item(0, 0).text() == "2026-12-22T02:10:00Z"
    assert table.item(0, 1).text() == "oembed:pelda"
    assert table.item(0, 2).text() == "https://example.org/oembed?v=1"
    assert table.item(0, 3).text() == "approved"
    assert table.item(0, 4).text() == "200 · 512 B"
    assert table.item(1, 3).text() == "refused_by_policy"
    assert table.item(1, 4).text() == "external downloads are off"

    # Cancelling confirmation does not clear the log
    monkeypatch.setattr(
        QtWidgets.QMessageBox,
        "question",
        staticmethod(lambda *_a, **_kw: QtWidgets.QMessageBox.StandardButton.No),
    )
    clear_btn.click()
    app.processEvents()
    assert all(c != "external.log.clear" for c, _p in engine.human_sent)
    assert table.rowCount() == 2

    # Refresh re-queries external.log via human_execute
    before_log_calls = sum(1 for c, _p in engine.human_sent if c == "external.log")
    refresh_btn.click()
    app.processEvents()
    assert sum(1 for c, _p in engine.human_sent if c == "external.log") == before_log_calls + 1

    # Confirming clear calls human_execute("external.log.clear", {}) and empties table
    monkeypatch.setattr(
        QtWidgets.QMessageBox,
        "question",
        staticmethod(lambda *_a, **_kw: QtWidgets.QMessageBox.StandardButton.Yes),
    )
    clear_btn.click()
    app.processEvents()
    assert ("external.log.clear", {}) in engine.human_sent
    assert all(c != "external.log.clear" for c, _p in engine.sent)
    assert table.rowCount() == 0 and table.isHidden() and not empty.isHidden()
    d.close()
