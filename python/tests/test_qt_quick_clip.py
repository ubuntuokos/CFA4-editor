"""Quick Clip F1 (CFA4-CFA3-CREATIVE-001 0.4 §2): the quick mode of the Qt GUI.

The model tests need no Qt (they run in the plain Python job): a hostile ``quickClip.state`` reply
gives an empty state, the clip swap keeps the pair's span, and ``--quick-clip`` files become the
right engine request. The window tests drive ``QuickClipWindow`` offscreen against a recording
stand-in for the editor's window and engine: which engine commands the buttons send, the borrowed
Program monitor, the safe zone, and that every interactive widget has a ``quickClip.*`` id.
"""

from __future__ import annotations

import os
from typing import Any

import pytest

from cfa4_qt.__main__ import main
from cfa4_qt.quick_clip.model import (
    ASPECTS,
    STEP_LABELS,
    TICKS_PER_SECOND,
    Clip,
    QuickState,
    clip_at,
    launch_request,
    parse_state,
    seconds_label,
    swap_moves,
)

S = TICKS_PER_SECOND


def reply(**extra: Any) -> dict[str, Any]:
    base: dict[str, Any] = {
        "mode": "quickClip",
        "sequence": 7,
        "name": "Talk (9×16)",
        "width": 1080,
        "height": 1920,
        "aspect": "9:16",
        "duration": 5 * S,
        "clips": [
            {"clip": 21, "item": 3, "name": "b", "start": 2 * S, "duration": 3 * S},
            {"clip": 20, "item": 3, "name": "a", "start": 0, "duration": 2 * S},
        ],
        "steps": [
            {"id": "trim", "enabled": True},
            {"id": "captions", "enabled": False},
            {"id": "audio", "enabled": False},
            {"id": "export", "enabled": True},
        ],
        "aspects": list(ASPECTS),
    }
    base.update(extra)
    return base


# ----- model (no Qt) -----
def test_a_state_reply_is_read_in_timeline_order() -> None:
    st = parse_state(reply())
    assert st.sequence == 7 and st.mode == "quickClip" and st.aspect == "9:16"
    assert (st.width, st.height, st.duration) == (1080, 1920, 5 * S)
    assert [c.clip for c in st.clips] == [20, 21]
    assert st.step_enabled("trim") and st.step_enabled("export")
    assert not st.step_enabled("captions") and not st.step_enabled("audio")
    assert list(STEP_LABELS) == ["trim", "captions", "audio", "export"]


@pytest.mark.parametrize(
    "bad",
    [
        None,
        [],
        "x",
        42,
        {"clips": "x", "steps": 5, "sequence": True, "width": -3, "aspect": "2:1", "mode": "evil"},
        {
            "clips": [
                None,
                {"clip": "1"},
                {"clip": 1, "item": 1, "start": 0, "duration": -5},
                {"clip": True, "item": 1, "start": 0, "duration": 1},
            ]
        },
        {"steps": [{"id": "rm -rf", "enabled": True}, "trim"]},
    ],
)
def test_a_malformed_reply_gives_an_empty_state_never_an_error(bad: Any) -> None:
    st = parse_state(bad)
    assert st.sequence is None and st.clips == () and st.aspect is None and st.mode == "editor"
    assert st.width >= 0 and st.duration >= 0
    assert st.step_enabled("trim") and not st.step_enabled("captions"), "the F1 defaults"


def test_swapping_neighbours_keeps_the_pair_span_and_gaps() -> None:
    clips = (Clip(1, 9, "a", 0, 2 * S), Clip(2, 9, "b", 3 * S, 4 * S), Clip(3, 9, "c", 7 * S, S))
    # b earlier: b starts at 0, a ends where b ended (7 s); the 1 s gap stays between them
    assert swap_moves(clips, 1, -1) == [
        {"clip": 2, "track": "V1", "time": 0},
        {"clip": 1, "track": "V1", "time": 5 * S},
    ]
    # the same pair from the other side
    assert swap_moves(clips, 0, 1) == swap_moves(clips, 1, -1)
    assert swap_moves(clips, 2, 1) is None
    assert swap_moves(clips, 0, -1) is None
    assert swap_moves(clips, 5, -1) is None
    assert swap_moves(clips, 1, 2) is None
    assert swap_moves((), 0, 1) is None


def test_the_clip_under_the_playhead() -> None:
    clips = (Clip(1, 9, "a", 0, 2 * S), Clip(2, 9, "b", 2 * S, 2 * S))
    assert clip_at(clips, 0) == 0
    assert clip_at(clips, 2 * S) == 1, "a clip's end belongs to the next one"
    assert clip_at(clips, 4 * S) is None
    assert clip_at(clips, -1) is None
    assert seconds_label(int(2.5 * S)) == "2.5 s"
    assert seconds_label(-5) == "0.0 s"


def test_quick_clip_launch_files_become_one_engine_request() -> None:
    assert launch_request([]) == ("quickClip.open", {})
    assert launch_request(["/p/cut.fcproj"]) == ("quickClip.open", {}), "the engine opened the project at start"
    assert launch_request(["/m/a.mp4", "/p/CUT.FCPROJ", "/m/b.mov"]) == (
        "quickClip.newFromMedia",
        {"paths": ["/m/a.mp4", "/m/b.mov"]},
    )
    assert launch_request([""]) == ("quickClip.open", {})


def test_the_quick_clip_flag_is_a_launch_option(capsys: pytest.CaptureFixture[str]) -> None:
    with pytest.raises(SystemExit) as exit_:
        main(["--quick-clip", "--help"])
    assert exit_.value.code == 0
    assert "--quick-clip" in capsys.readouterr().out


# ----- the window (offscreen Qt) -----
class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.sent: list[tuple[str, dict[str, Any]]] = []
        self.replies: dict[str, Any] = {}

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.sent.append((command, dict(params)))
        if command in self.replies and on_reply is not None:
            on_reply(self.replies[command], None)


class FakeHost:
    def __init__(self, monitor: Any) -> None:
        self.engine = FakeEngine()
        self.monitor = monitor
        self.zone: str | None = None
        self.playhead = 0
        self.calls: list[str] = []
        self.placed: list[tuple[list[str], int, Any]] = []

    def borrow_program_monitor(self) -> Any:
        self.calls.append("borrow")
        m, self.monitor = self.monitor, None
        return m

    def return_program_monitor(self, monitor: Any) -> None:
        self.calls.append("return")
        self.monitor = monitor

    def set_program_safe_zone(self, zone: str) -> None:
        self.zone = zone

    def program_playhead(self) -> int:
        return self.playhead

    def open_quick_export_at(self, at: Any) -> None:
        self.calls.append("quickExport")

    def place_files(self, paths: list[str], time: int, track: Any) -> None:
        self.placed.append((paths, time, track))

    def leave_quick_clip(self) -> None:
        self.calls.append("leave")

    def schedule_refresh(self) -> None:
        self.calls.append("refresh")

    def quit_from_quick_clip(self) -> None:
        self.calls.append("quit")


def last(host: FakeHost) -> Any:
    """The engine request sent last (Any: each assertion compares it with another shape)."""
    return host.engine.sent[-1]


@pytest.fixture
def qt() -> Any:
    pytest.importorskip("PySide6")
    os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
    from PySide6.QtWidgets import QApplication

    app = QApplication.instance() or QApplication([])
    return app


def window(qt: Any) -> tuple[Any, FakeHost]:
    from PySide6.QtWidgets import QLabel

    from cfa4_qt.quick_clip.window import QuickClipWindow

    host = FakeHost(QLabel("program monitor"))
    host.engine.replies["quickClip.open"] = reply()
    host.engine.replies["quickClip.state"] = reply()
    w = QuickClipWindow(host)  # type: ignore[arg-type]
    return w, host


def test_entering_borrows_the_monitor_and_turns_the_safe_zone_on(qt: Any) -> None:
    w, host = window(qt)
    monitor = host.monitor
    w.enter()
    assert host.calls[0] == "borrow" and monitor.parent() is w.preview
    assert host.zone == "tiktok", "the safe zone is on by default"
    assert host.engine.sent[0] == ("quickClip.open", {})
    assert w.clips.count() == 2 and not w.drop_hint.isVisible()
    assert w.title.text().endswith("1080×1920")
    assert w.aspect.currentData() == "9:16"
    w.give_back_monitor()
    assert host.monitor is monitor and "return" in host.calls
    w.close_for_quit()


def test_the_trim_step_sends_the_existing_timeline_commands(qt: Any) -> None:
    w, host = window(qt)
    w.enter()
    host.engine.sent.clear()
    assert not w.delete_button.isEnabled(), "nothing chosen yet"
    w.clips.setCurrentRow(1)
    assert ("timeline.select", {"clips": [21]}) in host.engine.sent
    assert ("playhead.set", {"time": 2 * S}) in host.engine.sent
    assert w.delete_button.isEnabled() and w.earlier_button.isEnabled() and not w.later_button.isEnabled()
    w.move_clip(-1)
    assert last(host) == (
        "timeline.move",
        {"moves": [{"clip": 21, "track": "V1", "time": 0}, {"clip": 20, "track": "V1", "time": 3 * S}]},
    )
    w.delete_clip()
    assert last(host) == ("edit.rippleDelete", {"clips": [21]})
    host.playhead = 3 * S
    w.cut()
    assert last(host) == ("sequence.addEdit", {"time": 3 * S})
    host.playhead = 99 * S
    n = len(host.engine.sent)
    w.cut()
    assert len(host.engine.sent) == n, "no cut outside the clips"
    assert w.status.text()
    w.close_for_quit()


def test_aspect_export_drop_and_leaving(qt: Any) -> None:
    w, host = window(qt)
    w.enter()
    host.engine.sent.clear()
    w.aspect.setCurrentIndex(w.aspect.findData("1:1"))
    w._aspect_chosen(w.aspect.currentIndex())
    assert last(host) == ("quickClip.open", {"aspect": "1:1"})
    host.engine.replies["sequence.checkDelivery"] = {"issues": [{"kind": "gap"}]}
    w.zone.setCurrentIndex(w.zone.findData("reels"))
    w.check_and_export()
    assert ("sequence.checkDelivery", {"zone": "reels"}) in host.engine.sent
    assert "quickExport" in host.calls and "1" in w.check_result.text()
    # files dropped on a quick clip with clips go to its end; on an empty one they make a new one
    w.load(["/m/c.mp4"])
    assert host.placed == [(["/m/c.mp4"], 5 * S, "V1")]
    w.show_state(QuickState())
    w.load(["/m/d.mp4"])
    assert last(host)[0] == "quickClip.newFromMedia"
    assert last(host)[1]["paths"] == ["/m/d.mp4"]
    host.engine.replies["quickClip.openInEditor"] = {"sequence": 7, "mode": "editor"}
    w.open_in_editor()
    assert "leave" in host.calls
    w.close()  # the user closing the window quits through the editor
    assert host.calls[-1] == "quit"
    w.close_for_quit()


def test_errors_are_shown_and_the_window_goes_on(qt: Any) -> None:
    from PySide6.QtWidgets import QLabel

    from cfa4_qt.quick_clip.window import QuickClipWindow

    host = FakeHost(QLabel())

    def failing(command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        host.engine.sent.append((command, params))
        if on_error is not None:
            on_error("none of the files is a picture or sound file the quick mode can use")

    host.engine.execute = failing  # type: ignore[method-assign]
    w = QuickClipWindow(host)  # type: ignore[arg-type]
    w.enter(("quickClip.newFromMedia", {"paths": ["/x/broken.mov"]}))
    assert "picture or sound" in w.status.text()
    assert w.drop_hint.isVisible() and w.clips.count() == 0
    assert not w.check_button.isEnabled() and not w.editor_button.isEnabled()
    w.close_for_quit()


def test_every_interactive_widget_has_a_quick_clip_automation_id(qt: Any) -> None:
    from PySide6.QtWidgets import QAbstractButton, QComboBox, QListWidget

    w, _host = window(qt)
    widgets = [x for x in w.findChildren(QAbstractButton) + w.findChildren(QComboBox) + w.findChildren(QListWidget)]
    assert len(widgets) >= 10
    for x in widgets:
        assert x.objectName().startswith("quickClip."), (type(x).__name__, x.objectName())
    w.close_for_quit()
