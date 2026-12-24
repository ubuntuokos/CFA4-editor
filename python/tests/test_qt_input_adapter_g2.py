"""CFA4-INPUT-ADAPTER-001 G2: Timeline Click Lock (IA-02, IA-03)."""

from __future__ import annotations

from typing import Any

import pytest

pytest.importorskip("PySide6.QtWidgets")

from PySide6 import QtCore, QtWidgets
from PySide6.QtTest import QTest

from cfa4_qt.panels.timeline import CLICK_LOCK_KINDS, LIVE_DRAG_KINDS, Drag, TimelineCanvas

from test_qt_input_adapter_g1 import app, clip_body, clip_edge, make_canvas

__all__ = ["app"]

LEFT = QtCore.Qt.MouseButton.LeftButton
NONE = QtCore.Qt.KeyboardModifier.NoModifier


def lock(canvas: TimelineCanvas, start: QtCore.QPoint) -> None:
    """Press, hold still until the lock timer would fire, release."""
    QTest.mousePress(canvas, LEFT, NONE, start)
    assert canvas._lock_timer.isActive()
    canvas._lock_timer.stop()
    canvas._engage_click_lock()
    QTest.mouseRelease(canvas, LEFT, NONE, start)


def edits(commands: list[tuple[str, dict[str, Any]]]) -> list[str]:
    return [cid for cid, _ in commands if cid != "timeline.select"]


def test_ia02_the_locked_set_is_the_ten_preview_drags() -> None:
    assert CLICK_LOCK_KINDS == {"move", "trim", "roll", "stretch", "remix", "slip", "slide", "caption", "workArea", "laneKey"}
    assert not CLICK_LOCK_KINDS & (LIVE_DRAG_KINDS | {"scrub", "hand", "height", "divider"})


def test_ia02_off_by_default(app: QtWidgets.QApplication) -> None:
    window, canvas, _commands = make_canvas(app)
    assert canvas.click_lock is False
    QTest.mousePress(canvas, LEFT, NONE, clip_body(canvas))
    assert canvas._drag is not None and not canvas._lock_timer.isActive()
    window.close()


@pytest.mark.parametrize("kind", ["move", "trim"])
def test_ia03_locked_drag_commits_once_on_the_next_click(app: QtWidgets.QApplication, kind: str) -> None:
    window, canvas, commands = make_canvas(app)
    canvas.click_lock = True
    start = clip_body(canvas) if kind == "move" else clip_edge(canvas)
    lock(canvas, start)
    assert canvas.click_locked and canvas._drag is not None and canvas._drag.kind == kind
    assert edits(commands) == []
    end = QtCore.QPoint(start.x() + 40, start.y())
    QTest.mouseMove(canvas, end)
    assert canvas._drag is not None and canvas._drag.delta != 0
    assert edits(commands) == []
    canvas.grab()  # the badge paints
    QTest.mousePress(canvas, LEFT, NONE, end)
    QTest.mouseRelease(canvas, LEFT, NONE, end)
    assert edits(commands) == [f"timeline.{kind}"]
    assert canvas._drag is None and not canvas.click_locked
    window.close()


def test_ia03_double_click_event_also_drops(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    canvas.click_lock = True
    start = clip_body(canvas)
    lock(canvas, start)
    end = QtCore.QPoint(start.x() + 40, start.y())
    QTest.mouseMove(canvas, end)
    QTest.mouseDClick(canvas, LEFT, NONE, end)
    assert edits(commands).count("timeline.move") == 1
    assert canvas._drag is None and not canvas.click_locked
    window.close()


@pytest.mark.parametrize("how", ["escape", "sequence"])
def test_ia03_cancel_leaves_nothing_behind(app: QtWidgets.QApplication, how: str) -> None:
    window, canvas, commands = make_canvas(app)
    canvas.click_lock = True
    start = clip_body(canvas)
    lock(canvas, start)
    QTest.mouseMove(canvas, QtCore.QPoint(start.x() + 40, start.y()))
    if how == "escape":
        QTest.keyClick(canvas, QtCore.Qt.Key.Key_Escape)
    else:
        canvas.set_sequence(None)
    assert canvas._drag is None and not canvas.click_locked and not canvas._lock_timer.isActive()
    assert edits(commands) == []
    window.close()


def test_ia02_moving_first_keeps_the_ordinary_drag(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    canvas.click_lock = True
    start = clip_body(canvas)
    end = QtCore.QPoint(start.x() + 40, start.y())
    QTest.mousePress(canvas, LEFT, NONE, start)
    QTest.mouseMove(canvas, end)
    assert not canvas._lock_timer.isActive()
    QTest.mouseRelease(canvas, LEFT, NONE, end)
    assert edits(commands) == ["timeline.move"] and not canvas.click_locked
    window.close()


def test_ia02_excluded_kinds_never_arm(app: QtWidgets.QApplication) -> None:
    window, canvas, _commands = make_canvas(app)
    canvas.click_lock = True
    for kind in (*LIVE_DRAG_KINDS, "scrub", "hand", "height", "divider"):
        canvas._drag = Drag(kind, None, QtCore.QPoint(), 0)
        canvas._arm_click_lock(QtCore.QPoint())
        assert not canvas._lock_timer.isActive(), kind
    canvas._drag = None
    window.close()
