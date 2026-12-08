"""Hardware & Devices ▸ Overview and the common device page (CFA4-SETTINGS-HW-003 R4,
docs/plans/CFA4-SETTINGS-HW-003.md): the Overview's rows summarise the reports the dialog already
asks for and open their pages; the Accelerators page is a device page (list left, Details /
Capabilities / Drivers / Diagnostics right) that keeps its tables on the Capabilities tab.
"""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.device_page import DeviceEntry, DevicePage, rows_widget  # noqa: E402
from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_audio import AudioDevice  # noqa: E402

from test_qt_settings_hardware import CODECS, HARDWARE  # noqa: E402
from test_qt_settings_system import components  # noqa: E402

SCHEMA: dict[str, Any] = {
    "groups": [{"id": "general", "title": "General"}, {"id": "media", "title": "Media & Playback"},
               {"id": "hardware", "title": "Hardware & Devices"}],
    "categories": [
        {"id": "general", "title": "General", "group": "general", "rows": [], "defaults": {}},
        {"id": "playback", "title": "Playback", "group": "media", "rows": [], "defaults": {}},
        {"id": "audioHardware", "title": "Audio Hardware", "group": "hardware", "rows": [], "defaults": {}},
        {"id": "memory", "title": "Memory", "group": "hardware", "rows": [], "defaults": {}},
        {"id": "controlSurfaces", "title": "Control Surfaces", "group": "hardware", "rows": [], "defaults": {}},
    ],
}


class StubEngine:
    def __init__(self, surfaces: dict[str, Any] | None = None) -> None:
        self.sent: list[tuple[str, dict[str, Any]]] = []
        self.surfaces = surfaces or {"devices": [{"id": "midi:1", "name": "X-Touch"}]}

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.sent.append((method, params or {}))
        answers = {"hardware.inventory": HARDWARE, "codecs.capabilities": CODECS, "system.components": components(),
                   "surface.devices": self.surfaces}
        if method in answers:
            on_reply(answers[method], None)
        return len(self.sent)

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.sent.append((command, params or {}))
        replies = {"prefs.schema": SCHEMA, "prefs.get": {"values": {"memory": {"frameCacheMb": 512}}}, "prefs.set": {}}
        if command in replies and on_reply:
            on_reply(replies[command], None)
        return len(self.sent)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def audio() -> dict[str, Any]:
    return {"outputs": ["Built-in Audio"], "inputs": []}


def test_the_overview_summarises_every_page_and_opens_it(app: Any) -> None:
    d = PreferencesDialog(None, StubEngine(), "hardwareOverview", devices=audio, audio=lambda: [AudioDevice("hw0", "Built-in Audio", True, True)])
    assert ("surface.devices", {}) in d.engine.sent and ("system.components", {}) in d.engine.sent

    def summary(page: str) -> str:
        return str(find(d, QtWidgets.QLabel, f"settings.overview.{page}.summary").text())

    assert summary("accelerators") == "1 GPU, 1 NPU"
    assert "group membership is missing" in find(d, QtWidgets.QLabel, "settings.overview.accelerators.warning").text()
    assert summary("decoding") == "Software decoding only"
    assert "no VA-API driver" in find(d, QtWidgets.QLabel, "settings.overview.decoding.warning").text()
    assert "GPU access: Missing" in summary("systemComponents")
    assert summary("memory") == "Decoded frames: 512.0 MB"
    assert summary("audioHardware") == "1 output(s), 0 input(s)"
    assert summary("midi") == "1 device(s) connected"
    frames = [w.objectName() for w in d.findChildren(QtWidgets.QFrame)
              if w.objectName().startswith("settings.overview.") and w.objectName().count(".") == 2]
    assert frames == ["settings.overview.accelerators", "settings.overview.displays", "settings.overview.storage", "settings.overview.cameras", "settings.overview.tablets", "settings.overview.decoding", "settings.overview.systemComponents",
                      "settings.overview.memory", "settings.overview.audioHardware", "settings.overview.midi"]
    find(d, QtWidgets.QPushButton, "settings.overview.memory.open").click()
    assert d.page == "memory"
    d.close()


def test_the_overview_warns_about_silence(app: Any) -> None:
    d = PreferencesDialog(None, StubEngine({"devices": []}), "hardwareOverview", devices=lambda: {"outputs": [], "inputs": []}, audio=list)
    assert "silent" in find(d, QtWidgets.QLabel, "settings.overview.audioHardware.warning").text()
    assert find(d, QtWidgets.QLabel, "settings.overview.midi.summary").text() == "No control surface connected."
    d.close()


def test_accelerators_is_a_device_page(app: Any) -> None:
    d = PreferencesDialog(None, StubEngine(), "accelerators", devices=audio)
    page = find(d, QtWidgets.QWidget, "settings.accelerators.page")
    lst = find(page, QtWidgets.QListWidget, "settings.accelerators.page.list")
    assert lst.count() == 2 and lst.currentRow() == 0
    tabs = find(page, QtWidgets.QTabWidget, "settings.accelerators.page.tabs")
    assert [tabs.tabText(i) for i in range(tabs.count())] == ["Details", "Capabilities", "Drivers", "Diagnostics"]
    assert find(d, QtWidgets.QTableWidget, "settings.accelerators.plans").rowCount() == 2
    assert "amdgpu" in find(d, QtWidgets.QLabel, "settings.accelerators.driver").text()
    assert "bad line" in find(d, QtWidgets.QLabel, "settings.accelerators.notes").text()
    # the choice survives a rebuild
    lst.setCurrentRow(1)
    assert "intel_vpu" in find(d, QtWidgets.QLabel, "settings.accelerators.driver").text()
    d.select_page("general")
    d.select_page("accelerators")
    assert find(d, QtWidgets.QListWidget, "settings.accelerators.page.list").currentRow() == 1
    d.close()


def test_device_page_without_devices_and_select(app: Any) -> None:
    parent = QtWidgets.QWidget()
    empty = DevicePage(parent, "t.page", [], lambda k, dev, p: QtWidgets.QLabel(k, p), empty_text="none here")
    assert find(empty, QtWidgets.QLabel, "t.page.empty").text() == "none here" and empty.current() is None
    chosen: list[str] = []
    page = DevicePage(parent, "t.page2", [DeviceEntry("a", "A"), DeviceEntry("b", "B", "warn", True)],
                      lambda k, dev, p: rows_widget(p, [("id", dev.id)], f"t.{k}"), on_select=chosen.append)
    assert page.select("b") and chosen == ["b"] and not page.select("zzz")
    assert page.current() == DeviceEntry("b", "B", "warn", True)
    parent.deleteLater()
