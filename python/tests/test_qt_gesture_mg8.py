"""Qt6 side of MG8 (CFA4-CONTROL-SURFACE-GESTURE-001, plan ``CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md``).

F1: the HUD shows the engine's error for a binding that needs a keyframe target and found none
([DÖNTÉS 9, t155u]) in the user's language. F2: Sequence ▸ Go to Next / Previous Keyframe, the
engine's ``playhead.nextKeyframe`` / ``playhead.prevKeyframe`` ([DÖNTÉS 7, t155u]), are menu items
without a default key, and the item runs the command. A fake engine stands in for the real one (as in
test_qt_gesture_ac17.py). The engine side is covered by the Rust tests (``gesture_ui::mg8_tests``,
``keyframe_nav_tests``).
"""

from __future__ import annotations

import json
import os
import stat
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtCore, QtGui, QtWidgets
else:
    QtCore = pytest.importorskip("PySide6.QtCore", exc_type=ImportError)
    QtGui = pytest.importorskip("PySide6.QtGui", exc_type=ImportError)
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.engine import EngineClient  # noqa: E402
from cfa4_qt.gesture_hud import HUD_ERRORS, _lines  # noqa: E402
from cfa4_qt.i18n import TR, Translator  # noqa: E402
from cfa4_qt.main_window import MainWindow  # noqa: E402

from test_qt_gui import FAKE_ENGINE, wait_until  # noqa: E402

NO_KEYFRAME = "No keyframe under the pointer"


def test_the_hud_error_is_shown_in_the_users_language() -> None:
    assert NO_KEYFRAME in HUD_ERRORS
    assert _lines({"error": NO_KEYFRAME}) == [NO_KEYFRAME]
    TR.set_language("hu")
    try:
        assert _lines({"error": NO_KEYFRAME}) == ["Nincs kulcskocka a mutató alatt"]
        # a text the catalogue does not know is shown as the engine sent it
        assert _lines({"error": "something else"}) == ["something else"]
    finally:
        TR.set_language("en")
    assert _lines({"error": ""}) == []


# (id, label, menu): as the engine's command.list gives them (crates/engine/src/commands.rs)
NAVIGATION = [
    ("playhead.nextKeyframe", "Go to Next Keyframe", ["Sequence"]),
    ("playhead.prevKeyframe", "Go to Previous Keyframe", ["Sequence"]),
]


def engine_source() -> str:
    rows = [
        {"id": i, "label": label, "menu": menu, "shortcut": None, "shortcuts": [], "params": "{}", "enabled": True}
        for i, label, menu in NAVIGATION
    ]
    items = "".join("    " + json.dumps(row) + ",\n" for row in rows).replace("true", "True").replace("null", "None")
    src = FAKE_ENGINE.lstrip()
    assert "commands = [\n" in src
    src = src.replace("commands = [\n", "commands = [\n" + items, 1)
    old = '        else:\n            send({"id": rid, "ok": False, "error": f"unknown command `{c}`"})'
    assert old in src
    new = """        elif c in ("playhead.nextKeyframe", "playhead.prevKeyframe"):
            open(__import__("os").environ["MG8_LOG"], "a").write(json.dumps([c, cp]) + "\\n")
            send({"id": rid, "ok": True, "result": {"time": 0, "moved": False}})
"""
    return src.replace(old, new + old, 1)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


@pytest.fixture
def win(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Any:
    fake = tmp_path / "fake-cfa4-cli"
    fake.write_text(engine_source(), encoding="utf-8")
    fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
    log = tmp_path / "log.jsonl"
    monkeypatch.setenv("MG8_LOG", str(log))
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(fake)
    window = MainWindow(engine, settings)
    window.resize(1400, 900)
    window.show()
    engine.start()
    window._mg8_log = log  # type: ignore[attr-defined]
    assert wait_until(app, lambda: "playhead.nextKeyframe" in window.registry.actions), "engine answered"
    yield window
    window._quit_confirmed = True
    window.close()
    wait_until(app, lambda: False, 100)
    window.deleteLater()
    QtCore.QCoreApplication.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def test_sequence_menu_has_the_keyframe_navigation_and_it_runs_the_command(app: Any, win: Any) -> None:
    sequence = next(a.menu() for a in win.menuBar().actions() if a.menu() and a.menu().objectName() == "menu.Sequence")
    for cid, label, _menu in NAVIGATION:
        action = next((a for a in sequence.actions() if a.objectName() == f"command.{cid}"), None)
        assert action is not None, [a.objectName() for a in sequence.actions()]
        assert action.text().replace("&", "") == label
        assert action.shortcuts() == [], "no default key ([DÖNTÉS 7, t155u])"
        assert Translator("hu").has(label), "the Hungarian catalogue has the label"
        action.trigger()
    log: Path = win._mg8_log
    assert wait_until(app, lambda: log.exists() and len(log.read_text(encoding="utf-8").splitlines()) == 2)
    ran = [json.loads(line)[0] for line in log.read_text(encoding="utf-8").splitlines()]
    assert ran == ["playhead.nextKeyframe", "playhead.prevKeyframe"]
