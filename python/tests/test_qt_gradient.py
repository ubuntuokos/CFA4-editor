"""The multi-stop gradient editor (CFA4-BUI-ADAPTATION-001 C2)."""

from __future__ import annotations

from typing import Any

from PySide6.QtCore import QEvent, QPoint, QPointF, Qt
from PySide6.QtGui import QColor, QMouseEvent
from PySide6.QtTest import QTest
from PySide6.QtWidgets import QApplication

from cfa4_qt.interaction.gradient import STOPS_MAX, GradientEditor, colour_at, stops_of

RAMP = [[0.0, 0.0, 0.0, 0.0, 1.0], [1.0, 1.0, 1.0, 1.0, 1.0]]


def app() -> QApplication:
    existing = QApplication.instance()
    return existing if isinstance(existing, QApplication) else QApplication([])


def editor() -> tuple[GradientEditor, list[tuple[list[list[float]], str, bool]], list[str]]:
    app()
    widget = GradientEditor()
    widget.resize(312, 80)
    widget.bar.resize(312, 34)  # a 300 px ramp, 6 px margins
    widget.set_stops(RAMP)
    changes: list[tuple[list[list[float]], str, bool]] = []
    cancelled: list[str] = []
    widget.changed.connect(lambda s, k, f: changes.append((s, k, f)))
    widget.cancelled.connect(cancelled.append)
    return widget, changes, cancelled


def test_stops_from_a_value_are_sorted_and_checked() -> None:
    assert stops_of([RAMP[1], RAMP[0]]) == RAMP
    for bad in (None, "x", [], [RAMP[0]], [[0.0, 0.0], [1.0, 1.0]], [[0, 0, 0, 0, 2], RAMP[1]]):
        assert stops_of(bad) == []
    assert colour_at(RAMP, 0.25) == [0.25, 0.25, 0.25, 1.0]


def test_click_adds_and_drag_is_one_gesture_that_escape_takes_back() -> None:
    widget, changes, cancelled = editor()
    bar = widget.bar
    QTest.mousePress(bar, Qt.MouseButton.LeftButton, pos=QPoint(156, 10))
    assert [s[0] for s in bar.stops] == [0.0, 0.5, 1.0] and changes[-1][2]
    key = changes[-1][1]
    move = QMouseEvent(QEvent.Type.MouseMove, QPointF(231, 10), QPointF(231, 10), Qt.MouseButton.NoButton, Qt.MouseButton.LeftButton, Qt.KeyboardModifier.NoModifier)
    QApplication.sendEvent(bar, move)
    assert bar.stops[1][0] == 0.75 and changes[-1][1:] == (key, False)
    QTest.keyClick(bar, Qt.Key.Key_Escape)
    assert bar.stops == RAMP and cancelled == [key]


def test_keys_position_field_add_and_remove() -> None:
    widget, changes, _ = editor()
    bar = widget.bar
    QTest.keyClick(bar, Qt.Key.Key_Right)
    assert bar.stops[0][0] == 0.01
    widget.position.setValue(40.0)
    assert bar.stops[0][0] == 0.4
    widget.add_button.click()
    assert len(bar.stops) == 3 and bar.stops[bar.current][0] == 0.7
    QTest.keyClick(bar, Qt.Key.Key_Delete)
    assert len(bar.stops) == 2 and not widget.remove_button.isEnabled()
    seen = len(changes)
    QTest.keyClick(bar, Qt.Key.Key_Delete)
    assert len(bar.stops) == 2 and len(changes) == seen
    for _ in range(STOPS_MAX + 3):
        widget.add_button.click()
    assert len(bar.stops) == STOPS_MAX and not widget.add_button.isEnabled()


def test_the_stop_colour_comes_from_the_picker(monkeypatch: Any) -> None:
    from cfa4_qt.interaction import gradient

    widget, changes, _ = editor()
    monkeypatch.setattr(gradient, "get_color", lambda *a, **k: QColor(255, 0, 0, 255))
    widget.colour.click()
    assert changes[-1][0][0] == [0.0, 1.0, 0.0, 0.0, 1.0]
