"""Hardware & Devices ▸ Displays, Storage Devices, Cameras & Card Readers as prefs.schema categories
(CFA4-SETTINGS-HW-009, docs/plans/CFA4-SETTINGS-HW-004.md chapter 10): the pages come from the schema, keep
their place in the list, draw the schema's fields on the device's Settings tab, and Reset works.
"""

from __future__ import annotations

import copy
import os
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings import PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_hardware import arrange  # noqa: E402

from test_qt_settings_cameras import make_cards  # noqa: E402
from test_qt_settings_devices import DISPLAYS, VOLUMES  # noqa: E402
from test_qt_settings_devices import Engine as DeviceEngine  # noqa: E402
from test_qt_settings_overview import SCHEMA  # noqa: E402


def _field(key: str, label: str, kind: dict[str, Any]) -> dict[str, Any]:
    return {"type": "field", "field": {"key": key, "label": label, "kind": kind, "wired": True, "enabledBy": None, "indent": False}}


# the three categories as the engine's prefs.schema sends them (crates/engine/src/settings.rs)
DEVICE_CATEGORIES: list[dict[str, Any]] = [
    {"id": "displays", "title": "Displays", "group": "hardware", "defaults": {"fullscreenPlayback": "auto"},
     "rows": [{"type": "custom", "id": "displayDevices"}, _field("displays.fullscreenPlayback", "Full-screen playback display", {"type": "text"})]},
    {"id": "storage", "title": "Storage Devices", "group": "hardware", "defaults": {"lowSpaceGb": 0},
     "rows": [{"type": "custom", "id": "storageDevices"},
              _field("storage.lowSpaceGb", "Warn when free space is below", {"type": "int", "min": 0.0, "max": 100000.0, "unit": "GB"})]},
    {"id": "cameras", "title": "Cameras & Card Readers", "group": "hardware", "defaults": {"onCardInserted": "notify"},
     "rows": [{"type": "custom", "id": "cameraDevices"},
              _field("cameras.onCardInserted", "When a camera card is inserted",
                     {"type": "choice", "choices": [{"value": "nothing", "label": "Nothing"}, {"value": "notify", "label": "Notify"},
                                                    {"value": "openMediaBrowser", "label": "Open the Media Browser"}]})]},
]
DEVICE_CATEGORIES.append(
    {"id": "tablets", "title": "Drawing Tablets", "group": "hardware", "defaults": {"pressureCurve": 1.0, "defaultWidth": 8.0, "defaultColor": "#ffffff"},
     "rows": [{"type": "custom", "id": "tabletDevices"},
              _field("tablets.pressureCurve", "Ink pressure curve", {"type": "float", "min": 0.25, "max": 4.0, "decimals": 2, "unit": ""}),
              _field("tablets.defaultWidth", "Ink brush width", {"type": "float", "min": 0.5, "max": 500.0, "decimals": 1, "unit": "px"}),
              _field("tablets.defaultColor", "Ink brush colour", {"type": "color"})]})
DEVICE_SCHEMA: dict[str, Any] = {**SCHEMA, "categories": [*SCHEMA["categories"], *DEVICE_CATEGORIES]}


class Engine(DeviceEngine):
    def __init__(self) -> None:
        super().__init__()
        self.values = {"memory": {"frameCacheMb": 512}, "displays": {"fullscreenPlayback": "DP-1"}, "storage": {"lowSpaceGb": 200},
                       "cameras": {"onCardInserted": "openMediaBrowser"},
                       "tablets": {"pressureCurve": 1.0, "defaultWidth": 8.0, "defaultColor": "#ffffff"}}

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "prefs.schema" and on_reply:
            self.sent.append((command, params or {}))
            on_reply(copy.deepcopy(DEVICE_SCHEMA), None)
            return len(self.sent)
        return super().execute(command, params, on_reply, on_error)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def test_schema_categories_keep_their_place() -> None:
    sections = {g["id"]: pages for g, pages in arrange(DEVICE_SCHEMA) if g is not None}
    hardware = sections["hardware"]
    assert [c["id"] for c in hardware][:7] == ["hardwareOverview", "accelerators", "displays", "storage", "cameras", "tablets", "midi"]
    assert [c["id"] for c in hardware].count("storage") == 1  # no second Qt-only page beside the schema's
    storage = next(c for c in hardware if c["id"] == "storage")
    assert storage["defaults"] == {"lowSpaceGb": 0} and not storage.get("qtOnly")
    # an engine without the categories still gets the Qt-only pages
    old = {g["id"]: pages for g, pages in arrange(SCHEMA) if g is not None}
    assert next(c for c in old["hardware"] if c["id"] == "storage").get("qtOnly") is True


def test_storage_field_comes_from_the_schema_and_resets(app: Any) -> None:
    d = PreferencesDialog(None, Engine(), "storage", displays=lambda: list(DISPLAYS), mounts=lambda: list(VOLUMES))
    assert d.reset_button.isEnabled()
    assert len([b for b in d.findChildren(QtWidgets.QPushButton) if b.objectName() == "settings.category.storage"]) == 1
    find(d, QtWidgets.QWidget, "settings.storage.page").select("/")
    find(d, QtWidgets.QTabWidget, "settings.storage.page.tabs").setCurrentIndex(2)
    spin = find(d, QtWidgets.QSpinBox, "settings.storage.lowSpaceGb")
    assert spin.value() == 200 and spin.maximum() == 100_000 and spin.specialValueText() == "Auto"
    spin.setValue(300)
    assert d.values["storage"]["lowSpaceGb"] == 300
    d.reset_page()
    assert d.values["storage"] == {"lowSpaceGb": 0}
    find(d, QtWidgets.QWidget, "settings.storage.page").select("/")
    find(d, QtWidgets.QTabWidget, "settings.storage.page.tabs").setCurrentIndex(2)
    assert find(d, QtWidgets.QSpinBox, "settings.storage.lowSpaceGb").text() == "Auto"
    d.close()


def test_displays_reset_to_auto(app: Any) -> None:
    d = PreferencesDialog(None, Engine(), "displays", displays=lambda: list(DISPLAYS), mounts=lambda: list(VOLUMES))
    assert d.reset_button.isEnabled()
    find(d, QtWidgets.QWidget, "settings.displays.page").select("DP-1")
    find(d, QtWidgets.QTabWidget, "settings.displays.page.tabs").setCurrentIndex(2)
    combo = find(d, QtWidgets.QComboBox, "settings.displays.fullscreenPlayback")
    assert combo.currentData() == "DP-1"  # the connected displays, from Qt
    d.reset_page()
    assert d.values["displays"] == {"fullscreenPlayback": "auto"}
    d.close()


def test_card_action_is_the_schema_choice_and_resets(app: Any, tmp_path: Path) -> None:
    vols, roots = make_cards(tmp_path)
    d = PreferencesDialog(None, Engine(), "cameras", displays=list, mounts=lambda: list(vols), video_inputs=list, card_roots=lambda: roots)
    assert d.reset_button.isEnabled()
    find(d, QtWidgets.QWidget, "settings.cameras.page").select("card:" + vols[1].root)
    find(d, QtWidgets.QTabWidget, "settings.cameras.page.tabs").setCurrentIndex(2)
    combo = find(d, QtWidgets.QComboBox, "settings.cameras.onCardInserted")
    assert [combo.itemData(i) for i in range(combo.count())] == ["nothing", "notify", "openMediaBrowser"]
    assert combo.currentData() == "openMediaBrowser"
    combo.setCurrentIndex(0)
    assert d.values["cameras"]["onCardInserted"] == "nothing"
    d.reset_page()
    assert d.values["cameras"] == {"onCardInserted": "notify"}
    d.close()


def test_ink_brush_is_a_settings_tab_of_the_tablets(app: Any) -> None:
    """CFA4-DIGITAL-DRAWING-001 D4b: the three brush fields come from the schema, are set in place and reset."""
    from cfa4_qt.panels.settings_inputs import Tablet

    pens = [Tablet("1001", "Wacom Intuos Pro Pen", "pen", 2, "seat0", frozenset({"pressure"}))]
    d = PreferencesDialog(None, Engine(), "tablets", displays=list, mounts=list, pens=lambda: list(pens))
    assert d.reset_button.isEnabled()  # a schema page now: Reset restores the brush
    find(d, QtWidgets.QWidget, "settings.tablets.page").select("1001")
    find(d, QtWidgets.QTabWidget, "settings.tablets.page.tabs").setCurrentIndex(2)
    curve = find(d, QtWidgets.QDoubleSpinBox, "settings.tablets.pressureCurve")
    assert curve.value() == 1.0 and (curve.minimum(), curve.maximum()) == (0.25, 4.0)
    curve.setValue(2.0)
    assert d.values["tablets"]["pressureCurve"] == 2.0
    width = find(d, QtWidgets.QDoubleSpinBox, "settings.tablets.defaultWidth")
    width.setValue(14.5)
    assert d.values["tablets"]["defaultWidth"] == 14.5
    assert find(d, QtWidgets.QWidget, "settings.tablets.defaultColor") is not None
    d.reset_page()
    assert d.values["tablets"] == {"pressureCurve": 1.0, "defaultWidth": 8.0, "defaultColor": "#ffffff"}
    d.close()
