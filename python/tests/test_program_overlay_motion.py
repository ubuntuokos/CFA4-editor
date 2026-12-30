"""On-monitor motion path and Corner Pin handles: the geometry, what is painted and what a drag sends."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtGui, QtWidgets  # noqa: E402

from cfa4_qt.panels.program_motion import MERGE, moved_corners, travel_dir  # noqa: E402
from cfa4_qt.panels.program_overlay import ProgramOverlay  # noqa: E402

P = QtCore.QPointF


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def make_overlay(sent: list[Any]) -> tuple[Any, ProgramOverlay]:
    class View(QtWidgets.QWidget):
        def __init__(self) -> None:
            super().__init__()
            self.resize(1000, 500)

        def picture_rect(self) -> QtCore.QRectF:
            return QtCore.QRectF(0, 0, 1000, 500)

    view = View()
    overlay = ProgramOverlay(view, None, lambda c, p: sent.append((c, p)))
    overlay.data = {
        "frame": [1000, 500],
        "cornerPin": {"clip": 7, "effect": 2, "toFrame": [1, 0, 0, 1, 0, 0],
                      "points": [[100, 100], [500, 100], [500, 300], [100, 300]]},
        "motionPaths": [{"clip": 7, "reverse": False, "now": [400, 400],
                         "keys": [{"at": [200, 400], "time": 0, "hold": False},
                                  {"at": [600, 400], "time": 10, "hold": True},
                                  {"at": [900, 450], "time": 20, "hold": False}]}],
    }
    return view, overlay


def event(at: QtCore.QPointF, type_: QtCore.QEvent.Type = QtCore.QEvent.Type.MouseButtonPress) -> QtGui.QMouseEvent:
    return QtGui.QMouseEvent(type_, at, at, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.MouseButton.LeftButton,
                             QtCore.Qt.KeyboardModifier.NoModifier)


def at(overlay: ProgramOverlay, name: str) -> QtCore.QPointF:
    found = overlay.hit(name)
    assert found is not None, name
    return found


def move(overlay: ProgramOverlay, at: QtCore.QPointF) -> None:
    overlay.move(event(at, QtCore.QEvent.Type.MouseMove))


def test_arrows_follow_playback_and_short_legs_have_none() -> None:
    assert travel_dir(P(0, 0), P(100, 0), False) == P(1, 0)
    assert travel_dir(P(0, 0), P(100, 0), True) == P(-1, 0)
    assert travel_dir(P(0, 0), P(10, 0), False) is None


def test_a_corner_or_all_four_move() -> None:
    start = [P(0, 0), P(10, 0), P(10, 10), P(0, 10)]
    assert moved_corners(start, 2, P(5, 5)) == [("lower_right", [15.0, 15.0])]
    assert [name for name, _ in moved_corners(start, None, P(1, 1))] == [
        "upper_left", "upper_right", "lower_right", "lower_left"]
    assert moved_corners(start, 0, P(1e9, 0)) == [("upper_left", [100_000.0, 0.0])]
    assert moved_corners(start, 0, P(float("nan"), 0)) == []


def test_a_corner_drag_sets_only_that_corner_as_one_undo_step(app: Any) -> None:
    sent: list[Any] = []
    _view, overlay = make_overlay(sent)
    assert overlay.press(event(at(overlay, "cornerPin.handle.2")))
    assert overlay.drag is not None and overlay.drag["kind"] == "cornerPin"
    move(overlay, P(520, 310))
    move(overlay, P(540, 320))
    assert [(c, p["param"], p["value"], p["begin"], p["merge"]) for c, p in sent] == [
        ("effects.setParam", "lower_right", [520.0, 310.0], True, MERGE),
        ("effects.setParam", "lower_right", [540.0, 320.0], False, MERGE),
    ]
    assert all(p["clip"] == 7 and p["effect"] == 2 for _c, p in sent)


def test_a_drag_inside_moves_all_four_corners(app: Any) -> None:
    sent: list[Any] = []
    _view, overlay = make_overlay(sent)
    assert overlay.press(event(at(overlay, "cornerPin.box")))
    move(overlay, at(overlay, "cornerPin.box") + P(10, 20))
    assert {p["param"]: p["value"] for _c, p in sent} == {
        "upper_left": [110.0, 120.0], "upper_right": [510.0, 120.0],
        "lower_right": [510.0, 320.0], "lower_left": [110.0, 320.0]}


def test_the_motion_path_is_painted_and_located(app: Any) -> None:
    _view, overlay = make_overlay([])
    assert overlay.hit("motionPath.7.keyframe.1") == P(600, 400)
    assert overlay.hit("motionPath.7.keyframe.3") is None
    image = QtGui.QImage(1000, 500, QtGui.QImage.Format.Format_ARGB32)
    image.fill(0)
    painter = QtGui.QPainter(image)
    overlay.paint(painter)
    painter.end()
    assert image.pixelColor(400, 400).alpha() > 0  # the playhead's dot
    assert overlay.data is not None
    overlay.data["motionPaths"] = []
    overlay.data["cornerPin"] = None
    assert overlay.hit("cornerPin.box") is None


def test_gradient_stops_keep_their_opacity(app: Any) -> None:
    from cfa4_qt.panels.essential_graphics import ColorButton, from_hex, to_hex

    assert from_hex("#ff001080").getRgb() == (255, 0, 16, 128)
    assert to_hex(from_hex("#ff001080"), True) == "#ff001080"
    assert to_hex(from_hex("#ff0010ff"), True) == "#ff0010"
    assert to_hex(from_hex("#ff001080"), False) == "#ff0010"
    button = ColorButton("x", alpha=True)
    button.set_color("#00ff0040")
    assert button.color == "#00ff0040" and "rgba(0, 255, 0, 64)" in button.styleSheet()
