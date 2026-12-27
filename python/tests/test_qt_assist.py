"""Monitor assist views (CFA4-PROFESSIONAL-COLOR-SUITE-001 C1): the Qt monitors' settings, and
against the real Rust engine (when it is built) the frames they ask for."""

from __future__ import annotations

import os
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtGui = pytest.importorskip("PySide6.QtGui")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.engine import EngineClient, locate_engine
from cfa4_qt.panels import assist
from cfa4_qt.panels.monitor_view import MonitorView

REAL = locate_engine()


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def wait_until(app: Any, predicate: Callable[[], object], timeout_ms: int = 10_000) -> bool:
    timer = QtCore.QElapsedTimer()
    timer.start()
    while not predicate():
        if timer.elapsed() > timeout_ms:
            return False
        app.processEvents(QtCore.QEventLoop.ProcessEventsFlag.AllEvents, 20)
    return True


def test_settings_default_to_off_and_damaged_values_are_the_defaults() -> None:
    off = assist.normalize(None)
    assert not assist.is_active(off)
    assert off["sdr"] == assist.DEFAULT_LEVELS["sdr"] and off["hdr"] == assist.DEFAULT_LEVELS["hdr"]
    bad = assist.normalize(
        {"lut": "/etc/passwd", "zebra": 1, "sdr": {"falseColor": [9, 8, 7, 6, 5, 4, 3, 2], "zebraLow": 1, "zebraHigh": 2}}
    )
    assert bad == off
    for value in (float("nan"), 1e9, -1, True, 10**400):
        assert assist.normalize({"hdr": {**assist.DEFAULT_LEVELS["hdr"], "zebraHigh": value}})["hdr"] == off["hdr"]
    on = assist.normalize({"lut": "lib:lut1", "gamut": True})
    assert assist.is_active(on) and on["lut"] == "lib:lut1"


def test_the_monitor_view_keeps_and_checks_the_assist_views() -> None:
    assert not assist.is_active(MonitorView.from_dict({}).assist)
    view = MonitorView.from_dict({"assist": {"falseColor": True, "lut": 5}})
    assert view.assist["falseColor"] is True and view.assist["lut"] == ""


def test_the_levels_dialog_refuses_unordered_levels(app: Any) -> None:
    got: list[dict[str, Any]] = []
    dialog = assist.LevelsDialog(None, assist.normalize(None), got.append)
    dialog.spins[("sdr", "zebraLow")].setValue(99.0)
    dialog.accept()
    assert not got and not dialog.error.isHidden()
    dialog.spins[("sdr", "zebraLow")].setValue(5.0)
    dialog.accept()
    assert got[0]["sdr"]["zebraLow"] == 5.0


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_draws_the_assist_views_in_the_monitor_only(app: Any, tmp_path: Path) -> None:
    from cfa4_qt.main_window import MainWindow

    assert REAL is not None

    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    win = MainWindow(engine, settings)
    win.resize(1600, 1000)
    win.show()
    engine.start()
    mon = win.monitor
    try:
        assert wait_until(app, lambda: win.sequence is not None and mon.view.image is not None, 60_000)
        wait_until(app, lambda: False, 2_000)  # the window's layout settles the frame size
        assert mon.view.image is not None
        plain = mon.view.image.copy()
        menu = QtWidgets.QMenu(mon)
        assist.build_menu(menu, "program.settings.assist", engine, lambda: mon.mv.assist, lambda a: mon.set_view(assist=a))
        actions = {a.objectName(): a for a in menu.findChildren(QtGui.QAction) if a.objectName()}
        actions["program.settings.assist.falseColor"].trigger()
        assert wait_until(app, lambda: mon.view.assist_info is not None and mon.view.image != plain, 20_000)
        assert mon.view.assist_info is not None
        assert mon.view.assist_info["unit"] == "ire" and len(mon.view.assist_info["legend"]) == 6
        mon.view.grab()  # paints the legend
        # the built-in LUTs are listed once the engine answers
        assert wait_until(app, lambda: any(a.objectName().startswith("program.settings.assist.lut.builtin:") for a in menu.findChildren(QtGui.QAction)))
        # off again: the ordinary frame
        mon.set_view(assist=assist.normalize(None))
        assert wait_until(app, lambda: mon.view.assist_info is None and mon.view.image == plain, 20_000)
    finally:
        engine.stop()
        win.close()
