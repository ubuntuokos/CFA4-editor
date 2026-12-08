"""Qt6 side of MG8 (CFA4-CONTROL-SURFACE-GESTURE-001, plan ``CFA4-CONTROL-SURFACE-GESTURE-001-MG8-TERV.md``).

F1: the HUD shows the engine's error for a binding that needs a keyframe target and found none
([DÖNTÉS 9, t155u]) in the user's language. F2: Sequence ▸ Go to Next / Previous Keyframe, the
engine's ``playhead.nextKeyframe`` / ``playhead.prevKeyframe`` ([DÖNTÉS 7, t155u]), are menu items
without a default key, and the item runs the command. A fake engine stands in for the real one (as in
test_qt_gesture_ac17.py). The engine side is covered by the Rust tests (``gesture_ui::mg8_tests``,
``keyframe_nav_tests``).

F3: a stroke started over a keyframe sends a ``keyframe`` target (an Effect Controls key, a clip's
Volume key on the Timeline) or a ``trackKeyframe`` target (a track automation key); a track key comes
before a Volume key and a key before the clip under it ([DÖNTÉS 5, t155u]). Only ids go to the engine,
which works out the key's time (GDR-24). The left button stays with the panels: their own key drags
are unchanged.
"""

from __future__ import annotations

import json
import os
import stat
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

from test_qt_gui import FAKE_ENGINE, REAL, wait_until  # noqa: E402

NO_KEYFRAME = "No keyframe under the pointer"


def test_the_hud_error_is_shown_in_the_users_language() -> None:
    assert NO_KEYFRAME in HUD_ERRORS
    assert _lines({"error": NO_KEYFRAME}) == [NO_KEYFRAME]
    TR.set_language("hu")
    try:
        assert _lines({"error": NO_KEYFRAME}) == ["Nincs kulcskocka a mutató alatt"]
        # a text the catalogue does not know is shown as the engine sent it
        assert _lines({"error": "something else"}) == ["something else"]
    finally:
        TR.set_language("en")
    assert _lines({"error": ""}) == []


# (id, label, menu): as the engine's command.list gives them (crates/engine/src/commands.rs)
NAVIGATION = [
    ("playhead.nextKeyframe", "Go to Next Keyframe", ["Sequence"]),
    ("playhead.prevKeyframe", "Go to Previous Keyframe", ["Sequence"]),
]


def engine_source() -> str:
    rows = [
        {"id": i, "label": label, "menu": menu, "shortcut": None, "shortcuts": [], "params": "{}", "enabled": True}
        for i, label, menu in NAVIGATION
    ]
    items = "".join("    " + json.dumps(row) + ",\n" for row in rows).replace("true", "True").replace("null", "None")
    src = FAKE_ENGINE.lstrip()
    assert "commands = [\n" in src
    src = src.replace("commands = [\n", "commands = [\n" + items, 1)
    old = '        else:\n            send({"id": rid, "ok": False, "error": f"unknown command `{c}`"})'
    assert old in src
    new = """        elif c in ("playhead.nextKeyframe", "playhead.prevKeyframe"):
            open(__import__("os").environ["MG8_LOG"], "a").write(json.dumps([c, cp]) + "\\n")
            send({"id": rid, "ok": True, "result": {"time": 0, "moved": False}})
"""
    return src.replace(old, new + old, 1)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


@pytest.fixture
def win(app: Any, tmp_path: Path, monkeypatch: pytest.MonkeyPatch) -> Any:
    fake = tmp_path / "fake-cfa4-cli"
    fake.write_text(engine_source(), encoding="utf-8")
    fake.chmod(fake.stat().st_mode | stat.S_IXUSR)
    log = tmp_path / "log.jsonl"
    monkeypatch.setenv("MG8_LOG", str(log))
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(fake)
    window = MainWindow(engine, settings)
    window.resize(1400, 900)
    window.show()
    engine.start()
    window._mg8_log = log  # type: ignore[attr-defined]
    assert wait_until(app, lambda: "playhead.nextKeyframe" in window.registry.actions), "engine answered"
    yield window
    window._quit_confirmed = True
    window.close()
    wait_until(app, lambda: False, 100)
    window.deleteLater()
    QtCore.QCoreApplication.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def test_sequence_menu_has_the_keyframe_navigation_and_it_runs_the_command(app: Any, win: Any) -> None:
    sequence = next(a.menu() for a in win.menuBar().actions() if a.menu() and a.menu().objectName() == "menu.Sequence")
    for cid, label, _menu in NAVIGATION:
        action = next((a for a in sequence.actions() if a.objectName() == f"command.{cid}"), None)
        assert action is not None, [a.objectName() for a in sequence.actions()]
        assert action.text().replace("&", "") == label
        assert action.shortcuts() == [], "no default key ([DÖNTÉS 7, t155u])"
        assert Translator("hu").has(label), "the Hungarian catalogue has the label"
        action.trigger()
    log: Path = win._mg8_log
    assert wait_until(app, lambda: log.exists() and len(log.read_text(encoding="utf-8").splitlines()) == 2)
    ran = [json.loads(line)[0] for line in log.read_text(encoding="utf-8").splitlines()]
    assert ran == ["playhead.nextKeyframe", "playhead.prevKeyframe"]


# ----- F3: the keyframe under the pointer -----
PRESS = QtCore.QEvent.Type.MouseButtonPress
RELEASE = QtCore.QEvent.Type.MouseButtonRelease
LEFT = QtCore.Qt.MouseButton.LeftButton
SIDE = QtCore.Qt.MouseButton.BackButton
NONE = QtCore.Qt.MouseButton.NoButton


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


def _stroke_target(
    layer: GestureLayer, engine: _Engine, widget: QtWidgets.QWidget, at: QtCore.QPoint, stamp: int
) -> Any:
    """Press and release the extra button at ``at``; the press's target (None if it has none)."""
    before = len(engine.presses())
    layer.eventFilter(widget, _mouse(widget, PRESS, at, SIDE, SIDE, stamp))
    layer.eventFilter(widget, _mouse(widget, RELEASE, at, SIDE, NONE, stamp + 1))
    presses = engine.presses()[before:]
    assert len(presses) == 1, presses
    return presses[0].get("target")


def _effect_controls(app: Any) -> tuple[QtWidgets.QMainWindow, Any, list[tuple[str, dict[str, Any]]]]:
    from cfa4_qt.panels.effect_controls import EffectControlsPanel

    class Monitor:
        playing = False
        playhead = 2000

        def stop(self) -> None:
            self.playing = False

        def frame(self) -> int:
            return 50

    host = QtWidgets.QMainWindow()
    host.monitor = Monitor()  # type: ignore[attr-defined]
    panel = EffectControlsPanel(host)
    host.setCentralWidget(panel)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    host.resize(1000, 500)
    host.show()
    keys = [{"time": 2000, "mediaTime": 1000, "value": 100.0}, {"time": 6000, "mediaTime": 5000, "value": 150.0}]
    scale = {
        "id": "scale",
        "label": "Scale",
        "kind": "float",
        "animatable": True,
        "animated": True,
        "value": 100.0,
        "valueAtPlayhead": 100.0,
        "keyframes": keys,
    }
    panel._show(
        {
            "clip": 3,
            "name": "C",
            "start": 1000,
            "end": 9000,
            "frame": 100,
            "playhead": 2000,
            "mediaTimeAtPlayhead": 1000,
            "effects": [{"index": 0, "effect": "motion", "name": "Motion", "enabled": True, "params": [scale]}],
        }
    )
    app.processEvents()
    return host, panel, sent


def test_a_stroke_over_an_effect_controls_key_names_that_keyframe(app: Any) -> None:
    host, panel, _sent = _effect_controls(app)
    engine = _Engine()
    layer = GestureLayer(host, engine)
    try:
        lane = panel.lane
        points = {pt["ref"][4]: pt["pos"].toPoint() for pt in lane.points()}
        assert set(points) == {1000, 5000}, points
        target = _stroke_target(layer, engine, lane, points[5000], 10)
        assert target == {"kind": "keyframe", "clip": 3, "effect": 0, "param": "scale", "mediaTime": 5000}
        assert "mask" not in target  # only a mask parameter names its mask
        # beside the keys, on the same lane: no object, the engine refuses a keyframe binding
        empty = QtCore.QPoint((points[1000].x() + points[5000].x()) // 2, points[5000].y())
        assert lane.key_at(QtCore.QPointF(empty)) is None
        assert _stroke_target(layer, engine, lane, empty, 20) is None
    finally:
        layer.deleteLater()
        _close(host)


def test_the_left_button_key_drag_stays_with_effect_controls(app: Any) -> None:
    """The extra-button layer leaves the left button alone: a left press on a key is not taken,
    and the panel's own key drag moves the key as before."""
    host, panel, sent = _effect_controls(app)
    engine = _Engine()
    layer = GestureLayer(host, engine)
    try:
        own = _Engine()  # the panel's own engine connection, as the main window gives it
        panel.engine = own
        lane = panel.lane
        start = next(pt["pos"].toPoint() for pt in lane.points() if pt["ref"][4] == 5000)
        assert layer.eventFilter(lane, _mouse(lane, PRESS, start, LEFT, LEFT, 30)) is False
        assert all("target" not in p for p in engine.presses())
        layer.eventFilter(lane, _mouse(lane, RELEASE, start, LEFT, NONE, 31))
        end = start + QtCore.QPoint(40, 0)
        # through the application, so the layer's own filter sees the drag as well
        send = QtWidgets.QApplication.sendEvent
        send(lane, _mouse(lane, PRESS, start, LEFT, LEFT, 40))
        for i, step in enumerate((10, 20, 30, 40)):
            send(lane, _mouse(lane, QtCore.QEvent.Type.MouseMove, start + QtCore.QPoint(step, 0), NONE, LEFT, 41 + i))
        send(lane, _mouse(lane, RELEASE, end, LEFT, NONE, 50))
        app.processEvents()
        moved = [p for c, p in own.sent if c == "effects.moveKeyframes"]
        assert len(moved) == 1, own.sent
        assert moved[0]["keyframes"] == [{"clip": 3, "effect": 0, "param": "scale", "time": 5000}]
        assert moved[0]["delta"] > 0
        assert not [c for c, _p in sent if c.startswith("surface.gesture")]
    finally:
        layer.deleteLater()
        _close(host)


class _Lane(QtWidgets.QWidget):
    """Stands in for the Effect Controls lane with the reference its ``key_at`` gives."""

    def __init__(self, parent: QtWidgets.QWidget, ref: Any) -> None:
        super().__init__(parent)
        self.setObjectName("effectControls.lane")
        self.ref = ref

    def key_at(self, _pos: QtCore.QPointF) -> Any:
        return None if self.ref is None else {"ref": self.ref, "time": 0, "clip": {}}


class _Canvas(QtWidgets.QWidget):
    """Stands in for the Timeline canvas: its three hit tests give what the test sets, in the
    shapes of python/cfa4_qt/panels/timeline.py."""

    def __init__(self, parent: QtWidgets.QWidget) -> None:
        super().__init__(parent)
        self.setObjectName("timeline.canvas")
        self.lane_key: Any = None
        self.volume_key: Any = None
        self.clip: Any = None

    def lane_key_at(self, _pos: QtCore.QPoint) -> Any:
        return self.lane_key

    def volume_key_at(self, _pos: QtCore.QPoint) -> Any:
        return self.volume_key

    def hit(self, _pos: QtCore.QPoint) -> Any:
        return (None, self.clip, "")


class _Row:
    short = "A2"


def test_mask_keys_and_hostile_references_on_the_effect_controls_lane(app: Any) -> None:
    window = QtWidgets.QWidget()
    lane = _Lane(window, (7, 1, "feather", 0, 2500))
    at = lane.mapToGlobal(QtCore.QPoint(1, 1))
    assert target_at(lane, at) == {
        "kind": "keyframe",
        "clip": 7,
        "effect": 1,
        "param": "feather",
        "mask": 0,
        "mediaTime": 2500,
    }
    for ref in (
        None,
        (True, 0, "x", None, 0),
        (7, -1, "x", None, 0),
        (7, 0, 5, None, 0),
        (7, 0, "x", "0", 0),
        (7, 0, "x", None, 2**63),
        (7, 0, "x", None, 1.5),
        (7, 0, "x", None),
    ):
        lane.ref = ref
        assert target_at(lane, at) is None, ref
    _close(window)


def test_on_the_timeline_a_track_key_comes_before_a_volume_key_and_a_key_before_the_clip(app: Any) -> None:
    window = QtWidgets.QWidget()
    canvas = _Canvas(window)
    at = canvas.mapToGlobal(QtCore.QPoint(1, 1))
    clip = {"clip": 12, "start": 0}
    canvas.clip = clip
    assert target_at(canvas, at) == {"kind": "timelineClip", "clip": 12}
    canvas.volume_key = (_Row(), clip, QtCore.QRectF(), 0, 4000)
    assert target_at(canvas, at) == {
        "kind": "keyframe",
        "clip": 12,
        "effect": "volume",
        "param": "level",
        "mediaTime": 4000,
    }
    canvas.lane_key = (_Row(), {"key": "pan"}, 9000, QtCore.QPointF())
    assert target_at(canvas, at) == {"kind": "trackKeyframe", "strip": "A2", "lane": "pan", "time": 9000}
    # a track key with an unusable reference names nothing rather than the clip under it
    canvas.lane_key = (_Row(), {"key": ""}, 9000, QtCore.QPointF())
    assert target_at(canvas, at) is None
    canvas.lane_key = None
    canvas.volume_key = (_Row(), {"clip": "12"}, QtCore.QRectF(), 0, 4000)
    assert target_at(canvas, at) is None
    canvas.volume_key = None
    assert target_at(canvas, at) == {"kind": "timelineClip", "clip": 12}
    canvas.clip = {"clip": -1}
    assert target_at(canvas, at) is None
    _close(window)


@pytest.mark.skipif(REAL is None, reason="Rust engine not built (cargo build -p cfa4-cli)")
def test_real_engine_timeline_keys_are_named_by_their_ids(app: Any, tmp_path: Path) -> None:
    """With the real engine's demo project: a clip's Volume key and an A1 automation key, found by
    the Timeline's own hit tests, give the targets the engine resolves (gesture_ui::mg8_tests)."""
    from cfa4_qt.panels import timeline as tl

    assert REAL is not None
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    engine = EngineClient(REAL, ["--demo", "--data-dir", str(tmp_path / "data")])
    window = MainWindow(engine, settings)
    window.resize(1600, 1000)
    window.show()
    engine.start()
    canvas = window.timeline.canvas

    def a1() -> Any:
        return next(r for r in canvas.rows if r.short == "A1")

    def clip() -> Any:
        return a1().track["items"][0]

    try:
        assert wait_until(app, lambda: window.sequence is not None and len(window.registry.commands) > 100, 60_000)
        canvas.setMinimumHeight(560)
        canvas.zoom_to_fit()
        wait_until(app, lambda: False, 200)
        cid = clip()["clip"]
        r = canvas.clip_rect(a1(), clip())
        x = int(r.left() + r.width() * 0.4)
        at = QtCore.QPoint(x, round(canvas.volume_line_y(clip(), r, x)))
        QtTest = pytest.importorskip("PySide6.QtTest", exc_type=ImportError)
        QtTest.QTest.mouseClick(canvas, LEFT, QtCore.Qt.KeyboardModifier.ControlModifier, at)
        assert wait_until(app, lambda: len(clip()["volume"]["keys"]) == 1, 10_000)
        ((media, centre, _db),) = canvas.volume_keys(clip(), canvas.clip_rect(a1(), clip()))
        on_key = QtCore.QPoint(round(centre.x()), round(centre.y()))
        assert target_at(canvas, canvas.mapToGlobal(on_key)) == {
            "kind": "keyframe",
            "clip": cid,
            "effect": "volume",
            "param": "level",
            "mediaTime": media,
        }
        # off the key, on the clip: the clip
        body = QtCore.QPoint(int(r.left() + r.width() * 0.8), int(r.top() + 4))
        assert target_at(canvas, canvas.mapToGlobal(body)) == {"kind": "timelineClip", "clip": cid}
        # the A1 Volume automation lane replaces the clips' Volume lines; its key is a track key
        canvas.track_lanes = {a1().track_id: "volume"}
        canvas.update()
        engine.execute("mixer.setKeyframe", {"strip": "A1", "lane": "volume", "time": 1000, "value": -6.0})

        def lane() -> Any:
            return next(ln for ln in a1().track["lanes"] if ln["key"] == "volume")

        assert wait_until(app, lambda: len(tl.lane_keys(lane())) == 1, 10_000)
        wait_until(app, lambda: False, 100)
        ((time, centre, _v),) = canvas.lane_points(a1(), lane())
        assert time == 1000
        on_key = QtCore.QPoint(round(centre.x()), round(centre.y()))
        assert target_at(canvas, canvas.mapToGlobal(on_key)) == {
            "kind": "trackKeyframe",
            "strip": "A1",
            "lane": "volume",
            "time": 1000,
        }
    finally:
        window._quit_confirmed = True
        window.close()
        engine.stop()
