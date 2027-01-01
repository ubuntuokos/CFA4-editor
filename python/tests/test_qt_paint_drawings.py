"""Frame-by-frame drawing and onion skin controls (CFA4-IMAGE-INTELLIGENCE-001 K4). The engine is
a recorder."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtGui, QtWidgets  # noqa: E402

from cfa4_qt.panels.monitor import FrameView  # noqa: E402
from cfa4_qt.panels.paint_controls import PaintControls  # noqa: E402
from cfa4_qt.panels.paint_drawings import DrawingStrip  # noqa: E402
from cfa4_qt.panels.program_overlay import ProgramOverlay  # noqa: E402
from cfa4_qt.panels.program_paint import BrushSettings, stroke_params  # noqa: E402


@pytest.fixture(scope="module")
def app() -> QtWidgets.QApplication:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])  # type: ignore[return-value]


class Monitor:
    playing = False
    playhead = 0

    def stop(self) -> None:
        pass


def overlay() -> tuple[ProgramOverlay, list[tuple[str, dict[str, Any]]]]:
    sent: list[tuple[str, dict[str, Any]]] = []
    o = ProgramOverlay(FrameView(), None, lambda c, p: sent.append((c, p)))
    o.monitor = Monitor()
    return o, sent


def press(key: QtCore.Qt.Key) -> QtGui.QKeyEvent:
    return QtGui.QKeyEvent(QtCore.QEvent.Type.KeyPress, key, QtCore.Qt.KeyboardModifier.NoModifier)


def test_a_stroke_in_drawing_mode_joins_the_drawing_on_screen() -> None:
    plain = stroke_params(BrushSettings(this_frame=True), 1, 0, [[0, 0, 1, 0]], None, None, "erase")
    assert plain["range"] == "frame" and "hold" not in plain
    drawing = stroke_params(BrushSettings(drawing=True, hold=3, this_frame=True), 1, 0, [[0, 0, 1, 0]], None, None, "erase")
    assert (drawing["range"], drawing["hold"]) == ("drawing", 3)


def test_the_drawing_keys_work_only_while_painting_in_drawing_mode(app: QtWidgets.QApplication) -> None:
    o, sent = overlay()
    comma = press(QtCore.Qt.Key.Key_Comma)
    o.brush.settings.drawing = True
    assert not o.brush.key(comma)  # not painting
    o.brush.start(7, 1)
    assert o.brush.claims_key(comma)
    for key in (QtCore.Qt.Key.Key_Comma, QtCore.Qt.Key.Key_Period, QtCore.Qt.Key.Key_N, QtCore.Qt.Key.Key_O):
        assert o.brush.key(press(key))
    target = {"clip": 7, "effect": 1}
    assert sent == [("paint.previousDrawing", target), ("paint.nextDrawing", target),
                    ("paint.newDrawing", target), ("paint.onionSkin", {})]
    o.brush.settings.drawing = False
    assert not o.brush.claims_key(comma)


def test_the_controls_send_the_commands_and_show_the_onion_skin(app: QtWidgets.QApplication) -> None:
    sent: list[tuple[str, dict[str, Any]]] = []
    o, _ = overlay()
    parent = QtWidgets.QWidget()
    row = PaintControls(parent, 7, 1, "effectControls.0", lambda: o, lambda c, p: sent.append((c, p)))
    d = row.drawings
    assert d.body.isHidden()
    d.mode.setChecked(True)
    assert not d.body.isHidden() and o.brush.settings.drawing
    d.hold.setValue(3)
    d.set_drawings({"clipFrames": 10, "playheadFrame": 2, "current": 0, "drawings": [{"frame": 0, "frames": 3, "time": 0}]})
    d.buttons["holdDrawing"].click()
    d.buttons["newDrawing"].click()
    assert sent == [("paint.holdDrawing", {"clip": 7, "effect": 1, "frames": 3}),
                    ("paint.newDrawing", {"clip": 7, "effect": 1})]
    sent.clear()
    d.set_drawings({"clipFrames": 10, "playheadFrame": 5, "current": None, "drawings": []})
    assert not d.buttons["deleteDrawing"].isEnabled()
    d.set_onion({"enabled": True, "before": 4, "after": 0, "strength": 0.5, "step": "junk", "below": True,
                 "beforeColor": [1, 0, 0], "afterColor": [0, 2, 0]})
    assert d.onion.isChecked() and d.counts["before"].value() == 4 and d.below.isChecked()
    assert sent == []  # showing a setting sends nothing
    d.counts["after"].setValue(3)
    assert sent == [("paint.onionSkin", {"after": 3})]


def test_a_click_on_the_strip_goes_to_that_drawing(app: QtWidgets.QApplication) -> None:
    parent = QtWidgets.QWidget()
    strip = DrawingStrip(parent)
    strip.resize(100, 20)
    picked: list[int] = []
    strip.picked.connect(picked.append)
    strip.set_drawings({"clipFrames": 10, "drawings": [{"frame": 0, "frames": 2, "time": 111},
                                                      {"frame": 5, "frames": 5, "time": 555}, {"frame": "x"}]})
    for x in (75.0, 35.0, 5.0):
        at = QtCore.QPointF(x, 10)
        strip.mousePressEvent(QtGui.QMouseEvent(QtCore.QEvent.Type.MouseButtonPress, at, at, QtCore.Qt.MouseButton.LeftButton,
                                               QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier))
    assert picked == [555, 111]
    strip.grab()
