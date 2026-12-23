"""Hardware & Devices ▸ Drawing Tablets and MIDI & Control Devices (CFA4-SETTINGS-HW-005 R2–R4,
docs/plans/CFA4-SETTINGS-HW-005.md): a fake tablet list, the engine's ``surface.devices`` and
``timecodeSync.devices`` on one read-only page, the links to the pages that set them up, the
Overview rows.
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

from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_inputs import Tablet, tablets  # noqa: E402

from test_qt_settings_devices import Engine  # noqa: E402

PENS = [
    Tablet("1001", "Wacom Intuos Pro Pen", "pen", 2, "seat0", frozenset({"pressure", "tilt", "hover"})),
    Tablet("1002", "Wacom Puck", "puck", 5, "seat0"),
]
SURFACES = {
    "enabled": True,
    "devices": [
        {"device": "midi:20:0", "name": "nanoKONTROL2", "protocol": "midi", "driver": "generic-midi", "state": "online", "port": "20:0",
         "enabled": True, "profile": "cfa4.generic-midi"},
        {"device": "hid:0b33:0030:usb-1", "name": "ShuttlePRO v2", "protocol": "hid", "driver": "hid-shuttle", "state": "error", "port": "/dev/hidraw3",
         "vid": 0x0B33, "pid": 0x0030, "enabled": False, "profile": "cfa4.shuttlepro", "error": "no read permission on /dev/hidraw3"},
    ],
    "problems": ["no ALSA sequencer"],
}
PORTS = {"ltcInputs": [], "ltcOutputs": [], "mtcInputs": ["MIDI Sync 20:0"], "mtcOutputs": ["MIDI Sync 20:1"]}
VALUES = {
    "memory": {"frameCacheMb": 512},
    "controlSurfaces": {"devices": [{"device": "midi:20:0", "bindings": [{"control": 1}, {"control": 2}]}]},
    "timecodeSync": {"chase": True, "source": "mtc", "mtcInputPort": "MIDI Sync 20:0", "generateMtc": False, "mtcOutputPort": ""},
}


class MidiEngine(Engine):
    values = VALUES

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        answers = {"surface.devices": SURFACES, "timecodeSync.devices": PORTS}
        if method in answers:
            self.sent.append((method, params or {}))
            on_reply(answers[method], None)
            return len(self.sent)
        return super().call(method, params, on_reply, on_error)

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        answers = {"controlSurfaces.profiles": {"profiles": [{"id": "cfa4.generic-midi", "name": "Generic MIDI"}]},
                   "surface.profile.warnings": {"devices": [{"device": "midi:20:0", "warnings": ["two controls share CC 16"]}]}}
        if command in answers:
            self.sent.append((command, params or {}))
            on_reply(answers[command], None)
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    from PySide6.QtCore import QCoreApplication, QEvent

    QCoreApplication.sendPostedEvents(None, QEvent.Type.DeferredDelete)  # the tabs of the device chosen before
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def labels(w: Any) -> list[str]:
    """A rows_widget's key and value texts, row by row."""
    form = w.layout()
    out: list[str] = []
    for r in range(form.rowCount()):
        for role in (QtWidgets.QFormLayout.ItemRole.LabelRole, QtWidgets.QFormLayout.ItemRole.FieldRole):
            item = form.itemAt(r, role)
            if item is not None and item.widget() is not None:
                out.append(item.widget().text())
    return out


def dialog(page: str, pens: Any = None) -> PreferencesDialog:
    return PreferencesDialog(None, MidiEngine(), page, displays=list, mounts=list, video_inputs=list, card_roots=list,
                             pens=pens or (lambda: list(PENS)))


def test_real_tablets_do_not_fail(app: Any) -> None:
    assert all(isinstance(t, Tablet) for t in tablets())


def test_tablets_page(app: Any) -> None:
    d = dialog("tablets")
    lst = find(d, QtWidgets.QListWidget, "settings.tablets.page.list")
    assert [lst.item(i).text() for i in range(lst.count())] == ["Wacom Intuos Pro Pen\nPen", "Wacom Puck\nPuck (tablet mouse)"]
    tabs = find(d, QtWidgets.QTabWidget, "settings.tablets.page.tabs")
    assert [tabs.tabText(i) for i in range(tabs.count())] == ["Details", "Capabilities", "Settings", "Drivers", "Diagnostics"]
    assert "2" in labels(find(d, QtWidgets.QWidget, "settings.tablets.details"))
    caps = labels(find(d, QtWidgets.QWidget, "settings.tablets.capabilities"))
    assert caps == ["Pressure", "Yes", "Tilt (X/Y)", "Yes", "Rotation", "No", "Tangential pressure", "No", "Hover", "Yes"]
    assert "2 tablet device(s) found" in find(d, QtWidgets.QLabel, "settings.tablets.log").text()
    d.close()
    empty = dialog("tablets", pens=list)
    assert find(empty, QtWidgets.QLabel, "settings.tablets.page.empty").text() == "No drawing tablet found."
    empty.close()


def test_tablets_drivers_tab_shows_the_research_catalog(app: Any) -> None:
    d = dialog("tablets")
    rows = labels(find(d, QtWidgets.QWidget, "settings.tablets.drivers"))
    assert "libwacom" in rows and "OpenTabletDriver" in rows
    value = dict(zip(rows[0::2], rows[1::2], strict=True))
    assert value["libwacom"].startswith("libwacom-bin 2.18.0-1 · MIT · https://")
    assert value["XPPen Linux driver"].startswith("Not available · Not available · https://")  # nothing guessed
    assert not d.findChildren(QtWidgets.QLabel, "settings.tablets.drivers.error")
    d.close()


def test_tablets_drivers_tab_survives_a_broken_catalog(app: Any) -> None:
    from cfa4_qt.drawing_tablet_catalog import CatalogError
    from cfa4_qt.panels.settings_inputs import TabletPages

    def broken() -> dict[str, Any]:
        raise CatalogError("catalog: broken")

    pages = TabletPages(None, lambda _p: None, lambda: list(PENS), broken)
    parent = QtWidgets.QWidget()  # keep the parent alive: the box is its child
    box = pages._drivers(parent, lambda parent, text, name="", **_k: QtWidgets.QLabel(text, parent))
    assert [w.text() for w in box.findChildren(QtWidgets.QLabel)][-1] == "The driver catalog could not be read."


def test_midi_page(app: Any) -> None:
    d = dialog("midi")
    lst = find(d, QtWidgets.QListWidget, "settings.midi.page.list")
    assert [lst.item(i).text() for i in range(lst.count())] == [
        "nanoKONTROL2\nMIDI controller · In use", "ShuttlePRO v2\nJog/shuttle (HID) · Not used",
        "MIDI Sync 20:0\nMIDI Timecode input · In use", "MIDI Sync 20:1\nMIDI Timecode output · Not used"]
    caps = labels(find(d, QtWidgets.QWidget, "settings.midi.capabilities"))
    assert caps == ["Profile", "Generic MIDI", "Assignments", "2", "In use", "Yes"]
    log = find(d, QtWidgets.QLabel, "settings.midi.log").text()
    assert "no ALSA sequencer" in log and "two controls share CC 16" in log
    page = find(d, QtWidgets.QWidget, "settings.midi.page")
    page.select("hid:0b33:0030:usb-1")
    assert "0b33:0030" in labels(find(d, QtWidgets.QWidget, "settings.midi.details"))
    assert find(d, QtWidgets.QLabel, "settings.midi.log").text().startswith("no read permission")
    page.select("mtcIn:MIDI Sync 20:0")
    assert labels(find(d, QtWidgets.QWidget, "settings.midi.capabilities"))[:2] == ["MIDI Timecode", "Receives"]
    d.close()


def test_midi_links_and_overview(app: Any) -> None:
    from test_qt_settings_overview import SCHEMA

    schema = {**SCHEMA, "categories": [*SCHEMA["categories"], {"id": "timecodeSync", "title": "Timecode Sync", "group": "hardware", "rows": [], "defaults": {}}]}

    class E(MidiEngine):
        def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
            if command == "prefs.schema":
                on_reply(schema, None)
                return 0
            return super().execute(command, params, on_reply, on_error)

    d = PreferencesDialog(None, E(), "hardwareOverview", displays=list, mounts=list, video_inputs=list, card_roots=list, pens=lambda: list(PENS))
    assert find(d, QtWidgets.QLabel, "settings.overview.tablets.summary").text() == "2 tablet device(s)"
    find(d, QtWidgets.QPushButton, "settings.overview.midi.open").click()
    assert d.page == "midi"
    find(d, QtWidgets.QTabWidget, "settings.midi.page.tabs").setCurrentIndex(2)
    find(d, QtWidgets.QPushButton, "settings.midi.open.controlSurfaces").click()
    assert d.page == "controlSurfaces"
    d.select_page("midi")
    find(d, QtWidgets.QWidget, "settings.midi.page").select("mtcOut:MIDI Sync 20:1")
    find(d, QtWidgets.QTabWidget, "settings.midi.page.tabs").setCurrentIndex(2)
    find(d, QtWidgets.QPushButton, "settings.midi.open.timecodeSync").click()
    assert d.page == "timecodeSync"
    d.close()
