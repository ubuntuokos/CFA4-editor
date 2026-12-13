"""Settings ▸ Controller Devices ▸ All devices / Compatibility (CFA4-HW-CONTROL-SURFACES-001 §6.1,
AC-02, AC-03): the whole catalogue with filters, and a reason for every feature that is not VERIFIED.
Runs when PySide6 is installed (offscreen), with a stub engine."""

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
from cfa4_qt.panels.settings_surfaces import SURFACES_PAGE, parse  # noqa: E402

SCHEMA = {"groups": [{"id": "hardware", "title": "Hardware & Devices"}], "categories": []}
CATALOG = {
    "models": [
        {"id": "ajazz.akp153e", "vendor": "AJAZZ", "name": "AKP153E", "kind": "lcd_keypad", "adapter": "mirabox-family", "family": "mirabox-family",
         "goal": "BEST_EFFORT", "phase": "M2", "status": "EXPERIMENTAL", "connection": ["usb"], "notes": ["Key images are experimental."],
         "features": {"keys.press": {"status": "PARTIAL"}, "keys.image": {"status": "UNTESTED", "reason": "Output commands wait for a report."},
                      "keys.led": {"status": "UNSUPPORTED"}}},
        {"id": "elgato.mk2", "vendor": "Elgato", "name": "Stream Deck MK.2", "kind": "lcd_keypad", "adapter": "elgato", "goal": "FULL", "phase": "M6",
         "status": "PLANNED", "connection": ["usb"], "connectionState": "CONNECTED",
         "features": {"keys.press": {"status": "VERIFIED", "report": "reports/mk2.yaml", "lastTested": "2026-11-14", "firmware": "1.2"}}},
        {"id": "contour.shuttlepro", "vendor": "Contour", "name": "ShuttlePRO v2", "kind": "jog_shuttle", "status": "VERIFIED", "blocked": ""},
        {"id": "bad", "vendor": 5, "name": None, "features": "no", "notes": [1]},
        {"vendor": "no id"},
        "junk",
    ]
}


class StubEngine:
    def __init__(self, catalog: Any = CATALOG, features: list[str] | None = None, error: str = "") -> None:
        self.catalog, self.error = catalog, error
        self.hello: dict[str, Any] = {"features": features} if features is not None else {}
        self.sent: list[str] = []

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.sent.append(method)
        if method == "surface.catalog":
            if self.error and on_error:
                on_error(self.error)
            elif on_reply:
                on_reply(self.catalog, None)
        return len(self.sent)

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "prefs.schema" and on_reply:
            on_reply(SCHEMA, None)
        if command == "prefs.get" and on_reply:
            on_reply({"values": {}}, None)
        return 0


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def page(engine: StubEngine) -> Any:
    d = PreferencesDialog(None, engine, SURFACES_PAGE)
    assert d.page == SURFACES_PAGE
    return d


def column(table: Any, c: int) -> list[str]:
    return [table.item(r, c).text() for r in range(table.rowCount())]


def test_parse_keeps_only_models_with_an_id_and_survives_junk() -> None:
    models = parse(CATALOG)
    assert {m.id for m in models} == {"ajazz.akp153e", "elgato.mk2", "contour.shuttlepro", "bad"}
    assert parse(None) == [] and parse({"models": 3}) == []


def test_the_page_is_in_the_hardware_group_and_asks_for_the_catalogue_once(app: Any) -> None:
    engine = StubEngine()
    d = page(engine)
    assert find(d, QtWidgets.QPushButton, f"settings.category.{SURFACES_PAGE}")
    assert engine.sent.count("surface.catalog") == 1
    d.select_page("general") if any(c.get("id") == "general" for c in d.categories) else None
    d.select_page(SURFACES_PAGE)
    assert engine.sent.count("surface.catalog") == 1
    find(d, QtWidgets.QPushButton, "settings.surfaces.refresh").click()
    assert engine.sent.count("surface.catalog") == 2


def test_all_devices_lists_the_catalogue_with_status_goal_and_connection(app: Any) -> None:
    d = page(StubEngine())
    t = find(d, QtWidgets.QTableWidget, "settings.surfaces.all.table")
    assert t.rowCount() == 4
    names = column(t, 1)
    assert "AKP153E" in names and "Stream Deck MK.2" in names
    row = names.index("AKP153E")
    assert "Experimental" in t.item(row, 4).text() and t.item(row, 4).text().startswith("⚠")  # icon and text, not colour alone
    assert t.item(row, 5).text() == "USB"
    assert t.item(names.index("Stream Deck MK.2"), 5).text() == "Connected"  # the instance state beats the connection kind
    assert t.item(names.index("ShuttlePRO v2"), 3).text() == "—"  # a missing key is a dash
    assert find(d, QtWidgets.QLabel, "settings.surfaces.all.count").text() == "4 of 4 device(s)"


def test_filters_narrow_the_table(app: Any) -> None:
    d = page(StubEngine())
    t = find(d, QtWidgets.QTableWidget, "settings.surfaces.all.table")
    vendor = find(d, QtWidgets.QComboBox, "settings.surfaces.all.vendor")
    vendor.setCurrentIndex(vendor.findData("Elgato"))
    assert column(t, 1) == ["Stream Deck MK.2"]
    vendor.setCurrentIndex(0)
    kind = find(d, QtWidgets.QComboBox, "settings.surfaces.all.kind")
    kind.setCurrentIndex(kind.findData("jog_shuttle"))
    assert column(t, 1) == ["ShuttlePRO v2"]
    kind.setCurrentIndex(0)
    state = find(d, QtWidgets.QComboBox, "settings.surfaces.all.state")
    state.setCurrentIndex(state.findData("PLANNED"))
    assert column(t, 1) == ["Stream Deck MK.2"]
    state.setCurrentIndex(0)
    find(d, QtWidgets.QLineEdit, "settings.surfaces.all.search").setText("akp")
    assert column(t, 1) == ["AKP153E"]
    assert find(d, QtWidgets.QLabel, "settings.surfaces.all.count").text() == "1 of 4 device(s)"


def test_compatibility_gives_a_reason_for_every_feature_that_is_not_verified(app: Any) -> None:  # AC-03
    d = page(StubEngine())
    chooser = find(d, QtWidgets.QComboBox, "settings.surfaces.compat.model")
    chooser.setCurrentIndex(chooser.findData("ajazz.akp153e"))
    t = find(d, QtWidgets.QTableWidget, "settings.surfaces.compat.table")
    assert column(t, 1) == ["image", "led", "press"]
    for r in range(t.rowCount()):
        status, reason = t.item(r, 2).text(), t.item(r, 5).text()
        if "Verified" not in status:
            assert reason != "—", status
    assert column(t, 5)[0] == "Output commands wait for a report."
    assert "Key images are experimental." in find(d, QtWidgets.QLabel, "settings.surfaces.compat.notes").text()
    assert "mirabox-family" in find(d, QtWidgets.QLabel, "settings.surfaces.compat.summary").text()
    chooser.setCurrentIndex(chooser.findData("elgato.mk2"))
    assert column(t, 3) == ["2026-11-14"] and column(t, 4) == ["reports/mk2.yaml"]
    assert "firmware 1.2" in t.item(0, 5).text()


def test_an_engine_without_the_feature_is_not_asked(app: Any) -> None:
    engine = StubEngine(features=["surface"])
    d = page(engine)
    assert "surface.catalog" not in engine.sent
    assert "does not offer" in find(d, QtWidgets.QLabel, "settings.surfaces.status").text()
    assert find(d, QtWidgets.QTableWidget, "settings.surfaces.all.table").rowCount() == 0


def test_an_engine_error_is_shown_and_the_page_stays_usable(app: Any) -> None:
    d = page(StubEngine(error="boom"))
    assert "boom" in find(d, QtWidgets.QLabel, "settings.surfaces.status").text()
    assert find(d, QtWidgets.QTableWidget, "settings.surfaces.all.table").rowCount() == 0
