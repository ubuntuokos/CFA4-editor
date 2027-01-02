"""CFA4-DIGITAL-DRAWING-001 D4/D5 (Qt side): the Ink tool turns one pen stroke into one
``graphics.addInkStroke`` command, with the pen's numbers as reported."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6.QtWidgets")

from PySide6.QtCore import QEvent, QPointF, Qt
from PySide6.QtGui import QMouseEvent, QTransform
from PySide6.QtWidgets import QApplication, QWidget

from cfa4_qt.panels.program_ink import InkBrush, InkTool, stroke_params
from cfa4_qt.tablet_input import TabletSample


@pytest.fixture(scope="module")
def app() -> QApplication:
    return QApplication.instance() or QApplication([])  # type: ignore[return-value]


def sample(x: float, y: float, pressure: float | None = None, t: int = 0, eraser: bool = False) -> TabletSample:
    return TabletSample(x, y, pressure, None, None, None, eraser, "tablet" if pressure is not None else "mouse", t)


class Signal:
    def __init__(self) -> None:
        self.sent: list[str] = []

    def emit(self, text: str) -> None:
        self.sent.append(text)


class Graphics:
    def __init__(self, clip: Any, m: QTransform) -> None:
        self.clip, self.m = clip, m

    def canvas_target(self) -> tuple[Any, QTransform] | None:
        return (self.clip, self.m)


class Overlay:
    def __init__(self, view: QWidget, clip: Any = 7, m: QTransform | None = None) -> None:
        self.view = view
        self.graphics = Graphics(clip, m or QTransform())
        self.paint_message = Signal()
        self.monitor = type("M", (), {"playing": False})()
        self.commands: list[tuple[str, dict[str, Any]]] = []

    def send(self, cmd: str, params: dict[str, Any]) -> None:
        self.commands.append((cmd, params))


def mouse(kind: QEvent.Type, x: float, y: float) -> QMouseEvent:
    btn = Qt.MouseButton.LeftButton if kind != QEvent.Type.MouseMove else Qt.MouseButton.NoButton
    return QMouseEvent(kind, QPointF(x, y), QPointF(x, y), Qt.MouseButton.LeftButton, btn, Qt.KeyboardModifier.NoModifier)


def test_the_parameters_map_the_points_and_keep_only_what_the_pen_reported() -> None:
    to_canvas = QTransform.fromScale(2.0, 2.0)
    s = [sample(10, 20, 0.25, t=1000), sample(30, 40, 1.0, t=1100)]
    p = stroke_params(InkBrush(width=6.0, color="#ff8800", opacity=0.5, gamma=2.0), 7, s, to_canvas, False)
    st = p["stroke"]
    assert p["clip"] == 7 and st["brush"] == "pen" and st["color"] == "#ff8800"
    assert (st["width"], st["opacity"]) == (6.0, 0.5)
    assert [(q["x"], q["y"]) for q in st["points"]] == [(20.0, 40.0), (60.0, 80.0)]
    assert st["points"][0]["pressure"] == pytest.approx(0.0625) and st["points"][1]["pressure"] == 1.0
    assert st["start"] == 1000 * 254_016_000_000 // 1000
    # a mouse sample carries no pressure at all, and a tilt the device did not report is not invented
    m = stroke_params(InkBrush(), None, [sample(1, 2)], QTransform(), True)
    assert "clip" not in m and m["stroke"]["brush"] == "eraser"
    assert "pressure" not in m["stroke"]["points"][0] and "tilt" not in m["stroke"]["points"][0]


def test_hostile_brush_numbers_are_clamped() -> None:
    st = stroke_params(InkBrush(width=1e30, opacity=9.0, gamma=-5.0), 1, [sample(0, 0, 0.5)], QTransform(), False)["stroke"]
    assert st["width"] == 10_000.0 and st["opacity"] == 1.0
    assert 0.0 <= st["points"][0]["pressure"] <= 1.0


def test_one_mouse_drag_is_one_command(app: QApplication) -> None:
    ov = Overlay(QWidget())
    tool = InkTool(ov)  # type: ignore[arg-type]
    tool.start()
    assert tool.press(mouse(QEvent.Type.MouseButtonPress, 10, 10))
    tool.move(mouse(QEvent.Type.MouseMove, 20, 15))
    tool.move(mouse(QEvent.Type.MouseMove, 40, 15))
    tool.release(mouse(QEvent.Type.MouseButtonRelease, 50, 20))
    assert [c for c, _ in ov.commands] == ["graphics.addInkStroke"]
    pts = ov.commands[0][1]["stroke"]["points"]
    assert len(pts) >= 3 and (pts[0]["x"], pts[0]["y"]) == (10.0, 10.0) and all("pressure" not in q for q in pts)
    tool.stop()
    assert not tool.active


def test_without_a_graphic_clip_nothing_is_sent_and_the_user_is_told(app: QApplication) -> None:
    ov = Overlay(QWidget(), clip=None)
    tool = InkTool(ov)  # type: ignore[arg-type]
    tool.start()
    tool.press(mouse(QEvent.Type.MouseButtonPress, 5, 5))
    tool.release(mouse(QEvent.Type.MouseButtonRelease, 9, 9))
    assert ov.commands == [] and len(ov.paint_message.sent) == 1


def test_an_inactive_tool_takes_no_pen_events(app: QApplication) -> None:
    tool = InkTool(Overlay(QWidget()))  # type: ignore[arg-type]
    assert not tool.active and tool.tablet(None) is False  # type: ignore[arg-type]
