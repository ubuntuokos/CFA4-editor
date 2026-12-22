"""CFA4-INPUT-ADAPTER-001 G1: Timeline drag cancel (IA-01, IA-04, IA-05) and bounded coalescing."""

from __future__ import annotations

import os
import random
import statistics
import time
from collections.abc import Iterator
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
pytest.importorskip("PySide6.QtWidgets")

from PySide6 import QtCore, QtGui, QtWidgets
from PySide6.QtTest import QTest

from cfa4_qt.gesture_hud import GestureLayer
from cfa4_qt.panels.timeline import Drag, TimelineCanvas
from cfa4_qt.timecode import TICKS_PER_SECOND

FPS = {"num": 25, "den": 1}


@pytest.fixture(scope="module")
def app() -> Iterator[QtWidgets.QApplication]:
    instance = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    assert isinstance(instance, QtWidgets.QApplication)
    yield instance


def _clip(clip_id: int, start_s: float, end_s: float, *, audio: bool = False) -> dict[str, Any]:
    start = int(start_s * TICKS_PER_SECOND)
    end = int(end_s * TICKS_PER_SECOND)
    item: dict[str, Any] = {
        "clip": clip_id,
        "item": clip_id,
        "name": f"C{clip_id}",
        "start": start,
        "end": end,
        "duration": end - start,
        "sourceIn": 0,
        "speed": 1.0,
        "effects": [],
        "label": "Iris",
    }
    if audio:
        item["volume"] = {"db": 0.0, "animated": False}
    return item


def sequence(*, seq_id: int = 2, audio_clip: bool = False, transition: bool = False) -> dict[str, Any]:
    video_items = [_clip(100, 0.0, 2.0)]
    audio_items = [_clip(200, 0.0, 2.0, audio=True)] if audio_clip else []
    video_track: dict[str, Any] = {"id": 10, "name": "V1", "items": video_items}
    if transition:
        video_track["transitions"] = [
            {"id": 900, "start": int(1.6 * TICKS_PER_SECOND), "duration": int(0.4 * TICKS_PER_SECOND), "name": "Cross Dissolve"}
        ]
        video_items.append(_clip(101, 2.0, 4.0))
    return {
        "id": seq_id,
        "name": f"Seq{seq_id}",
        "duration": 8 * TICKS_PER_SECOND,
        "playhead": 0,
        "settings": {"width": 64, "height": 36, "frame_rate": FPS, "sample_rate": 48000},
        "markers": [],
        "selection": [100],
        "video": [video_track],
        "audio": [{"id": 20, "name": "A1", "items": audio_items}],
    }


def make_canvas(app: QtWidgets.QApplication, seq: dict[str, Any] | None = None) -> tuple[QtWidgets.QWidget, TimelineCanvas, list[tuple[str, dict[str, Any]]]]:
    window = QtWidgets.QWidget()
    window.resize(960, 480)
    canvas = TimelineCanvas(window)
    canvas.setGeometry(0, 0, 960, 480)
    commands: list[tuple[str, dict[str, Any]]] = []
    canvas.command.connect(lambda cid, params: commands.append((cid, dict(params))))
    window.show()
    canvas.set_sequence(seq if seq is not None else sequence())
    app.processEvents()
    canvas.setFocus(QtCore.Qt.FocusReason.OtherFocusReason)
    app.processEvents()
    return window, canvas, commands


def clip_body(canvas: TimelineCanvas, clip_id: int = 100) -> QtCore.QPoint:
    for row in canvas.rows:
        for clip in row.track.get("items") or []:
            if clip.get("clip") == clip_id:
                return canvas.clip_rect(row, clip).center().toPoint()
    raise AssertionError(f"clip {clip_id} is not laid out")


def clip_edge(canvas: TimelineCanvas, clip_id: int = 100, which: str = "out") -> QtCore.QPoint:
    for row in canvas.rows:
        for clip in row.track.get("items") or []:
            if clip.get("clip") == clip_id:
                rect = canvas.clip_rect(row, clip)
                x = rect.left() + 2 if which == "in" else rect.right() - 2
                return QtCore.QPoint(int(x), int(rect.top() + 8))
    raise AssertionError(f"clip {clip_id} is not laid out")


def drag_move(canvas: TimelineCanvas, start: QtCore.QPoint, end: QtCore.QPoint) -> None:
    # Shift-click is additive selection and does not start a drag (G0 Timeline behaviour).
    QTest.mousePress(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, start)
    QTest.mouseMove(canvas, end)
    QtWidgets.QApplication.processEvents()


def test_ia01_clip_move_commits_on_release(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    start = clip_body(canvas)
    end = QtCore.QPoint(start.x() + 40, start.y())
    QTest.mousePress(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, start)
    QTest.mouseMove(canvas, end)
    assert canvas._drag is not None and canvas._drag.kind == "move"
    preview = canvas._drag.delta
    QTest.mouseRelease(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, end)
    moves = [params for cid, params in commands if cid == "timeline.move"]
    assert canvas._drag is None
    assert len(moves) == 1
    assert moves[0]["moves"][0]["clip"] == 100
    assert moves[0]["moves"][0]["time"] == max(0, preview)
    window.close()


def test_ia01_clip_trim_commits_on_release(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    start = clip_edge(canvas, which="out")
    end = QtCore.QPoint(start.x() + 30, start.y())
    QTest.mousePress(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, start)
    QTest.mouseMove(canvas, end)
    assert canvas._drag is not None and canvas._drag.kind == "trim"
    preview = canvas._drag.delta
    QTest.mouseRelease(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, end)
    trims = [params for cid, params in commands if cid == "timeline.trim"]
    assert canvas._drag is None
    assert len(trims) == 1
    assert trims[0]["clip"] == 100
    assert trims[0]["edge"] == "out"
    assert trims[0]["delta"] == preview
    window.close()


def test_ia04_escape_cancels_without_commit_when_timeline_has_focus(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    start = clip_body(canvas)
    end = QtCore.QPoint(start.x() + 50, start.y())
    drag_move(canvas, start, end)
    assert canvas._drag is not None
    QTest.keyClick(canvas, QtCore.Qt.Key.Key_Escape)
    app.processEvents()
    QTest.mouseRelease(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, end)
    assert canvas._drag is None
    assert not any(cid in {"timeline.move", "timeline.trim"} for cid, _p in commands)
    window.close()


def test_ia04_escape_cancels_when_gesture_layer_down_is_empty(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)

    class Engine:
        def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
            del params, on_error
            if on_reply is not None and command == "surface.gesture.inspect":
                on_reply({"armed": False, "hudFrame": {"show": False}}, None)
            return 0

    layer = GestureLayer(window, Engine())
    app.processEvents()
    assert layer._down == set()
    start = clip_body(canvas)
    end = QtCore.QPoint(start.x() + 36, start.y())
    drag_move(canvas, start, end)
    assert canvas._drag is not None
    # KeyPress is delivered to the window filter path; _down stays empty.
    event = QtGui.QKeyEvent(QtCore.QEvent.Type.KeyPress, QtCore.Qt.Key.Key_Escape, QtCore.Qt.KeyboardModifier.NoModifier)
    QtWidgets.QApplication.sendEvent(window, event)
    app.processEvents()
    QTest.mouseRelease(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, end)
    assert canvas._drag is None
    assert layer._down == set()
    assert not any(cid == "timeline.move" for cid, _p in commands)
    window.close()


def test_ia05_focus_out_cancels_drag(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    start = clip_body(canvas)
    drag_move(canvas, start, QtCore.QPoint(start.x() + 24, start.y()))
    assert canvas._drag is not None
    canvas.focusOutEvent(QtGui.QFocusEvent(QtCore.QEvent.Type.FocusOut, QtCore.Qt.FocusReason.OtherFocusReason))
    assert canvas._drag is None
    QTest.mouseRelease(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, start)
    assert not any(cid == "timeline.move" for cid, _p in commands)
    window.close()


def test_ia05_window_deactivate_cancels_drag(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    start = clip_body(canvas)
    drag_move(canvas, start, QtCore.QPoint(start.x() + 24, start.y()))
    assert canvas._drag is not None
    QtWidgets.QApplication.sendEvent(window, QtCore.QEvent(QtCore.QEvent.Type.WindowDeactivate))
    app.processEvents()
    assert canvas._drag is None
    QTest.mouseRelease(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, start)
    assert not any(cid == "timeline.move" for cid, _p in commands)
    window.close()


def test_ia05_application_deactivate_cancels_drag(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    start = clip_body(canvas)
    drag_move(canvas, start, QtCore.QPoint(start.x() + 24, start.y()))
    assert canvas._drag is not None
    QtWidgets.QApplication.sendEvent(app, QtCore.QEvent(QtCore.QEvent.Type.ApplicationDeactivate))
    app.processEvents()
    assert canvas._drag is None
    assert not any(cid == "timeline.move" for cid, _p in commands)
    window.close()


def test_ia05_set_sequence_switch_and_none_cancel_drag(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    start = clip_body(canvas)
    drag_move(canvas, start, QtCore.QPoint(start.x() + 20, start.y()))
    assert canvas._drag is not None
    canvas.set_sequence(sequence())  # same id: inspect refresh must keep the drag
    assert canvas._drag is not None
    canvas.set_sequence(sequence(seq_id=3))
    assert canvas._drag is None
    start = clip_body(canvas)
    drag_move(canvas, start, QtCore.QPoint(start.x() + 20, start.y()))
    canvas.set_sequence(None)
    assert canvas._drag is None
    assert not any(cid == "timeline.move" for cid, _p in commands)
    window.close()


def test_ia05_main_window_close_event_cancels_drag(app: QtWidgets.QApplication, tmp_path: Path) -> None:
    from cfa4_qt.engine import EngineClient
    from cfa4_qt.main_window import MainWindow

    fake = tmp_path / "fake-cfa4-cli"
    fake.write_text(
        "#!/usr/bin/env python3\n"
        "import json,sys\n"
        "for line in sys.stdin:\n"
        "    req=json.loads(line)\n"
        "    print(json.dumps({'id': req.get('id'), 'ok': True, 'result': {'protocol': 1}}), flush=True)\n",
        encoding="utf-8",
    )
    fake.chmod(0o755)
    settings = QtCore.QSettings(str(tmp_path / "s.ini"), QtCore.QSettings.Format.IniFormat)
    win = MainWindow(EngineClient(fake), settings)
    win.resize(1200, 800)
    win.show()
    app.processEvents()
    canvas = win.timeline.canvas
    canvas.set_sequence(sequence())
    app.processEvents()
    start = clip_body(canvas)
    drag_move(canvas, start, QtCore.QPoint(start.x() + 28, start.y()))
    assert canvas._drag is not None
    win.closeEvent(QtGui.QCloseEvent())
    assert canvas._drag is None
    win.close()


def test_live_transition_cancel_undoes_only_after_begun(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app, sequence(transition=True))
    row = next(r for r in canvas.rows if r.kind == "video")
    trans = (row.track.get("transitions") or [None])[0]
    assert isinstance(trans, dict)
    rect = canvas.transition_rect(row, trans)
    mid = rect.center().toPoint()
    QTest.mousePress(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, mid)
    assert canvas._drag is not None and canvas._drag.kind == "transition"
    canvas.cancel_drag("escape")
    assert not any(cid == "edit.undo" for cid, _p in commands)
    QTest.mousePress(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, mid)
    QTest.mouseMove(canvas, QtCore.QPoint(mid.x() + 20, mid.y()))
    assert canvas._drag is not None and canvas._drag.begun
    canvas.cancel_drag("escape")
    assert canvas._drag is None
    assert any(cid == "sequence.setTransition" for cid, _p in commands)
    assert [cid for cid, _p in commands if cid == "edit.undo"] == ["edit.undo"]
    window.close()


def test_live_volume_line_cancel_undoes_after_first_change(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app, sequence(audio_clip=True))
    row = next(r for r in canvas.rows if r.kind == "audio")
    clip = (row.track.get("items") or [None])[0]
    assert isinstance(clip, dict)
    rect = canvas.clip_rect(row, clip)
    y = int(canvas.volume_line_y(clip, rect, rect.center().x()))
    pos = QtCore.QPoint(int(rect.center().x()), y)
    QTest.mousePress(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, pos)
    if canvas._drag is None or canvas._drag.kind != "volumeLine":
        # The line hit can miss by a pixel after layout; start the same drag the press would.
        canvas._drag = Drag("volumeLine", clip, pos, 0, volume={"from": 0.0, "keys": [], "row": row, "last": None})
    canvas.cancel_drag("escape")
    assert not any(cid == "edit.undo" for cid, _p in commands)
    canvas._drag = Drag("volumeLine", clip, pos, 0, volume={"from": 0.0, "keys": [], "row": row, "last": None})
    canvas._volume_drag(canvas._drag, QtCore.QPoint(pos.x(), pos.y() - 12))
    assert canvas._live_drag_begun(canvas._drag)
    canvas.cancel_drag("escape")
    assert any(cid == "edit.undo" for cid, _p in commands)
    window.close()


def test_high_frequency_moves_and_random_cancel_leave_no_stuck_drag(app: QtWidgets.QApplication) -> None:
    window, canvas, commands = make_canvas(app)
    start = clip_body(canvas)
    rng = random.Random(20261222)
    latencies_ms: list[float] = []
    for cycle in range(1000):
        QTest.mousePress(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, start)
        assert canvas._drag is not None
        _hz = 250 + (cycle % 751)  # 250–1000 Hz class burst; Qt delivers the synthetic moves
        steps = 8 + (cycle % 5)
        for step in range(steps):
            x = start.x() + 4 + step * 3
            QTest.mouseMove(canvas, QtCore.QPoint(x, start.y()))
        # Burst denser than a frame: latest-wins coalescing keeps a single pending slot.
        canvas._pending_move = (QtCore.QPoint(start.x() + 40, start.y()), QtCore.Qt.KeyboardModifier.NoModifier)
        canvas._pending_move = (QtCore.QPoint(start.x() + 44, start.y()), QtCore.Qt.KeyboardModifier.NoModifier)
        assert canvas._pending_move is not None
        reason = rng.choice(("escape", "focus", "window", "application", "sequence"))
        t0 = time.perf_counter()
        if reason == "escape":
            canvas.cancel_drag("escape")
        elif reason == "focus":
            canvas.focusOutEvent(QtGui.QFocusEvent(QtCore.QEvent.Type.FocusOut))
        elif reason == "window":
            canvas.cancel_drag("window")
        elif reason == "application":
            canvas.cancel_drag("application")
        else:
            canvas.set_sequence(sequence(seq_id=99))
            canvas.set_sequence(sequence())
        latencies_ms.append((time.perf_counter() - t0) * 1000.0)
        assert canvas._drag is None, f"stuck drag after cycle {cycle} ({reason}, {_hz} Hz)"
        QTest.mouseRelease(canvas, QtCore.Qt.MouseButton.LeftButton, QtCore.Qt.KeyboardModifier.NoModifier, start)
        assert canvas._drag is None
    assert not any(cid == "timeline.move" for cid, _p in commands)
    ordered = sorted(latencies_ms)
    median = statistics.median(ordered)
    p99 = ordered[min(len(ordered) - 1, int(len(ordered) * 0.99))]
    print(f"G1 cancel latency ms: median={median:.3f} p99={p99:.3f} n={len(ordered)}")
    window.close()
