"""CFA4-DIGITAL-DRAWING-001 D2: the live pen test's logic and its report."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from cfa4_qt.pen_test import MAX_LOG, PenTestState
from cfa4_qt.tablet_input import sample_from_mouse, sample_from_tablet


def pen(x: float, y: float, p: float, t: int) -> Any:
    return sample_from_tablet(x, y, p, 5.0, -3.0, 0.0, caps=("pressure", "tilt"), t_ms=t)


def test_a_pen_stroke_is_measured_and_logged() -> None:
    s = PenTestState()
    s.proximity(True, 1000)
    assert s.press(pen(1, 1, 0.2, 1010))
    assert s.move(pen(2, 2, 0.8, 1020)) and s.pressure == pytest.approx(0.8)
    assert s.release(pen(3, 3, 0.0, 1030), 1030)
    assert s.pressure is None and s.max_pressure == pytest.approx(0.8) and s.tilt_seen
    assert s.log == ["+0 ms pen near", "+10 ms pressed (tablet)", "+30 ms released (3 points)"]
    rep = s.report(["056a:0374 wacom"])
    assert "Pressure: measured, max 0.80" in rep and "Tilt: reported" in rep and "056a:0374 wacom" in rep


def test_a_mouse_never_measures_pressure() -> None:
    s = PenTestState()
    assert s.press(sample_from_mouse(1, 1, 5))
    s.move(sample_from_mouse(2, 2, 6))
    s.release(None, 7)
    assert s.max_pressure is None and not s.tilt_seen and s.mouse_points == 2
    assert "Pressure: not measured" in s.report([])


def test_hostile_and_synthetic_input_is_dropped() -> None:
    s = PenTestState()
    assert not s.press(None) and not s.move(None) and s.dropped == 2
    assert s.press(pen(1, 1, 0.5, 0))
    assert not s.move(sample_from_mouse(9, 9, 1))  # a mouse event inside a tablet stroke is ignored
    assert not s.press(sample_from_mouse(1, 1, 1), synthetic=True)


def test_the_log_is_bounded_and_the_report_holds_no_identifiers() -> None:
    s = PenTestState()
    for i in range(MAX_LOG * 3):
        s.proximity(i % 2 == 0, i)
    assert len(s.log) == MAX_LOG
    rep = s.report(["056a:0374 wacom"])
    assert "serial" not in rep.lower() and "seat" not in rep.lower()


def test_the_widget_copies_the_report(monkeypatch: pytest.MonkeyPatch) -> None:
    from PySide6 import QtWidgets

    from cfa4_qt.pen_test import PenTestWidget

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    w = PenTestWidget(None, ["056a:0374 wacom"])
    w.copy.click()
    from PySide6.QtGui import QGuiApplication

    assert app is not None and QGuiApplication.clipboard().text().startswith("CFA4 pen test report")
    w.state.press(pen(5, 5, 0.5, 0))
    w.state.move(pen(9, 9, 0.5, 1))
    w._refresh()
    assert w.bar.value() == 50
    w.grab()  # paints the stroke without crashing
