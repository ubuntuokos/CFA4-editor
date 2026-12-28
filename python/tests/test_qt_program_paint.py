"""Painting on the Program monitor (CFA4-IMAGE-INTELLIGENCE-001 K2): what a drag sends."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtGui, QtWidgets  # noqa: E402

from cfa4_qt.panels.paint_row import PaintRow  # noqa: E402
from cfa4_qt.panels.program_overlay import ProgramOverlay  # noqa: E402
from cfa4_qt.panels.program_paint import PaintSettings  # noqa: E402

LEFT = QtCore.Qt.MouseButton.LeftButton
NONE = QtCore.Qt.KeyboardModifier.NoModifier
CTRL = QtCore.Qt.KeyboardModifier.ControlModifier


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class View(QtWidgets.QWidget):
    """A 500 × 250 view showing a 1000 × 500 frame: one view pixel is two frame pixels."""

    def picture_rect(self) -> QtCore.QRectF:
        return QtCore.QRectF(0, 0, 500, 250)


def overlay(app: Any) -> tuple[ProgramOverlay, list[tuple[str, dict[str, Any]]], View]:
    sent: list[tuple[str, dict[str, Any]]] = []
    view = View()
    view.resize(500, 250)
    o = ProgramOverlay(view, None, lambda c, p: sent.append((c, p)))
    o.data = {"frame": [1000, 500],
              "paint": {"clip": 7, "effect": 2, "size": [1000, 500], "toFrame": [1, 0, 0, 1, 0, 0], "strokes": []}}
    return o, sent, view


def event(kind: str, x: float, y: float, mods: Any = NONE) -> QtGui.QMouseEvent:
    types = {"press": QtCore.QEvent.Type.MouseButtonPress, "move": QtCore.QEvent.Type.MouseMove,
             "release": QtCore.QEvent.Type.MouseButtonRelease}
    at = QtCore.QPointF(x, y)
    return QtGui.QMouseEvent(types[kind], at, at, LEFT, LEFT, mods)


def drag(o: ProgramOverlay, start: tuple[float, float], end: tuple[float, float]) -> None:
    assert o.press(event("press", *start))
    assert o.move(event("move", *end))
    assert o.release(event("release", *end))


def test_a_clone_drag_after_ctrl_click_sends_one_stroke_in_source_pixels(app: Any) -> None:
    o, sent, _view = overlay(app)
    assert o.painting.geometry() is not None
    drag(o, (10, 10), (20, 10))
    assert sent == []  # no source picked yet: nothing is painted
    assert o.press(event("press", 100, 50, CTRL))
    assert o.release(event("release", 100, 50, CTRL))
    drag(o, (10, 10), (20, 10))
    drag(o, (50, 50), (60, 50))
    command, first = sent[0]
    assert command == "paint.addStroke"
    assert (first["clip"], first["effect"], first["tool"], first["range"]) == (7, 2, "clone", "clip")
    assert first["points"] == [[20.0, 20.0, 1.0], [40.0, 20.0, 1.0]]
    assert (first["source"], first["anchor"]) == ([200.0, 100.0], [20.0, 20.0])
    assert sent[1][1]["anchor"] == [20.0, 20.0]  # aligned: the offset stays
    o.painting.settings.aligned = False
    drag(o, (50, 50), (60, 50))
    assert sent[2][1]["anchor"] == [100.0, 100.0]


def test_eraser_needs_no_source_and_keys_resize_and_cancel(app: Any) -> None:
    o, sent, _view = overlay(app)
    o.painting.settings.tool = "erase"
    drag(o, (0, 0), (5, 5))
    assert sent[0][1]["tool"] == "erase" and "source" not in sent[0][1]
    key = QtGui.QKeyEvent(QtCore.QEvent.Type.KeyPress, QtCore.Qt.Key.Key_BracketRight, NONE)
    size = o.painting.settings.size
    assert o.claims_key(key) and o.key(key)
    assert o.painting.settings.size > size
    assert o.press(event("press", 5, 5))
    assert o.key(QtGui.QKeyEvent(QtCore.QEvent.Type.KeyPress, QtCore.Qt.Key.Key_Escape, NONE))
    assert o.release(event("release", 5, 5))
    assert len(sent) == 1


def test_the_source_mapping_follows_rotation_scale_and_mirror(app: Any) -> None:
    s = PaintSettings(source=(100.0, 100.0), anchor=(0.0, 0.0), scale=2.0)
    assert s.source_under((10.0, 0.0)) == pytest.approx((105.0, 100.0))
    s.mirror = True
    assert s.source_under((10.0, 0.0)) == pytest.approx((95.0, 100.0))
    s.mirror, s.scale, s.rotation = False, 1.0, 90.0
    assert s.source_under((10.0, 0.0)) == pytest.approx((100.0, 90.0))
    assert PaintSettings().source_under((0.0, 0.0)) is None


def test_painting_draws_without_error(app: Any) -> None:
    o, _sent, view = overlay(app)
    o.painting.settings.pick_source((10.0, 10.0))
    assert o.move(event("move", 100, 100))
    image = QtGui.QImage(view.size(), QtGui.QImage.Format.Format_ARGB32)
    painter = QtGui.QPainter(image)
    o.paint(painter)
    painter.end()


def test_the_row_edits_the_brush_and_the_strokes(app: Any) -> None:
    sent: list[tuple[str, dict[str, Any]]] = []
    host = QtWidgets.QWidget()
    settings = PaintSettings()
    row = PaintRow(host, settings, lambda c, p: sent.append((c, p)), 7, 2, "fx.2")
    tool = row.findChild(QtWidgets.QComboBox, "fx.2.paint.tool")
    hardness = row.findChild(QtWidgets.QDoubleSpinBox, "fx.2.paint.hardness")
    assert tool is not None and hardness is not None
    tool.setCurrentIndex(1)
    hardness.setValue(25.0)
    assert (settings.tool, settings.hardness) == ("erase", 0.25)
    row.set_strokes([{"id": 1, "tool": "clone", "enabled": True}, {"id": 4, "tool": "erase", "enabled": False}])
    assert sent == []  # filling the list sends nothing
    first = row.strokes.item(0)
    assert first is not None
    first.setCheckState(QtCore.Qt.CheckState.Unchecked)
    row.remove.click()
    row.clear.click()
    assert sent == [("paint.setStroke", {"clip": 7, "effect": 2, "id": 1, "enabled": False}),
                    ("paint.removeStroke", {"clip": 7, "effect": 2, "id": 4}),
                    ("paint.clear", {"clip": 7, "effect": 2})]
