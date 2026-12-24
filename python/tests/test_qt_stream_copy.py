"""Tools ▸ Video Tools ▸ Stream Copy… (CFA4-SCE-001 P7b): the dialog only calls engine commands.
A fake engine checks the requests and the allowed-target logic; a real engine the whole path:
Analyze → Plan → Copy → Verify."""

from __future__ import annotations

import os
import shutil
import subprocess
from pathlib import Path
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtCore, QtWidgets  # noqa: E402

from cfa4_qt.stream_copy_dialog import (  # noqa: E402
    StreamCopyDialog,
    allowed_targets,
    default_output,
    open_stream_copy,
)

ANALYSIS = {
    "scope": "copy",
    "tracks": [
        {"track": 0, "kind": "video", "codec": "Avc", "samples": 40},
        {"track": 1, "kind": "audio", "codec": "Aac", "samples": 90},
        {"track": 2, "kind": "other", "codec": None, "samples": 0},
    ],
    "targets": [
        {"guarantee": "bit-exact", "container": "mp4", "allowed": True},
        {"guarantee": "bit-exact", "container": "mov", "allowed": True},
        {"guarantee": "bit-exact", "container": "mkv", "allowed": False, "code": "COPY_CONTAINER_UNSUPPORTED", "reason": "x"},
        {"guarantee": "bit-exact", "container": "webm", "allowed": False, "code": "COPY_CONTAINER_UNSUPPORTED", "reason": "x"},
        {"guarantee": "bit-exact", "container": "ts", "allowed": False, "code": "COPY_PAYLOAD_MODIFICATION_REQUIRED", "reason": "x"},
        {"guarantee": "bit-exact", "container": "m2ts", "allowed": False, "code": "COPY_PAYLOAD_MODIFICATION_REQUIRED", "reason": "x"},
        {"guarantee": "compatible", "container": "mp4", "allowed": True},
        {"guarantee": "compatible", "container": "mov", "allowed": True},
        {"guarantee": "compatible", "container": "ts", "allowed": True},
        {"guarantee": "compatible", "container": "m2ts", "allowed": True},
    ],
}


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.polls = 0
        self.plan: dict[str, Any] = {"executable": True, "tracks": [0, 1], "transformations": [{"track": 0, "adapter": "annexb"}]}

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.calls.append((command, params or {}))
        reply: Any = {}
        if command == "export.analyze":
            reply = ANALYSIS
        elif command == "export.plan":
            reply = self.plan
        elif command == "export.start":
            self.polls = 0
            reply = {"job": 5}
        elif command == "jobs.list":
            self.polls += 1
            done = self.polls >= 2
            result = {"path": "o.mp4", "bytes": 10} if done else None
            reply = [{"id": 5, "progress": 1.0 if done else 0.3, "finished": done, "status": "PAYLOAD_BIT_EXACT: PASS", "result": result}]
        elif command == "export.validate":
            reply = {"passed": True, "validation": {"result": "PAYLOAD_BIT_EXACT: PASS"}}
        if on_reply:
            on_reply(reply, None)
        return 0

    def last(self, command: str) -> dict[str, Any]:
        return [p for c, p in self.calls if c == command][-1]


class FakeWindow(QtWidgets.QMainWindow):
    def __init__(self) -> None:
        super().__init__()
        self.engine = FakeEngine()


@pytest.fixture
def win(app: Any) -> Any:
    w = FakeWindow()
    yield w
    w.close()
    w.deleteLater()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def test_helpers() -> None:
    assert default_output("/a/clip.mp4", "ts") == "/a/clip-copy.ts"
    assert default_output("", "mp4") == ""
    assert default_output("/a.b/clip", "mov") == "/a.b/clip-copy.mov"
    assert default_output("/a/clip.mkv", "webm") == "/a/clip-copy.webm"
    assert default_output("/a/clip.mp4", "mkv") == "/a/clip-copy.mkv"
    t = allowed_targets(ANALYSIS)
    assert t[("bit-exact", "ts")]["code"] == "COPY_PAYLOAD_MODIFICATION_REQUIRED"
    assert allowed_targets(None) == {}
    assert allowed_targets({"targets": [1, {"guarantee": 2}]}) == {}


def test_analyze_fills_the_tracks_and_greys_out_refused_containers(app: Any, win: FakeWindow) -> None:
    d = StreamCopyDialog(win, None, win)
    d.source.setText("/m/clip.mp4")
    d.run_analyze()
    assert win.engine.last("export.analyze") == {"scope": "copy", "path": "/m/clip.mp4"}
    assert d.selected_tracks() == [0, 1]  # the data track is neither video nor audio
    assert d.tracks.count() == 3
    model = d.container.model()
    enabled = {str(d.container.itemData(i)): model.item(i).isEnabled() for i in range(d.container.count())}  # type: ignore[attr-defined]
    assert enabled == {"mp4": True, "mov": True, "mkv": False, "webm": False, "ts": False, "m2ts": False}
    assert "COPY_PAYLOAD_MODIFICATION_REQUIRED" in d.why.text()
    # Compatible allows the transport streams
    d.set_ui_state({"guarantee": "compatible", "container": "ts"})
    assert d.container_id() == "ts"
    assert d.profile_box.isVisibleTo(d)


def test_a_refused_choice_moves_to_an_allowed_container(app: Any, win: FakeWindow) -> None:
    d = StreamCopyDialog(win, None, win)
    d.source.setText("/m/clip.mp4")
    d.set_ui_state({"guarantee": "compatible", "container": "ts"})
    d.run_analyze()
    d.set_ui_state({"guarantee": "bit-exact"})
    assert d.container_id() in ("mp4", "mov")


def test_params_carry_scope_tracks_profile_and_overwrite(app: Any, win: FakeWindow) -> None:
    d = StreamCopyDialog(win, None, win)
    d.source.setText("/m/clip.mp4")
    d.run_analyze()
    d.set_ui_state(
        {"guarantee": "compatible", "container": "m2ts", "output": "/o/x.m2ts", "overwrite": True, "mux": "cbr", "muxRateMbit": 25, "serviceName": "News"}
    )
    p = d.params()
    assert p["scope"] == "copy" and p["guarantee"] == "compatible" and p["container"] == "m2ts"
    assert p["tracks"] == [0, 1] and p["overwrite"] is True and p["output"] == "/o/x.m2ts"
    assert p["tsProfile"]["output"] == "m2ts192"
    assert p["tsProfile"]["mux"] == {"mode": "cbr", "muxRate": 25_000_000}
    assert p["tsProfile"]["serviceName"] == "News"
    d.set_ui_state({"guarantee": "bit-exact", "container": "mp4"})
    assert "tsProfile" not in d.params()


def test_copy_is_a_job_the_dialog_follows_and_the_button_cancels(app: Any, win: FakeWindow) -> None:
    d = StreamCopyDialog(win, None, win)
    d.source.setText("/m/clip.mp4")
    d.run_analyze()
    d.set_ui_state({"output": "/o/x.mp4"})
    assert not d.copy.isEnabled(), "Copy needs a plan that can run"
    d.run_plan()
    assert d.copy.isEnabled() and "annexb" in d.plan_view.text()
    d.run_copy()
    assert d.running() and d.copy.text() == "Cancel"
    d.cancel()
    assert win.engine.last("export.cancel") == {"job": 5}
    while d.running():
        d._poll()
    assert "PAYLOAD_BIT_EXACT: PASS" in d.status.text()
    assert d.copy.text() == "Copy"


def test_a_blocked_plan_cannot_be_copied(app: Any, win: FakeWindow) -> None:
    win.engine.plan = {"executable": False, "blockers": [{"code": "COPY_CODEC_UNSUPPORTED", "reason": "track 0"}]}
    d = StreamCopyDialog(win, None, win)
    d.source.setText("/m/clip.mp4")
    d.set_ui_state({"output": "/o/x.mp4"})
    d.run_plan()
    assert not d.copy.isEnabled()
    assert "COPY_CODEC_UNSUPPORTED" in d.plan_view.text()
    # a change to the form drops the plan
    d.set_ui_state({"output": "/o/y.mp4"})
    assert d.plan_view.text() == ""


def test_verify_calls_export_validate(app: Any, win: FakeWindow) -> None:
    d = StreamCopyDialog(win, None, win)
    d.source.setText("/m/clip.mp4")
    d.set_ui_state({"output": "/o/x.mp4"})
    d.run_verify()
    assert win.engine.last("export.validate")["scope"] == "copy"
    assert "PAYLOAD_BIT_EXACT: PASS" in d.status.text()


def test_the_source_monitor_clip_is_used_without_a_file(app: Any, win: FakeWindow) -> None:
    d = StreamCopyDialog(win, 7, win)
    assert d.source_params() == {"item": 7}
    d.source.setText("/m/other.mp4")
    assert d.source_params() == {"path": "/m/other.mp4"}


def test_open_is_one_dialog_per_window_and_ignores_a_bad_item(app: Any, win: FakeWindow) -> None:
    a = open_stream_copy(win, True)
    assert a.item is None
    assert open_stream_copy(win, 3) is a and a.item == 3


FFMPEG = shutil.which("ffmpeg")


@pytest.mark.skipif(FFMPEG is None, reason="ffmpeg makes the fixture")
def test_real_engine_copy_and_verify(app: Any, tmp_path: Path) -> None:
    from cfa4_qt.engine import EngineClient, locate_engine

    exe = locate_engine()
    if exe is None:
        pytest.skip("no cfa4-cli engine built")
    src = tmp_path / "clip.mp4"
    subprocess.run(
        [str(FFMPEG), "-v", "error", "-f", "lavfi", "-i", "testsrc=size=64x48:rate=25", "-t", "1", "-c:v", "libx264", "-pix_fmt", "yuv420p", str(src)],
        check=True,
    )
    engine = EngineClient(exe)
    engine.start()
    try:
        win = FakeWindow()
        win.engine = engine  # type: ignore[assignment]
        d = StreamCopyDialog(win, None, win)
        d.source.setText(str(src))
        d.run_analyze()
        for _ in range(400):
            app.processEvents()
            if d._analysis is not None:
                break
            QtCore.QThread.msleep(20)
        assert d._analysis is not None
        d.set_ui_state({"guarantee": "compatible", "container": "ts", "output": str(tmp_path / "o.ts")})
        d.run_plan()
        for _ in range(400):
            app.processEvents()
            if d._plan is not None:
                break
            QtCore.QThread.msleep(20)
        assert d._plan and d._plan.get("executable") is True
        d.run_copy()
        for _ in range(400):
            app.processEvents()
            # the start reply and the job polls arrive asynchronously: wait for the final text
            if d.status.text() not in ("Done", "Copying…"):
                break
            QtCore.QThread.msleep(20)
        assert d.status.text().startswith("Done:"), d.status.text()
        assert (tmp_path / "o.ts").is_file()
    finally:
        engine.stop()


class DeferredEngine(FakeEngine):
    """Holds back the answers to `export.analyze` calls that carry `tracks` (a slow engine)."""

    def __init__(self) -> None:
        super().__init__()
        self.held: list[tuple[dict[str, Any], Any]] = []
        self.errors: list[Any] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "export.analyze" and params and "tracks" in params:
            self.calls.append((command, params))
            self.held.append((params, on_reply))
            self.errors.append(on_error)
            return 0
        return super().execute(command, params, on_reply, on_error)


def test_a_late_target_answer_for_an_old_selection_is_ignored(app: Any) -> None:
    w = FakeWindow()
    w.engine = DeferredEngine()
    d = StreamCopyDialog(w, None, w)
    d.source.setText("/m/clip.mp4")
    d.run_analyze()
    assert d.selected_tracks() == [0, 1]
    first = d.tracks.item(1)
    assert first is not None
    first.setCheckState(QtCore.Qt.CheckState.Unchecked)  # asks for tracks [0]
    first.setCheckState(QtCore.Qt.CheckState.Checked)  # asks for tracks [0, 1]
    held = w.engine.held
    assert [p["tracks"] for p, _ in held] == [[0], [0, 1]]
    open_everything = {"targets": [{"guarantee": "bit-exact", "container": c, "allowed": True} for c in ("mp4", "mov", "mkv", "webm", "ts", "m2ts")]}
    held[0][1](open_everything, None)  # the answer for the old selection arrives late
    model = d.container.model()
    enabled = {str(d.container.itemData(i)): model.item(i).isEnabled() for i in range(d.container.count())}  # type: ignore[attr-defined]
    assert enabled["webm"] is False, "the stale matrix must not be applied"
    held[1][1](open_everything, None)  # the answer for the current selection
    enabled = {str(d.container.itemData(i)): model.item(i).isEnabled() for i in range(d.container.count())}  # type: ignore[attr-defined]
    assert enabled["webm"] is True
    w.close()
    w.deleteLater()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def test_a_failed_target_analysis_does_not_forget_a_running_copy(app: Any) -> None:
    w = FakeWindow()
    w.engine = DeferredEngine()
    d = StreamCopyDialog(w, None, w)
    d.source.setText("/m/clip.mp4")
    d.run_analyze()
    item = d.tracks.item(1)
    assert item is not None
    item.setCheckState(QtCore.Qt.CheckState.Unchecked)  # asks for tracks [0]
    d._job = 7  # the copy started meanwhile
    w.engine.errors[-1]("engine said no")  # the targets-only analysis fails
    assert d._job == 7, "the running copy must stay tracked"
    assert d.status.text() == "engine said no"
    w.close()
    w.deleteLater()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def test_a_failed_copy_still_asks_for_the_targets_of_a_selection_changed_meanwhile(app: Any) -> None:
    w = FakeWindow()
    w.engine = DeferredEngine()
    d = StreamCopyDialog(w, None, w)
    d.source.setText("/m/clip.mp4")
    d.run_analyze()
    d._job = 7  # a copy is running
    item = d.tracks.item(1)
    assert item is not None
    item.setCheckState(QtCore.Qt.CheckState.Unchecked)  # the selection changes meanwhile
    assert d._targets_stale is True
    asked = len(w.engine.held)
    d._failed("jobs.list failed")  # the job poll fails: the copy is no longer followed
    assert d._targets_stale is False
    assert len(w.engine.held) == asked + 1, "the targets of the new selection are asked for"
    assert w.engine.held[-1][0]["tracks"] == [0]
    w.close()
    w.deleteLater()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


class SourceDeferredEngine(FakeEngine):
    """Holds back the answer to the first-pass `export.analyze` (no `tracks`): a slow engine."""

    def __init__(self) -> None:
        super().__init__()
        self.held: list[tuple[dict[str, Any], Any]] = []
        self.held_errors: list[Any] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        if command == "export.analyze" and params and "tracks" not in params:
            self.calls.append((command, params))
            self.held.append((params, on_reply))
            self.held_errors.append(on_error)
            return 0
        return super().execute(command, params, on_reply, on_error)


def test_a_late_analysis_is_ignored_when_the_source_went_away_and_came_back(app: Any) -> None:
    w = FakeWindow()
    w.engine = SourceDeferredEngine()
    d = StreamCopyDialog(w, None, w)
    d.source.setText("/m/a.mp4")
    d.run_analyze()
    d.source.setText("/m/b.mp4")
    d.source.setText("/m/a.mp4")  # A -> B -> A: the first answer is for a request that was retired
    d.run_analyze()
    assert len(w.engine.held) == 2
    w.engine.held[0][1]({"tracks": [{"track": 0, "kind": "video", "codec": "avc", "samples": 3}]}, None)
    assert d.tracks.count() == 0 and d.ui_state()["analyzed"] is False
    assert d.status.text() == "Analyzing…", "the newer analysis keeps its status"
    w.engine.held_errors[0]("old analysis failed")  # a late error of the retired request
    assert d.status.text() == "Analyzing…", "a retired analysis's error must not overwrite it"
    w.engine.held[1][1]({"tracks": [{"track": 0, "kind": "video", "codec": "avc", "samples": 3}]}, None)
    assert d.tracks.count() == 1 and d.ui_state()["analyzed"] is True
    w.close()
    w.deleteLater()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)


def test_a_late_analysis_for_an_old_source_is_ignored(app: Any) -> None:
    w = FakeWindow()
    w.engine = SourceDeferredEngine()
    d = StreamCopyDialog(w, None, w)
    d.source.setText("/m/old.mp4")
    d.run_analyze()
    d.source.setText("/m/new.mp4")  # the source changes while the engine is still analysing the old one
    assert len(w.engine.held) == 1
    w.engine.held[0][1]({"tracks": [{"track": 0, "kind": "video", "codec": "avc", "samples": 3}]}, None)
    assert d.tracks.count() == 0, "the tracks of the old source must not appear for the new one"
    assert d.ui_state()["analyzed"] is False
    w.close()
    w.deleteLater()
    app.sendPostedEvents(None, QtCore.QEvent.Type.DeferredDelete)
