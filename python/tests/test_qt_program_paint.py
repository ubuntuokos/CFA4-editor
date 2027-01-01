"""Painting on the Program monitor (CFA4-IMAGE-INTELLIGENCE-001 K2.4/2): the clone map, what a
stroke sends, the pen, and the Effect Controls' stroke list. The engine is a recorder."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtGui, QtWidgets  # noqa: E402

from cfa4_qt.panels.monitor import FrameView  # noqa: E402
from cfa4_qt.panels.paint_controls import PaintControls  # noqa: E402
from cfa4_qt.panels.program_overlay import ProgramOverlay  # noqa: E402
from cfa4_qt.panels.program_paint import BrushSettings, clone_map, stroke_params, symmetry_copies  # noqa: E402

LEFT = QtCore.Qt.MouseButton.LeftButton
NONE = QtCore.Qt.MouseButton.NoButton
CTRL = QtCore.Qt.KeyboardModifier.ControlModifier
NO_MODS = QtCore.Qt.KeyboardModifier.NoModifier


@pytest.fixture(scope="module")
def app() -> QtWidgets.QApplication:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])  # type: ignore[return-value]


def test_the_clone_map_reads_the_source_at_the_anchor() -> None:
    m = clone_map(QtCore.QPointF(100, 50), QtCore.QPointF(10, 20), 1.0, 0.0, False)
    assert m.map(QtCore.QPointF(100, 50)) == QtCore.QPointF(10, 20)
    assert m.map(QtCore.QPointF(105, 52)) == QtCore.QPointF(15, 22)


def test_the_clone_map_undoes_scale_rotation_and_mirror_like_the_renderer() -> None:
    anchor, source = QtCore.QPointF(0, 0), QtCore.QPointF(0, 0)
    # a source shown twice as large is read half as fast
    q = clone_map(anchor, source, 2.0, 0.0, False).map(QtCore.QPointF(10, 0))
    assert [q.x(), q.y()] == pytest.approx([5.0, 0.0])
    # shown rotated 90 degrees clockwise: what is to the right comes from above
    q = clone_map(anchor, source, 1.0, 90.0, False).map(QtCore.QPointF(10, 0))
    assert [q.x(), q.y()] == pytest.approx([0.0, -10.0], abs=1e-9)
    q = clone_map(anchor, source, 1.0, 0.0, True).map(QtCore.QPointF(10, 3))
    assert [q.x(), q.y()] == pytest.approx([-10.0, 3.0])


def test_an_erase_stroke_sends_no_clone_settings() -> None:
    params = stroke_params(BrushSettings(tool="erase", frame_offset=3), 7, 1, [[0, 0, 1, 0]], None, None)
    assert params["tool"] == "erase" and "source" not in params and "frameOffset" not in params


class Monitor:
    playing = False
    playhead = 0

    def stop(self) -> None:
        self.playing = False


class View(QtWidgets.QWidget):
    """A 200 × 100 picture of a 100 × 50 frame: two view pixels per frame pixel."""

    shown: QtGui.QImage | None = None

    def picture_rect(self) -> QtCore.QRectF:
        return QtCore.QRectF(0, 0, 200, 100)


def overlay(app: QtWidgets.QApplication) -> tuple[ProgramOverlay, list[tuple[str, dict[str, Any]]], View]:
    view = View()
    view.resize(200, 100)
    sent: list[tuple[str, dict[str, Any]]] = []
    o = ProgramOverlay(view, None, lambda c, p: sent.append((c, p)))
    o.monitor = Monitor()
    # the clip is shown at half size in the frame: clip pixels 0..200 × 0..100 → frame 0..100 × 0..50
    o.data = {"frame": [100, 50], "clipToFrame": [0.5, 0, 0, 0.5, 0, 0],
              "clips": [{"clip": 7, "quad": [[0, 0], [100, 0], [100, 50], [0, 50]]}]}
    o.start_paint(7, 1)
    return o, sent, view


def mouse(kind: QtCore.QEvent.Type, x: float, y: float, mods: Any = NO_MODS, buttons: Any = LEFT) -> QtGui.QMouseEvent:
    button = NONE if kind == QtCore.QEvent.Type.MouseMove else LEFT
    at = QtCore.QPointF(x, y)
    return QtGui.QMouseEvent(kind, at, at, button, buttons, mods)


def drag(o: ProgramOverlay, start: tuple[float, float], end: tuple[float, float]) -> None:
    assert o.press(mouse(QtCore.QEvent.Type.MouseButtonPress, *start))
    o.move(mouse(QtCore.QEvent.Type.MouseMove, *end))
    o.release(mouse(QtCore.QEvent.Type.MouseButtonRelease, *end, buttons=NONE))


def test_a_clone_stroke_needs_a_source(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay(app)
    said: list[str] = []
    o.paint_message.connect(said.append)
    drag(o, (20, 20), (40, 20))
    assert not sent and said


def test_a_drag_sends_one_stroke_in_clip_pixels(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay(app)
    o.press(mouse(QtCore.QEvent.Type.MouseButtonPress, 100, 50, CTRL))
    assert not sent and o.brush.source == QtCore.QPointF(100, 50)  # view 100 → frame 50 → clip 100
    drag(o, (20, 20), (40, 20))
    ((command, params),) = sent
    assert command == "paint.addStroke"
    assert (params["clip"], params["effect"], params["tool"]) == (7, 1, "clone")
    assert [p[:2] for p in params["points"]][0] == [20.0, 20.0]
    assert [p[:2] for p in params["points"]][-1] == [40.0, 20.0]
    assert params["source"] == [100.0, 50.0]
    assert params["anchor"] == [20.0, 20.0]


def test_aligned_strokes_keep_their_anchor_and_fixed_ones_have_none(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay(app)
    o.brush.set_source(QtCore.QPointF(5, 5))
    drag(o, (20, 20), (30, 20))
    drag(o, (60, 40), (70, 40))
    assert sent[1][1]["anchor"] == sent[0][1]["anchor"]
    o.brush.settings.aligned = False
    drag(o, (60, 40), (70, 40))
    assert "anchor" not in sent[2][1]
    # a new source starts a new alignment
    o.brush.settings.aligned = True
    o.brush.set_source(QtCore.QPointF(9, 9))
    drag(o, (80, 60), (90, 60))
    assert sent[3][1]["anchor"] == [80.0, 60.0]


def test_a_stroke_on_a_clip_not_under_the_playhead_is_not_sent(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay(app)
    o.brush.settings.tool = "erase"
    assert o.data is not None
    o.data["clips"] = []
    drag(o, (20, 20), (40, 20))
    assert not sent


def test_escape_drops_the_stroke_then_ends_painting(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay(app)
    o.brush.settings.tool = "erase"
    o.press(mouse(QtCore.QEvent.Type.MouseButtonPress, 20, 20))
    esc = QtGui.QKeyEvent(QtCore.QEvent.Type.KeyPress, QtCore.Qt.Key.Key_Escape, NO_MODS)
    assert o.key(esc) and o.brush.active
    o.release(mouse(QtCore.QEvent.Type.MouseButtonRelease, 40, 20, buttons=NONE))
    assert not sent
    assert o.key(esc) and not o.brush.active


def test_the_source_outside_the_picture_is_flagged(app: QtWidgets.QApplication) -> None:
    o, _sent, _v = overlay(app)
    o.brush.set_source(QtCore.QPointF(199, 99))
    o.brush.hover = QtCore.QPointF(10, 10)
    assert not o.brush.source_outside()
    o.brush.set_source(QtCore.QPointF(500, 99))
    assert o.brush.source_outside()


def test_the_overlay_draws_the_brush_and_preview(app: QtWidgets.QApplication) -> None:
    o, _sent, view = overlay(app)
    image = QtGui.QImage(100, 50, QtGui.QImage.Format.Format_RGBA8888)
    image.fill(QtGui.QColor("red"))
    view.shown = image
    o.brush.set_source(QtCore.QPointF(100, 50))
    o.brush.hover = QtCore.QPointF(50, 50)
    target = QtGui.QImage(200, 100, QtGui.QImage.Format.Format_ARGB32)
    target.fill(QtGui.QColor("black"))
    p = QtGui.QPainter(target)
    o.paint(p)
    p.end()
    # inside the brush the source shows half transparent; far from it nothing is drawn
    assert target.pixelColor(52, 52).red() > 60
    assert target.pixelColor(150, 20).red() == 0


def test_the_pen_sends_its_pressure_and_its_eraser_erases(app: QtWidgets.QApplication) -> None:
    mv = FrameView("program")
    mv.resize(200, 100)
    sent: list[tuple[str, dict[str, Any]]] = []
    o = ProgramOverlay(mv, None, lambda c, p: sent.append((c, p)))
    o.monitor = Monitor()
    mv.overlay = o
    mv.picture_rect = lambda: QtCore.QRectF(0, 0, 200, 100)  # type: ignore[method-assign]
    o.data = {"frame": [200, 100], "clipToFrame": [1, 0, 0, 1, 0, 0],
              "clips": [{"clip": 7, "quad": [[0, 0], [200, 0], [200, 100], [0, 100]]}]}
    o.start_paint(7, 0)
    device = QtGui.QPointingDevice(
        "pen", 1, QtGui.QInputDevice.DeviceType.Stylus, QtGui.QPointingDevice.PointerType.Eraser,
        QtGui.QInputDevice.Capability.Position | QtGui.QInputDevice.Capability.Pressure, 1, 3,
    )

    def pen(kind: QtCore.QEvent.Type, x: float, pressure: float) -> QtGui.QTabletEvent:
        at = QtCore.QPointF(x, 10)
        return QtGui.QTabletEvent(kind, device, at, at, pressure, 0.0, 0.0, 0.0, 0.0, 0.0, NO_MODS, LEFT, LEFT)

    for event in (pen(QtCore.QEvent.Type.TabletPress, 10, 0.25), pen(QtCore.QEvent.Type.TabletMove, 30, 0.75),
                  pen(QtCore.QEvent.Type.TabletRelease, 30, 0.75)):
        QtWidgets.QApplication.sendEvent(mv, event)
        assert event.isAccepted()
    ((_command, params),) = sent
    assert params["tool"] == "erase"
    assert [p[2] for p in params["points"]][:2] == [pytest.approx(0.25), pytest.approx(0.75)]


def test_the_stroke_list_skips_junk_and_toggles_strokes(app: QtWidgets.QApplication) -> None:
    sent: list[tuple[str, dict[str, Any]]] = []
    parent = QtWidgets.QWidget()
    w = PaintControls(parent, 7, 1, "effectControls.1", lambda: None, lambda c, p: sent.append((c, p)))
    w.set_strokes([{"id": 1, "tool": "clone", "enabled": True}, "junk", {"tool": "erase"}, {"id": 2, "tool": "erase", "enabled": False}])
    assert w.strokes.count() == 2
    item = w.strokes.item(0)
    assert item is not None
    item.setCheckState(QtCore.Qt.CheckState.Unchecked)
    assert sent[-1] == ("paint.setStroke", {"clip": 7, "effect": 1, "id": 1, "enabled": False})
    w.strokes.setCurrentRow(1)
    w.delete.click()
    assert sent[-1] == ("paint.removeStroke", {"clip": 7, "effect": 1, "id": 2})


def test_shift_drag_sends_a_straight_line_with_the_brush_shape(app: QtWidgets.QApplication) -> None:
    o, sent, _v = overlay(app)
    s = o.brush.settings
    s.tool, s.smoothing, s.taper_in, s.taper_out, s.pressure_curve = "erase", 0.5, 8.0, 4.0, 2.0
    shift = QtCore.Qt.KeyboardModifier.ShiftModifier
    assert o.press(mouse(QtCore.QEvent.Type.MouseButtonPress, 20, 20, shift))
    for x, y in ((40, 60), (60, 10), (80, 40)):
        o.move(mouse(QtCore.QEvent.Type.MouseMove, x, y))
    o.release(mouse(QtCore.QEvent.Type.MouseButtonRelease, 100, 20, buttons=NONE))
    ((_command, params),) = sent
    assert [p[:2] for p in params["points"]] == [[20.0, 20.0], [100.0, 20.0]]
    assert (params["smoothing"], params["taperIn"], params["taperOut"], params["pressureCurve"]) == (0.5, 8.0, 4.0, 2.0)
    assert "symmetry" not in params


def test_symmetry_is_sent_around_the_chosen_centre_and_drawn(app: QtWidgets.QApplication) -> None:
    o, sent, view = overlay(app)
    s = o.brush.settings
    s.tool, s.symmetry, s.copies, s.center_x, s.center_y = "erase", "radial", 5, 25.0, 50.0
    drag(o, (20, 20), (40, 20))
    params = sent[0][1]
    # the picture is 200 × 100 clip pixels (the quad is twice clipToFrame's inverse)
    assert (params["symmetry"], params["center"], params["copies"]) == ("radial", [50.0, 50.0], 5)
    s.symmetry = "horizontal"
    drag(o, (20, 20), (40, 20))
    assert sent[1][1]["symmetry"] == "horizontal" and "copies" not in sent[1][1]
    image = QtGui.QImage(200, 100, QtGui.QImage.Format.Format_ARGB32)
    painter = QtGui.QPainter(image)
    for mode in ("radial", "horizontal", "vertical"):
        s.symmetry = mode
        o.brush.press(mouse(QtCore.QEvent.Type.MouseButtonPress, 20, 20))
        o.brush.paint(painter)
        o.brush.tracker.cancel()
    painter.end()


def test_the_symmetry_copies_match_the_renderer() -> None:
    center = QtCore.QPointF(32, 16)
    mirrored = symmetry_copies("horizontal", 6, center)[1].map(QtCore.QPointF(10, 8))
    assert (mirrored.x(), mirrored.y()) == pytest.approx((54.0, 8.0))
    turned = symmetry_copies("radial", 4, center)[1].map(QtCore.QPointF(42, 16))
    assert (turned.x(), turned.y()) == pytest.approx((32.0, 26.0))  # clockwise on screen
    assert len(symmetry_copies("radial", 4, center)) == 4 and len(symmetry_copies("none", 4, center)) == 1


def test_a_healing_stroke_sends_its_source_like_a_clone() -> None:
    params = stroke_params(BrushSettings(tool="heal"), 7, 1, [[5, 5, 1, 0]], QtCore.QPointF(1, 2), None)
    assert params["tool"] == "heal" and params["source"] == [1.0, 2.0]


class Jobs:
    """The engine of "Track and Follow": every plane job finishes at once."""

    running = True

    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []

    def execute(self, command: str, params: dict[str, Any], on_reply: Any, on_error: Any) -> None:
        self.calls.append((command, params))
        if command == "tracking.plane":
            if params["direction"] == "backward":
                on_error("already at the clip's first frame")
            else:
                on_reply({"job": 4})
        elif command == "jobs.list":
            on_reply([{"id": 4, "finished": True, "result": {}}])


def test_track_and_follow_tracks_around_the_stroke_and_names_untracked_frames(app: QtWidgets.QApplication) -> None:
    engine, sent = Jobs(), list[tuple[str, dict[str, Any]]]()
    parent = QtWidgets.QWidget()
    row = PaintControls(parent, 7, 0, "effectControls.0", lambda: None,
                        lambda c, p: sent.append((c, p)), lambda: engine)
    stroke = {"id": 3, "tool": "heal", "brush": {"size": 20.0}, "bounds": [100, 100, 110, 100], "follow": None}
    row.set_strokes([stroke])
    assert not row.follow.track.isEnabled(), "nothing is picked"
    row.strokes.setCurrentRow(0)
    row.follow.track.click()
    row.follow.poll()
    assert engine.calls[0][1]["corners"] == [[60.0, 60.0], [150.0, 60.0], [150.0, 140.0], [60.0, 140.0]]
    assert sent == [("paint.follow", {"clip": 7, "effect": 0, "ids": [3], "plane": [4]})]

    row.follow.set_tracks([{"id": 1, "keys": 5, "missing": [[3, 7], [12, 12]]}])
    row.set_strokes([{**stroke, "follow": 1}])
    assert "3–7, 12" in row.follow.status.text()
    row.follow.offsets[0].setValue(2.0)
    row.follow.move_button.click()
    assert sent[-1] == ("paint.setTrackKey", {"clip": 7, "effect": 0, "track": 1, "offset": [2.0, 0.0]})
    row.follow.unfollow.click()
    assert sent[-1] == ("paint.unfollow", {"clip": 7, "effect": 0, "ids": [3]})
