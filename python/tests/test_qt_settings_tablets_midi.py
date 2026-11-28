"""Settings ▸ Hardware & Devices ▸ Drawing Tablets and MIDI & Control Devices
(docs/plans/CFA4-SETTINGS-HW-005.md R2, R3, R4): the device lists, their tabs, the links to Control
Surfaces and Timecode Sync and the Overview rows. Fake tablet list and engine answers."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_tablets import Tablet, TabletsPage, screen_for, tablets  # noqa: E402
from test_qt_settings_hardware import SCHEMA, StubEngine, find  # noqa: E402

SURFACES = {"enabled": True, "problems": ["hidraw: no read permission on /dev/hidraw4"], "devices": [
    {"device": "midi:24:0", "name": "nanoKONTROL2", "protocol": "midi", "driver": "generic-midi", "state": "online",
     "port": "24:0", "enabled": True, "profile": "generic-midi"},
    {"device": "hid:0b33:0030:usb-1", "name": "ShuttlePRO v2", "protocol": "hid", "driver": "hid-shuttle", "state": "online",
     "port": "/dev/hidraw3", "vid": 0x0B33, "pid": 0x0030, "enabled": False, "profile": ""},
]}
PORTS = {"ltcInputs": ["Default"], "ltcOutputs": [], "mtcInputs": ["MIDI Sync 20:0"], "mtcOutputs": ["MIDI Sync 20:1"]}
PROFILES = {"profiles": [{"id": "generic-midi", "name": "Generic MIDI", "driver": "generic-midi"},
                         {"id": "shuttle-pro", "name": "ShuttlePRO", "driver": "hid-shuttle"}]}
WARNINGS = {"devices": [{"device": "midi:24:0", "warnings": ["CC 16 is assigned twice"]}]}
# a schema with the pages the MIDI page links to
LINKED = {**SCHEMA, "categories": [*SCHEMA["categories"],
                                   {"id": "controlSurfaces", "title": "Control Surfaces", "group": "hardware",
                                    "rows": [{"type": "custom", "id": "controlSurfaces"}]},
                                   {"id": "timecodeSync", "title": "Timecode Sync", "group": "hardware", "rows": []}]}


class MidiEngine(StubEngine):
    def __init__(self) -> None:
        super().__init__()
        self.values = {**self.values,
                       "controlSurfaces": {"devices": [{"device": "midi:24:0", "enabled": True, "profile": "generic-midi",
                                                        "bindings": [{"control": "cc:1:16"}, {"control": "cc:1:17"}]}]},
                       "timecodeSync": {"chase": True, "source": "mtc", "mtcInputPort": "MIDI Sync 20:0", "generateMtc": False,
                                        "mtcOutputPort": ""}}

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        answers = {"surface.devices": SURFACES, "timecodeSync.devices": PORTS, "surface.state": {}}
        if method in answers:
            self.sent.append((method, params or {}))
            on_reply(answers[method], None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        answers: dict[str, Any] = {"controlSurfaces.profiles": PROFILES, "surface.profile.warnings": WARNINGS, "surface.audit": [],
                                   "prefs.schema": LINKED}
        if command in answers:
            self.sent.append((command, params or {}))
            if on_reply:
                on_reply(answers[command], None)
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)


PEN = Tablet("12:345:stylus", "Wacom Intuos Pro Pen", "stylus", buttons=2, system_id=12, seat="seat0",
             capabilities=frozenset({"pressure", "tilt", "hover"}))
PUCK = Tablet("13:0:puck", "Wacom Puck", "puck", buttons=5, system_id=13)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def _texts(w: Any) -> list[str]:
    return [label.text() for label in w.findChildren(QtWidgets.QLabel)]


def test_tablets_page_lists_the_pens_and_their_capabilities(app: Any) -> None:
    d = PreferencesDialog(None, StubEngine(), "general")
    d.tablets = TabletsPage(lambda: [PEN, PUCK])
    d.select_page("tablets")
    assert find(d, QtWidgets.QLabel, "settings.tablets.status").text() == "Drawing Tablets"
    lst = find(d, QtWidgets.QListWidget, "settings.tablets.page.list")
    assert lst.count() == 2 and "Wacom Intuos Pro Pen" in lst.item(0).text()
    details = find(d, QtWidgets.QWidget, "settings.tablets.page.tab.details")
    assert "Type: Pen" in _texts(details) and "Buttons: 2" in _texts(details) and "Display: not known" in _texts(details)
    assert find(d, QtWidgets.QLabel, "settings.tablets.cap.pressure").text() == "Pressure: Yes"
    assert find(d, QtWidgets.QLabel, "settings.tablets.cap.rotation").text() == "Rotation: No"
    assert find(d, QtWidgets.QLabel, "settings.tablets.cap.tilt").text() == "Tilt (X/Y): Yes"
    settings = find(d, QtWidgets.QWidget, "settings.tablets.page.tab.settings")
    assert any("system settings" in t for t in _texts(settings))
    # the second device, and the selection survives a rebuild
    lst.setCurrentRow(1)
    d.select_page("tablets")
    assert find(d, QtWidgets.QListWidget, "settings.tablets.page.list").currentRow() == 1
    assert "Type: Puck (tablet mouse)" in _texts(find(d, QtWidgets.QWidget, "settings.tablets.page.tab.details"))
    diagnostics = find(d, QtWidgets.QWidget, "settings.tablets.page.tab.diagnostics")
    assert any("Detected 2 tablet device(s)." in t for t in _texts(diagnostics))
    d.close()


def test_tablets_empty_page_overview_row_and_real_list(app: Any) -> None:
    d = PreferencesDialog(None, StubEngine(), "general")
    d.tablets = TabletsPage(lambda: [])
    d.overview.extra = [("tablets", "Drawing Tablets", d.tablets.summary)]
    d.select_page("tablets")
    assert find(d, QtWidgets.QLabel, "settings.tablets.status").text() == "No drawing tablet found."
    d.select_page("hardwareOverview")
    assert find(d, QtWidgets.QLabel, "settings.overview.tablets.summary").text() == "No drawing tablet found."
    d.tablets = TabletsPage(lambda: [PEN])
    d.overview.extra = [("tablets", "Drawing Tablets", d.tablets.summary)]
    d.select_page("hardwareOverview")
    assert find(d, QtWidgets.QLabel, "settings.overview.tablets.summary").text() == "1 tablet device(s)"
    d.close()
    # the real list (offscreen: no tablets) and the display lookup do not fail
    assert isinstance(tablets(), list)
    assert screen_for((0, 0, 0, 0)) == ""
    assert screen_for((5, 6, 7, 8)) in ("7 × 8 at 5, 6",)


def test_midi_page_lists_controllers_and_timecode_ports(app: Any) -> None:
    engine = MidiEngine()
    d = PreferencesDialog(None, engine, "general")
    d.select_page("midi")
    for method in ("surface.devices", "timecodeSync.devices", "controlSurfaces.profiles", "surface.profile.warnings"):
        assert method in [m for m, _p in engine.sent], method
    lst = find(d, QtWidgets.QListWidget, "settings.midi.page.list")
    items = [lst.item(i).text() for i in range(lst.count())]
    assert len(items) == 4
    assert "nanoKONTROL2" in items[0] and "MIDI controller" in items[0] and "In use" in items[0]
    assert "ShuttlePRO v2" in items[1] and "Jog/shuttle (HID)" in items[1] and "Not used" in items[1]
    assert "MIDI timecode input" in items[2] and "In use" in items[2]
    assert "MIDI timecode output" in items[3] and "Not used" in items[3]
    details = find(d, QtWidgets.QWidget, "settings.midi.page.tab.details")
    assert "Device: midi:24:0" in _texts(details)
    assert find(d, QtWidgets.QLabel, "settings.midi.profile").text() == "Profile: Generic MIDI"
    assert find(d, QtWidgets.QLabel, "settings.midi.assignments").text() == "2 assignment(s)"
    diagnostics = find(d, QtWidgets.QWidget, "settings.midi.page.tab.diagnostics")
    assert "hidraw" in find(diagnostics, QtWidgets.QLabel, "settings.midi.problem").text()
    assert "assigned twice" in find(diagnostics, QtWidgets.QLabel, "settings.midi.warnings").text()
    # the HID device: vendor and product ID; its link opens Control Surfaces
    lst.setCurrentRow(1)
    d.select_page("midi")  # a fresh page, so the old tab's widgets are gone
    assert "Vendor and product ID: 0b33:0030" in _texts(find(d, QtWidgets.QWidget, "settings.midi.page.tab.details"))
    link = find(d, QtWidgets.QPushButton, "settings.midi.open.controlSurfaces")
    assert link.isEnabled()
    link.click()
    assert d.page == "controlSurfaces"
    # a timecode port: receives MTC, and its link opens Timecode Sync
    d.select_page("midi")
    find(d, QtWidgets.QListWidget, "settings.midi.page.list").setCurrentRow(2)
    d.select_page("midi")
    assert find(d, QtWidgets.QLabel, "settings.midi.mtc").text() == "Receives MIDI timecode: Yes"
    find(d, QtWidgets.QPushButton, "settings.midi.open.timecodeSync").click()
    assert d.page == "timecodeSync"
    # the Overview row is MIDI & Control Devices and opens this page
    d.select_page("hardwareOverview")
    assert find(d, QtWidgets.QLabel, "settings.overview.midi.summary").text() == "2 connected"
    find(d, QtWidgets.QPushButton, "settings.overview.midi.open").click()
    assert d.page == "midi"
    d.close()


def test_midi_page_without_the_linked_pages(app: Any) -> None:
    d = PreferencesDialog(None, StubEngine(), "general")
    d.select_page("midi")
    # the stub engine does not answer surface.devices: still looking
    assert find(d, QtWidgets.QLabel, "settings.midi.status").text() == "Looking for devices…"
    d.midi.surfaces, d.midi.ports = {"devices": []}, {}
    d.select_page("midi")
    assert find(d, QtWidgets.QLabel, "settings.midi.status").text() == "No MIDI or control device found."
    assert not find(d, QtWidgets.QPushButton, "settings.midi.open.controlSurfaces").isEnabled()
    d.close()
