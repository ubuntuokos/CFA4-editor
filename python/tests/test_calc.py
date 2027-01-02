"""egui's calc.rs tests, for the Qt GUI's typed number fields."""

from __future__ import annotations

import math

import pytest
from cfa4_qt.calc import evaluate


def test_calculations() -> None:
    assert evaluate("100*2", 0) == 200
    assert evaluate("1920/3", 0) == 640
    assert evaluate("(50+10)*1.5", 0) == 90
    assert evaluate("2+3*4", 0) == 14, "* before +"
    assert evaluate("10-2-3", 0) == 5, "left to right"
    assert evaluate("-(4+1)", 0) == -5
    assert evaluate(" .5 + 1. ", 0) == 1.5
    assert evaluate("6×7", 0) == 42
    assert evaluate("9÷3", 0) == 3
    assert evaluate("42", 0) == 42


def test_units_are_ignored() -> None:
    assert evaluate("50%*2", 0) == 100
    assert evaluate("90°/2", 0) == 45
    assert evaluate("1920 px / 2", 0) == 960
    assert evaluate("-6 dB", 0) == -6


def test_a_leading_times_or_divide_applies_to_the_current_value() -> None:
    assert evaluate("*2", 150) == 300
    assert evaluate("/3", 300) == 100
    assert evaluate("/2+1", 10) == 6
    assert evaluate("-10", 50) == -10, "a leading minus is a sign"
    assert evaluate("+10", 50) == 10, "a leading plus is a sign"
    assert evaluate("200/3", 200) == pytest.approx(200 / 3)


@pytest.mark.parametrize("bad", ["", "   ", "abc", "2*", "*", "(1+2", "1+2)", "1..2", "1/0", "0/0", "2**3", "1,5", "()", "1e3", "10x20"])
def test_bad_input_gives_nothing(bad: str) -> None:
    assert evaluate(bad, 7) is None


def test_limits() -> None:
    assert evaluate("*2", math.nan) is None
    assert evaluate("9" * 400, 0) is None, "too long"
    assert evaluate("(" * 100 + "1" + ")" * 100, 0) is None, "too deep"
    assert evaluate("-" * 100 + "1", 0) is None, "too many signs"


def test_numbers_separated_by_spaces_or_a_unit_are_not_merged() -> None:
    for bad in ["10 x 20", "1 e 3", "1920 1080", "10px 20", "50% 2", "1 .5"]:
        assert evaluate(bad, 0) is None, bad
    assert evaluate("100 * 2", 0) == 200
    assert evaluate("10px", 0) == 10
    assert evaluate("10 px * 2", 0) == 20
    assert evaluate("*2", 5) == 10


def test_hot_number_takes_a_calculation() -> None:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets")
    QtTest = pytest.importorskip("PySide6.QtTest")
    from cfa4_qt.hot_number import HotSpin
    from PySide6.QtCore import Qt

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    spin = HotSpin(None, 0, 1000, 1, 1.0, " %")
    spin.set_value(150)
    got: list[tuple[float, bool]] = []
    spin.edited.connect(lambda v, b: got.append((v, b)))
    spin.show()
    line = spin.lineEdit()
    QtTest.QTest.mouseClick(line, Qt.MouseButton.LeftButton)
    app.processEvents()
    line.selectAll()
    QtTest.QTest.keyClicks(line, "*2")
    QtTest.QTest.keyClick(line, Qt.Key.Key_Return)
    assert got == [(300.0, True)], got
    line.selectAll()
    QtTest.QTest.keyClicks(line, "(50+10)*1.5 %")
    QtTest.QTest.keyClick(line, Qt.Key.Key_Return)
    assert got[-1] == (90.0, True)
    spin.close()


def test_hot_number_drag_modifiers_cancel_and_menu() -> None:
    """CFA4-BUI-ADAPTATION-001 N2: Shift is fine, Ctrl snaps, Esc takes the drag back."""
    QtWidgets = pytest.importorskip("PySide6.QtWidgets")
    QtTest = pytest.importorskip("PySide6.QtTest")
    from cfa4_qt.hot_number import HotSpin, nice_step
    from PySide6.QtCore import QEvent, QPointF, Qt
    from PySide6.QtGui import QMouseEvent

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    assert [nice_step(v) for v in (0.0, 0.3, 0.7425, 1.0, 3.0)] == [1.0, 0.5, 1.0, 1.0, 5.0]
    spin = HotSpin(None, -1000, 1000, 2, 0.5)
    spin.setObjectName("t")
    spin.set_value(10.0)
    got: list[tuple[float, bool, str | bool]] = []
    cancelled: list[str] = []
    spin.edited.connect(lambda v, b: got.append((v, b, spin.merge)))
    spin.cancelled.connect(cancelled.append)
    spin.show()
    line = spin.lineEdit()

    def mouse(kind: QEvent.Type, x: float, mods: Qt.KeyboardModifier = Qt.KeyboardModifier.NoModifier) -> None:
        left = Qt.MouseButton.LeftButton
        buttons = Qt.MouseButton.NoButton if kind == QEvent.Type.MouseButtonRelease else left
        app.sendEvent(line, QMouseEvent(kind, QPointF(x, 5), QPointF(x, 5), left, buttons, mods))

    mouse(QEvent.Type.MouseButtonPress, 0)
    mouse(QEvent.Type.MouseMove, 20)
    mouse(QEvent.Type.MouseMove, 20, Qt.KeyboardModifier.ShiftModifier)
    mouse(QEvent.Type.MouseMove, 7, Qt.KeyboardModifier.ControlModifier)
    assert [(v, b) for v, b, _ in got] == [(20.0, True), (11.0, False), (13.5, False)]
    key = got[0][2]
    assert isinstance(key, str) and key.startswith("scrub:t:") and {m for _, _, m in got} == {key}
    QtTest.QTest.keyClick(spin, Qt.Key.Key_Escape)
    assert cancelled == [key] and spin.value() == 10.0 and not spin.busy and spin.merge is True
    mouse(QEvent.Type.MouseMove, 40)
    mouse(QEvent.Type.MouseButtonRelease, 40)
    assert len(got) == 3, "a cancelled drag stays cancelled"

    from cfa4_qt.i18n import tr  # the menu speaks the language another test may have left set

    spin.set_default(2.5)
    actions = {a.text(): a for a in spin.context_menu().actions()}
    actions[tr("Reset")].trigger()
    assert got[-1] == (2.5, True, True)
    QtWidgets.QApplication.clipboard().setText("3*4")
    {a.text(): a for a in spin.context_menu().actions()}[tr("Paste")].trigger()
    assert spin.value() == 12.0
    spin.paste("nonsense")
    assert spin.value() == 12.0

    # keyboard: Tab focus, arrows step, and a merely focused field still follows the engine
    assert spin.focusPolicy() == Qt.FocusPolicy.TabFocus
    spin.activateWindow()
    spin.setFocus(Qt.FocusReason.TabFocusReason)
    app.processEvents()
    QtTest.QTest.keyClick(spin, Qt.Key.Key_Up)
    assert spin.value() == 12.5
    spin.set_value(7.0)
    assert spin.value() == 7.0 and not spin.busy
    spin.close()
