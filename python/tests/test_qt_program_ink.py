"""Drawing on the Program monitor (CFA4-DIGITAL-DRAWING-001 D4): what a stroke sends, the pen and
its pressure curve, and the Essential Graphics controls. The engine is a recorder."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtGui, QtWidgets  # noqa: E402

from cfa4_qt.panels.program_ink import curved  # noqa: E402
from cfa4_qt.panels.program_overlay import ProgramOverlay  # noqa: E402

LEFT = QtCore.Qt.MouseButton.LeftButton
NONE = QtCore.Qt.MouseButton.NoButton


@pytest.fixture(scope="module")
def app() -> QtWidgets.QApplication:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])  # type: ignore[return-value]


class View(QtWidgets.QWidget):
    """A 200 × 100 picture of a 100 × 50 frame: two view pixels per frame pixel."""

    shown: QtGui.QImage | None = None

    def picture_rect(self) -> QtCore.QRectF:
        return QtCore.QRectF(0, 0, 200, 100)


def overlay(clip: int | None = 7) -> tuple[ProgramOverlay, list[tuple[str, dict[str, Any]]], View]:
    view = View()
    view.resize(200, 100)
    sent: list[tuple[str, dict[str, Any]]] = []
    o = ProgramOverlay(view, None, lambda c, p: sent.append((c, p)))
    o.data = {"frame": [100, 50], "graphics": {"layers": [], "canvasTarget": {"clip": clip, "toFrame": [1, 0, 0, 1, 0, 0]}}}
    o.ink.start()
    return o, sent, view


def mouse(kind: QtCore.QEvent.Type, x: float, y: float) -> QtGui.QMouseEvent:
    moving = kind == QtCore.QEvent.Type.MouseMove
    released = kind == QtCore.QEvent.Type.MouseButtonRelease
    at = QtCore.QPointF(x, y)
    return QtGui.QMouseEvent(kind, at, at, NONE if moving else LEFT, NONE if released else LEFT, QtCore.Qt.KeyboardModifier.NoModifier)


def drag(o: ProgramOverlay) -> None:
    assert o.press(mouse(QtCore.QEvent.Type.MouseButtonPress, 20, 20))
    o.move(mouse(QtCore.QEvent.Type.MouseMove, 40, 20))
    o.release(mouse(QtCore.QEvent.Type.MouseButtonRelease, 60, 30))


def test_a_mouse_drag_sends_one_stroke_in_canvas_pixels_without_pressure(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay()
    drag(o)
    assert len(sent) == 1
    command, params = sent[0]
    assert command == "graphics.ink.addStroke" and params["clip"] == 7
    assert params["points"] == [[10.0, 10.0], [20.0, 10.0], [30.0, 15.0]]


def test_without_a_selected_graphic_no_clip_is_named(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay(clip=None)
    drag(o)
    assert "clip" not in sent[0][1]


def test_escape_stops_drawing_and_a_disarmed_tool_sends_nothing(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay()
    esc = QtGui.QKeyEvent(QtCore.QEvent.Type.KeyPress, QtCore.Qt.Key.Key_Escape, QtCore.Qt.KeyboardModifier.NoModifier)
    assert o.claims_key(esc) and o.key(esc)
    assert not o.ink.active and not sent


def test_the_pressure_curve_is_bounded() -> None:
    assert curved(0.5, 1.0) == 0.5 and curved(0.5, 2.0) == 0.25
    assert curved(2.0, 1.0) == 1.0 and curved(float("nan"), 1.0) == 1.0
    assert curved(0.5, float("nan")) == 0.5 and curved(0.5, 1000.0) == 0.5**4


def test_the_essential_graphics_bar_arms_the_tool(app: QtWidgets.QApplication) -> None:
    from cfa4_qt.panels.essential_graphics import EssentialGraphicsPanel

    o, _sent, _v = overlay()
    o.ink.stop()
    panel = EssentialGraphicsPanel(None)
    panel.attach_ink(o.ink)
    assert panel.ink_bar is not None
    panel.ink_bar.draw.setChecked(True)
    assert o.ink.active
    panel.ink_bar.width_spin.setValue(20.0)
    assert o.ink.settings.width == 20.0
    o.ink.stop()
    assert not panel.ink_bar.draw.isChecked()
