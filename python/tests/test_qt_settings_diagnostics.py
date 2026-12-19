"""Settings ▸ System ▸ Logs and Diagnostics and ▸ Versions (CFA4-SETTINGS-PAGES-001 §8, P7 and P8). Offscreen."""

from __future__ import annotations

import os
import zipfile
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt import __version__  # noqa: E402
from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_diagnostics import bundle_name, create_bundle, version_rows, versions_text  # noqa: E402

from test_qt_settings_hardware import SCHEMA, StubEngine  # noqa: E402

DIAGNOSTICS = {"id": "diagnostics", "group": "system", "title": "Logs and Diagnostics", "rows": [
    {"type": "field", "field": {"key": "diagnostics.logLevel", "label": "Log level",
                                "kind": {"type": "choice", "options": [["warn", "Warnings"], ["info", "Information"], ["debug", "Debugging"]]}}},
    {"type": "custom", "id": "diagnosticsTools"},
], "defaults": {"diagnostics": {"logLevel": "warn"}}}
BACKENDS = {"backends": [
    {"id": "builtin", "name": "CFA4 engine", "available": True},
    {"id": "ffmpeg", "name": "FFmpeg", "available": True, "compiledIn": True, "version": "9.9.9", "license": "GPL-3.0-or-later",
     "restricted": [{"name": "x264", "available": True}, {"name": "x265", "available": False}]},
    {"id": "gstreamer", "name": "GStreamer", "available": False, "compiledIn": True},
]}


class Engine(StubEngine):
    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if method == "app.versions":
            self.sent.append((method, params or {}))
            on_reply({"engine": "0.10.0", "program": "cfa4-cli"}, None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "prefs.schema" and on_reply:
            self.sent.append((command, params or {}))
            on_reply({"groups": [*SCHEMA["groups"], {"id": "system", "title": "System"}], "categories": [*SCHEMA["categories"], DIAGNOSTICS]}, None)
            return len(self.sent)
        if command == "media.backends" and on_reply:
            self.sent.append((command, params or {}))
            on_reply(BACKENDS, None)
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    QtWidgets.QApplication.sendPostedEvents(None, 52)
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def test_version_rows_say_what_each_component_is() -> None:
    rows = dict(version_rows({"engine": "0.10.0"}, BACKENDS))
    assert rows["CFA4 editor"] == __version__ and rows["CFA4 engine"] == "0.10.0"
    assert rows["FFmpeg"] == "9.9.9 (GPL-3.0-or-later)" and rows["GStreamer"] == "not found on this computer"
    assert rows["x264"] == "installed" and rows["x265"] == "not installed"
    assert {"Qt", "PySide6", "Python"} <= set(rows)
    unknown = dict(version_rows(None, None))
    assert unknown["CFA4 engine"] == "not known" and "FFmpeg" not in unknown
    hostile = dict(version_rows({"engine": 7}, {"backends": [3, {"id": "x"}, {"id": "y", "available": True, "restricted": [5, {}]}]}))
    assert hostile["CFA4 engine"] == "7" and hostile["x"] == "not part of this build" and hostile["y"] == "not known"
    assert versions_text([("A", "1"), ("B", "2")]) == "A: 1\nB: 2"


def test_the_versions_page_lists_the_components_and_copies_them(app: Any) -> None:
    eng = Engine()
    d = PreferencesDialog(None, eng, "versions")
    assert ("app.versions", {}) in eng.sent and ("media.backends", {}) in eng.sent
    table = find(d, QtWidgets.QTableWidget, "settings.versions.table")
    cells = {table.item(r, 0).text(): table.item(r, 1).text() for r in range(table.rowCount())}
    assert cells["CFA4 engine"] == "0.10.0" and cells["FFmpeg"].startswith("9.9.9")
    find(d, QtWidgets.QPushButton, "settings.versions.copy").click()
    assert "CFA4 engine: 0.10.0" in QtWidgets.QApplication.clipboard().text()
    assert find(d, QtWidgets.QLabel, "settings.versions.status").text() == "Copied."
    # a read-only page: Reset does nothing to it
    assert not d.reset_button.isEnabled()
    d.close()


def test_the_diagnostics_page_has_the_level_and_the_tools(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setenv("CFA4_DATA_DIR", str(tmp_path))
    eng = Engine()
    d = PreferencesDialog(None, eng, "diagnostics")
    assert d.findChild(QtWidgets.QComboBox, "settings.diagnostics.logLevel") is not None
    assert str(tmp_path / "Logs") in find(d, QtWidgets.QLabel, "settings.diagnostics.logPath").text()
    assert find(d, QtWidgets.QPushButton, "settings.diagnostics.openLogs").isEnabled()
    assert find(d, QtWidgets.QPushButton, "settings.diagnostics.bundle").isEnabled()
    d.close()


def test_creating_a_bundle_writes_the_zip_and_reports(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    data = tmp_path / "data"
    (data / "Logs").mkdir(parents=True)
    (data / "Logs" / "engine-2026-12-19.log").write_text("hello\n", encoding="utf-8")
    monkeypatch.setenv("CFA4_DATA_DIR", str(data))
    said: list[str] = []
    dest = tmp_path / "out.zip"
    create_bundle(Engine(), dest, said.append)
    assert said[0] == "Collecting…" and said[-1].startswith(f"Bundle written: {dest}")
    with zipfile.ZipFile(dest) as z:
        assert {"logs/engine-2026-12-19.log", "versions.json", "media.backends.json", "preferences.json", "README.txt"} <= set(z.namelist())
    # an unwritable target is reported, not raised
    said.clear()
    create_bundle(Engine(), tmp_path / "no" / "such" / "dir.zip", said.append)
    assert said[-1].startswith("The bundle could not be written")


def test_bundle_names_are_sortable() -> None:
    assert bundle_name(0) == "cfa4-diagnostics-19700101-000000.zip"
