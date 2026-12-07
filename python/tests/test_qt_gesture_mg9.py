"""Qt6 side of MG9 (CFA4-CONTROL-SURFACE-GESTURE-001, plan ``CFA4-CONTROL-SURFACE-GESTURE-001-MG9-TERV.md``).

F1: the HUD shows the engine's two new errors ("Nothing to jump to under the pointer", "No effect
under the pointer", [DÖNTÉS 11, t159u]) in the user's language.

F2: on the Timeline a stroke started over a caption block sends a ``caption`` target and one over a
transition's band a ``transition`` target ([DÖNTÉS 3, t159u]). The order is the panel's own: the
caption rows are their own area; on a track a track key, then a clip's Volume key, then a transition,
then the clip ([DÖNTÉS 10, t159u]); the clip's name strip stays the clip. A title and an audio clip
stay ``timelineClip`` targets ([DÖNTÉS 2, t159u]). Only ids go to the engine, which finds the times
(GDR-24; ``gesture_ui::mg9_tests``). The left button stays with the panel.
"""

from __future__ import annotations

import os
from pathlib import Path
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtCore, QtGui, QtWidgets
else:
    QtCore = pytest.importorskip("PySide6.QtCore", exc_type=ImportError)
    QtGui = pytest.importorskip("PySide6.QtGui", exc_type=ImportError)
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.engine import EngineClient  # noqa: E402
from cfa4_qt.gesture_hud import HUD_ERRORS, GestureLayer, _lines, target_at  # noqa: E402
from cfa4_qt.i18n import TR, Translator  # noqa: E402
from cfa4_qt.main_window import MainWindow  # noqa: E402

from test_qt_gui import REAL, wait_until  # noqa: E402

NOTHING_TO_JUMP = "Nothing to jump to under the pointer"
NO_EFFECT = "No effect under the pointer"

PRESS = QtCore.QEvent.Type.MouseButtonPress
RELEASE = QtCore.QEvent.Type.MouseButtonRelease
LEFT = QtCore.Qt.MouseButton.LeftButton
SIDE = QtCore.Qt.MouseButton.BackButton
NONE = QtCore.Qt.MouseButton.NoButton


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def test_the_new_hud_errors_are_shown_in_the_users_language() -> None:
    assert NOTHING_TO_JUMP in HUD_ERRORS and NO_EFFECT in HUD_ERRORS
    assert _lines({"error": NOTHING_TO_JUMP}) == [NOTHING_TO_JUMP]
    TR.set_language("hu")
    try:
        assert _lines({"error": NOTHING_TO_JUMP}) == ["Nincs hova ugrani a mutató alatt"]
        assert _lines({"error": NO_EFFECT}) == ["Nincs effekt a mutató alatt"]
    finally:
        TR.set_language("en")
    # every full catalogue has both rows (R1.10, R5.8); en-gb / en-au spell them the same
    for code in ("de", "fr", "ja", "ru", "uk", "zh-cn", "zh-hant", "te", "ka"):
        tr = Translator(code)
        assert tr.has(NOTHING_TO_JUMP) and tr.has(NO_EFFECT), code


class _Engine:
    """Answers every gesture command with an armed state; records what the layer sent."""

    def __init__(self) -> None:
        self.sent: list[tuple[str, dict[str, Any]]] = []

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        self.sent.append((command, params or {}))
        if on_reply is not None:
            on_reply({"armed": True, "hudFrame": {"show": False}}, None)
        return 0

    def presses(self) -> list[dict[str, Any]]:
        return [p for c, p in self.sent if c == "surface.gesture.sample" and p.get("op") == "press"]


def _mouse(
    widget: QtWidgets.QWidget, kind: Any, at: QtCore.QPoint, button: Any, buttons: Any, stamp: int
) -> QtGui.QMouseEvent:
    event = QtGui.QMouseEvent(
        kind,
        QtCore.QPointF(at),
        QtCore.QPointF(widget.mapToGlobal(at)),
        button,
        buttons,
        QtCore.Qt.KeyboardModifier.NoModifier,
    )
    event.setTimestamp(stamp)
    return event


def _close(window: QtWidgets.QWidget) -> None:
    window.close()
    window.deleteLater()
    QtCore.QCoreApplication.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


class _Canvas(QtWidgets.QWidget):
    """Stands in for the Timeline canvas: its hit tests give what the test sets, in the shapes of
    python/cfa4_qt/panels/timeline.py."""

    def __init__(self, parent: QtWidgets.QWidget) -> None:
        super().__init__(parent)
        self.setObjectName("timeline.canvas")
        self.caption: Any = None
        self.lane_key: Any = None
        self.volume_key: Any = None
        self.transition: Any = None
        self.clip: Any = None

    def caption_at(self, _pos: QtCore.QPoint) -> Any:
        return self.caption

    def lane_key_at(self, _pos: QtCore.QPoint) -> Any:
        return self.lane_key

    def volume_key_at(self, _pos: QtCore.QPoint) -> Any:
        return self.volume_key

    def transition_hit(self, _pos: QtCore.QPoint) -> Any:
        return self.transition

    def hit(self, _pos: QtCore.QPoint) -> Any:
        return (None, self.clip, "")


class _Row:
    short = "V1"


def test_the_timeline_order_is_track_key_volume_key_transition_clip(app: Any) -> None:
    window = QtWidgets.QWidget()
    canvas = _Canvas(window)
    at = canvas.mapToGlobal(QtCore.QPoint(1, 1))
    clip = {"clip": 12, "start": 0}
    canvas.clip = clip
    assert target_at(canvas, at) == {"kind": "timelineClip", "clip": 12}
    canvas.transition = (_Row(), {"id": 5, "start": 0, "duration": 10}, "")
    assert target_at(canvas, at) == {"kind": "transition", "transition": 5}
    # the edge zones are the same transition
    canvas.transition = (_Row(), {"id": 5, "start": 0, "duration": 10}, "in")
    assert target_at(canvas, at) == {"kind": "transition", "transition": 5}
    canvas.volume_key = (_Row(), clip, QtCore.QRectF(), 0, 4000)
    assert target_at(canvas, at) == {
        "kind": "keyframe",
        "clip": 12,
        "effect": "volume",
        "param": "level",
        "mediaTime": 4000,
    }
    canvas.lane_key = (_Row(), {"key": "opacity"}, 9000, QtCore.QPointF())
    assert target_at(canvas, at) == {"kind": "trackKeyframe", "strip": "V1", "lane": "opacity", "time": 9000}
    canvas.lane_key = canvas.volume_key = None
    # a transition with an unusable id names nothing rather than the clip under it
    for bad in ({"id": -1}, {"id": "5"}, {"id": True}, {"id": None}, {}):
        canvas.transition = (_Row(), bad, "")
        assert target_at(canvas, at) is None, bad
    canvas.transition = None
    assert target_at(canvas, at) == {"kind": "timelineClip", "clip": 12}
    _close(window)


def test_a_caption_block_is_a_caption_target(app: Any) -> None:
    window = QtWidgets.QWidget()
    canvas = _Canvas(window)
    at = canvas.mapToGlobal(QtCore.QPoint(1, 1))
    track = {"id": 1, "captions": []}
    canvas.caption = (0, track, {"id": 40, "start": 0, "end": 10, "text": "Hi"}, "move")
    assert target_at(canvas, at) == {"kind": "caption", "caption": 40}
    # the trim zones are the same caption
    canvas.caption = (0, track, {"id": 40, "start": 0, "end": 10, "text": "Hi"}, "in")
    assert target_at(canvas, at) == {"kind": "caption", "caption": 40}
    for bad in ({"id": -2}, {"id": "40"}, {"id": 1.5}, {}):
        canvas.caption = (0, track, bad, "move")
        assert target_at(canvas, at) is None, bad
    # the caption rows are not the tracks: nothing under the pointer there is no target
    canvas.caption = None
    assert target_at(canvas, at) is None
    _close(window)


def test_the_left_button_stays_with_the_timeline(app: Any) -> None:
    """The extra-button layer leaves the left button alone over a transition or a caption."""
    host = QtWidgets.QMainWindow()
    canvas = _Canvas(host)
    host.setCentralWidget(canvas)
    host.resize(600, 300)
    host.show()
    engine = _Engine()
    layer = GestureLayer(host, engine)
    try:
        canvas.transition = (_Row(), {"id": 5}, "")
        at = QtCore.QPoint(20, 20)
        assert layer.eventFilter(canvas, _mouse(canvas, PRESS, at, LEFT, LEFT, 10)) is False
        layer.eventFilter(canvas, _mouse(canvas, RELEASE, at, LEFT, NONE, 11))
        assert all("target" not in p for p in engine.presses())
        # the extra button over the same spot names the transition
        layer.eventFilter(canvas, _mouse(canvas, PRESS, at, SIDE, SIDE, 20))
        layer.eventFilter(canvas, _mouse(canvas, RELEASE, at, SIDE, NONE, 21))
        assert engine.presses()[-1].get("target") == {"kind": "transition", "transition": 5}
    finally:
        layer.deleteLater()
        _close(host)


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_transition_caption_and_audio_clip(app: Any, tmp_path: Path) -> None:
    """With the real engine's demo project: a transition, a caption and an audio clip, found
    by the Timeline's own hit tests, give the targets the engine resolves (gesture_ui::mg9_tests);
    the left button keeps the panel's own transition and caption presses."""
    assert REAL is not None
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    window = MainWindow(engine, settings)
    window.resize(1600, 1000)
    window.show()
    engine.start()
    canvas = window.timeline.canvas
    emitted: list[tuple[str, dict[str, Any]]] = []
    canvas.command.connect(lambda c, p: emitted.append((c, dict(p))))

    def row(short: str) -> Any:
        return next(r for r in canvas.rows if r.short == short)

    try:
        assert wait_until(app, lambda: window.sequence is not None and len(window.registry.commands) > 100, 60_000)
        canvas.setMinimumHeight(640)
        first = row("V1").track["items"][0]
        engine.execute("sequence.applyVideoTransition", {"clip": first["clip"], "edge": "out", "frames": 48})
        engine.execute("captions.add", {"text": "MG9", "seconds": 1.0, "durationSeconds": 4.0})

        def transition() -> Any:
            xs = row("V1").track.get("transitions") or []
            return next((x for x in xs if x.get("start") is not None and int(x["start"]) < int(first["end"]) + 1), None)

        def caption() -> Any:
            tracks = canvas.caption_tracks()
            return (tracks[0].get("captions") or [None])[0] if tracks else None

        assert wait_until(app, lambda: transition() is not None and caption() is not None, 10_000)
        canvas.zoom_to_fit()
        wait_until(app, lambda: False, 300)
        x = transition()
        r = canvas.transition_rect(row("V1"), x)
        middle = QtCore.QPoint(round(r.center().x()), round(r.center().y()))
        assert canvas.transition_hit(middle) is not None
        assert target_at(canvas, canvas.mapToGlobal(middle)) == {"kind": "transition", "transition": x["id"]}
        # the clip's name strip above the band is still the clip
        strip = QtCore.QPoint(round(r.center().x()), row("V1").top + 6)
        found = canvas.hit(strip)[1]
        assert found is not None
        assert target_at(canvas, canvas.mapToGlobal(strip)) == {"kind": "timelineClip", "clip": found["clip"]}
        # a caption block
        c = caption()
        block = canvas.caption_block_rect(0, c)
        on_caption = QtCore.QPoint(round(block.center().x()), round(block.center().y()))
        assert target_at(canvas, canvas.mapToGlobal(on_caption)) == {"kind": "caption", "caption": c["id"]}
        # a locked and a disabled caption track: the panel still hits the block, so it is still the target
        track_id = canvas.caption_tracks()[0]["id"]
        engine.execute("captions.setTrack", {"track": track_id, "locked": True, "enabled": False})
        assert wait_until(app, lambda: canvas.caption_tracks()[0].get("locked") is True, 10_000)
        assert canvas.caption_tracks()[0].get("enabled") is False
        assert target_at(canvas, canvas.mapToGlobal(on_caption)) == {"kind": "caption", "caption": c["id"]}
        engine.execute("captions.setTrack", {"track": track_id, "locked": False, "enabled": True})
        assert wait_until(app, lambda: canvas.caption_tracks()[0].get("locked") is False, 10_000)
        # an audio clip stays a clip (a title is a clip too: gesture_ui::mg9_tests)
        audio = row("A1").track["items"][0]
        ar = canvas.clip_rect(row("A1"), audio)
        on_audio = QtCore.QPoint(int(ar.left() + ar.width() * 0.5), int(ar.top() + 4))
        assert target_at(canvas, canvas.mapToGlobal(on_audio)) == {"kind": "timelineClip", "clip": audio["clip"]}
        # the left button: the panel selects the transition and the caption, as before
        QtTest = pytest.importorskip("PySide6.QtTest", exc_type=ImportError)
        QtTest.QTest.mouseClick(canvas, LEFT, QtCore.Qt.KeyboardModifier.NoModifier, middle)
        wait_until(app, lambda: False, 600)  # past the double-click interval
        # the new caption is already selected; Ctrl+click is the panel's own "add" press
        QtTest.QTest.mouseClick(canvas, LEFT, QtCore.Qt.KeyboardModifier.ControlModifier, on_caption)
        app.processEvents()
        assert ("timeline.select", {"transitions": [x["id"]], "toggle": False}) in emitted, emitted
        assert ("captions.select", {"captions": [c["id"]], "add": True}) in emitted, emitted
        assert not [cmd for cmd, _p in emitted if cmd.startswith("surface.gesture")]
    finally:
        window._quit_confirmed = True
        window.close()
        engine.stop()
