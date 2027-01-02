"""The studio registration point of the Qt GUI (CFA4-CREATIVE-AI-WORKFLOW-001 phase A, ADR 0025).

No engine is started: studios register while the window is built.
"""

from __future__ import annotations

import os
import sys
from collections.abc import Callable, Iterator
from pathlib import Path
from types import SimpleNamespace
from typing import Any, cast

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtGui = pytest.importorskip("PySide6.QtGui")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt import studio_host  # noqa: E402
from cfa4_qt.engine import EngineClient  # noqa: E402
from cfa4_qt.main_window import MainWindow  # noqa: E402

Register = Callable[[studio_host.StudioHost], None]


class Entry:
    def __init__(self, name: str, register: Register) -> None:
        self.name = name
        self.register = register

    def load(self) -> Register:
        return self.register


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


@pytest.fixture
def make_window(app: Any, monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> Iterator[Callable[..., MainWindow]]:
    windows: list[MainWindow] = []

    def make(*studios: Entry) -> MainWindow:
        monkeypatch.setattr(studio_host, "installed_studios", lambda: list(studios))
        ini = str(tmp_path / "s.ini")
        settings = QtCore.QSettings(ini, QtCore.QSettings.Format.IniFormat)
        window = MainWindow(EngineClient(tmp_path / "no-engine"), settings)
        windows.append(window)
        return window

    yield make
    for window in windows:
        window._quit_confirmed = True
        window.close()
        window.deleteLater()


def action(window: MainWindow, name: str) -> Any:
    found = window.findChild(QtGui.QAction, name)
    assert found is not None, name
    return found


def test_a_studio_adds_its_panel_and_menu_items(make_window: Callable[..., MainWindow]) -> None:
    ran: list[str] = []

    def register(host: studio_host.StudioHost) -> None:
        host.add_panel("Test Studio", QtWidgets.QLabel("hello"))
        host.add_menu_action("studio.test.open", "Open Test Studio", lambda: ran.append("open"))
        host.add_menu_action("studio.test.new", "Test Project", lambda: ran.append("new"), new_project=True)

    window = make_window(Entry("test", register))
    assert [s.name for s in window.studios] == ["test"]
    dock = window.docks["Test Studio"]
    assert dock.objectName() == "dock.Test Studio" and dock.isHidden()
    for _ in range(2):  # the menus are rebuilt on language and workspace changes
        window._build_menus()
        QtWidgets.QApplication.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)
        menus = {m.objectName(): m for a in window.menuBar().actions() if isinstance(m := a.menu(), QtWidgets.QMenu)}
        assert dock.toggleViewAction() in menus["menu.Window"].actions()
        tools = next(m for m in menus.values() if any(a.objectName() == "studio.test.open" for a in m.actions()))
        assert [a.objectName() for a in tools.actions()].count("studio.test.open") == 1
    for name in ("studio.test.open", "studio.test.new"):
        action(window, name).trigger()
    assert ran == ["open", "new"]


def test_a_broken_studio_is_removed_and_the_others_load(make_window: Callable[..., MainWindow]) -> None:
    def broken(host: studio_host.StudioHost) -> None:
        host.add_panel("Half Studio", QtWidgets.QLabel())
        host.add_menu_action("studio.half.open", "Half", lambda: None)
        raise RuntimeError("boom")

    def taken(host: studio_host.StudioHost) -> None:
        host.add_panel("Timeline", QtWidgets.QLabel())

    def exits(_host: studio_host.StudioHost) -> None:
        sys.exit(3)

    def good(host: studio_host.StudioHost) -> None:
        host.add_menu_action("studio.good.fail", "Fail", lambda: (_ for _ in ()).throw(ValueError("later")))

    window = make_window(Entry("broken", broken), Entry("exits", exits), Entry("good", good), Entry("taken", taken))
    assert [s.name for s in window.studios] == ["good"]
    assert "Half Studio" not in window.docks
    action(window, "studio.good.fail").trigger()  # an error in a callback is logged
    logged = " | ".join(entry.message for entry in window.events.local)
    for part in ("broken", "boom", "exits", "taken", "Timeline", "later"):
        assert part in logged


def test_without_studios_nothing_changes(make_window: Callable[..., MainWindow]) -> None:
    window = make_window()
    assert window.studios == []


def test_the_studios_folder_of_another_distribution_is_importable(tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> None:
    """ADR 0025: ``cfa4_qt/studios/`` of the studio distribution, found through ``extend_path``."""
    package = tmp_path / "cfa4_qt" / "studios_probe"
    package.mkdir(parents=True)
    (package / "__init__.py").write_text("OK = True\n", encoding="utf-8")
    monkeypatch.syspath_prepend(str(tmp_path))
    import pkgutil

    import cfa4_qt

    monkeypatch.setattr(cfa4_qt, "__path__", pkgutil.extend_path(list(cfa4_qt.__path__), "cfa4_qt"))
    from cfa4_qt import studios_probe  # type: ignore[attr-defined]

    assert studios_probe.OK
    sys.modules.pop("cfa4_qt.studios_probe", None)


def test_a_studio_item_in_an_audio_track_menu(make_window: Callable[..., MainWindow]) -> None:
    got: list[int] = []

    def register(host: studio_host.StudioHost) -> None:
        host.add_audio_track_action("studio.test.track", "Compose", got.append)

    window = make_window(Entry("test", register))
    canvas = window.timeline.canvas
    assert [name for name, _label, _run in canvas.audio_track_actions] == ["studio.test.track"]
    menu = canvas.audio_track_menu(cast(Any, SimpleNamespace(short="A1", track_id=7)))
    action = menu.actions()[0]
    assert (action.objectName(), action.text()) == ("studio.test.track", "Compose")
    action.trigger()
    assert got == [7]
