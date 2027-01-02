"""Quick Clip F1, F2 captions, F3 clip suggestions and F4 Fit-to-Clip (CFA4-CFA3-CREATIVE-001 0.4 §2–§5): the
quick mode of the Qt GUI.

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
    ACTIVITY_LABELS,
    ASPECTS,
    CAPTION_STYLES,
    DUB_ORIGINAL,
    FIT_MODES,
    SPLIT_LAYOUTS,
    STEP_LABELS,
    SUGGEST_LENGTHS,
    TICKS_PER_SECOND,
    Activity,
    CaptionLine,
    VariantRow,
    Clip,
    QuickState,
    apply_suggestion_request,
    caption_text_request,
    captions_request,
    clip_at,
    dub_request,
    face_model_plan,
    fit_request,
    launch_request,
    parse_captions,
    parse_dub,
    parse_narrations,
    parse_state,
    parse_suggestions,
    parse_template,
    parse_variants,
    parse_voices,
    replace_shot_request,
    seconds_label,
    split_request,
    suggest_request,
    swap_moves,
    template_request,
    MAX_STICKER_TEXT,
    reveal_request,
    sticker_request,
    variants_request,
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
    assert all(st.step_enabled(x) for x in STEP_LABELS), "every step is live since F2"


CAPTIONS: dict[str, Any] = {
    "track": 90,
    "style": "boxed",
    "count": 2,
    "items": [
        {"caption": 92, "start": 2 * S, "duration": S, "text": "Second speaker\nhere."},
        {"caption": 91, "start": 0, "duration": S, "text": "Hello world."},
    ],
}


def test_captions_are_read_in_time_order_and_hostile_entries_left_out() -> None:
    track, style, lines = parse_captions(CAPTIONS)
    assert (track, style) == (90, "boxed")
    assert [c.caption for c in lines] == [91, 92]
    st = parse_state(reply(captions=CAPTIONS))
    assert st.caption_track == 90 and st.caption_style == "boxed" and len(st.captions) == 2
    hostile = {
        "track": 90,
        "style": "comic",
        "items": [
            None,
            "x",
            {"caption": "1"},
            {"caption": 1, "start": 0, "duration": -1, "text": "a"},
            {"caption": 2, "start": 0, "duration": 1, "text": 5},
            {"caption": 3, "start": 0, "duration": 1, "text": "ok"},
        ],
    }
    track, style, lines = parse_captions(hostile)
    assert track == 90 and style is None and [c.caption for c in lines] == [3]
    hostile_values: list[Any] = [None, [], "x", {"track": "90"}, {"track": True, "items": CAPTIONS["items"]}]
    for bad in hostile_values:
        assert parse_captions(bad) == (None, None, ())
    assert parse_state(reply(captions=None)).caption_track is None


def test_caption_requests() -> None:
    assert list(CAPTION_STYLES) == ["bold", "boxed", "yellow"]
    assert captions_request("yellow") == ("quickClip.captions", {"style": "yellow"})
    assert captions_request("comic") == ("quickClip.captions", {"style": "bold"}), "an unknown style: the default"
    assert captions_request("boxed", "whisper-base") == (
        "quickClip.captions",
        {"style": "boxed", "model": "whisper-base"},
    )
    line = CaptionLine(91, 0, S, "Hello world.")
    assert caption_text_request(line, " Hello, world! ") == (
        "captions.setText",
        {"caption": 91, "text": "Hello, world!"},
    )
    assert caption_text_request(line, "Hello world.") is None, "unchanged"
    assert caption_text_request(line, "   ") is None, "deleting is the full editor's job"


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


NARRATION: dict[str, Any] = {
    "clip": 40,
    "track": "A2",
    "start": 0,
    "duration": 3 * S,
    "speechDuration": 3 * S,
    "text": "Hello there. And more.",
    "pace": 1.0,
    "target": 20,
    "targetDuration": 2 * S,
}


def test_narrations_are_read_and_hostile_entries_left_out() -> None:
    ns = parse_narrations(
        [
            NARRATION,
            {**NARRATION, "clip": 41, "start": -1, "target": None, "targetDuration": None},
            {**NARRATION, "clip": "x"},
            {**NARRATION, "pace": float("nan")},
            {**NARRATION, "pace": True},
            {**NARRATION, "duration": -3},
            "rm -rf",
            None,
        ]
    )
    assert [n.clip for n in ns] == [41, 40]
    assert not ns[1].fits, "3 s of speech does not fit a 2 s clip"
    assert not ns[0].fits and ns[0].target is None
    assert parse_narrations("x") == () and parse_narrations(None) == ()
    assert parse_state(reply(narrations=[NARRATION])).narrations[0].text == "Hello there. And more."


def test_fit_requests_never_carry_a_text_except_on_apply() -> None:
    (n,) = parse_narrations([NARRATION])
    assert list(FIT_MODES) == ["pace", "text", "video", "original"]
    for mode in FIT_MODES:
        assert fit_request(n, mode) == ("quickClip.fitToClip", {"clip": 40, "mode": mode, "target": 20})
    assert fit_request(n, "pace", "sneaky") == ("quickClip.fitToClip", {"clip": 40, "mode": "pace", "target": 20})
    assert fit_request(n, "text", "Hello there.") == (
        "quickClip.fitToClip",
        {"clip": 40, "mode": "text", "target": 20, "text": "Hello there."},
    )
    assert fit_request(n, "shout") is None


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

    def play_tts_preview(self) -> None:
        self.calls.append("playPreview")

    def play_program_range(self, start: int, end: int) -> None:
        self.calls.append(f"playRange {start} {end}")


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


def test_the_audio_step_fits_a_narration_and_applies_a_suggestion_only_on_apply(qt: Any) -> None:
    w, host = window(qt)
    state = reply(narrations=[NARRATION], steps=[{"id": x, "enabled": True} for x in STEP_LABELS])
    host.engine.replies["quickClip.open"] = state
    host.engine.replies["quickClip.state"] = state
    w.enter()
    assert w.narration.count() == 1 and w.fit_button.isEnabled()
    assert w.suggestion.isHidden() and w.apply_button.isHidden()
    # pace mode: one request, applied by the engine
    host.engine.replies["quickClip.fitToClip"] = {"applied": True, "mode": "pace"}
    w.fit_button.click()
    assert last(host) == ("quickClip.fitToClip", {"clip": 40, "mode": "pace", "target": 20})
    # text mode: a suggestion is shown, nothing is applied until Apply
    w.fit_mode.setCurrentIndex(w.fit_mode.findData("text"))
    host.engine.replies["quickClip.fitToClip"] = {
        "applied": False,
        "fits": True,
        "suggestion": "Hello there.",
        "speechDuration": S,
    }
    w.fit_button.click()
    assert last(host) == ("quickClip.fitToClip", {"clip": 40, "mode": "text", "target": 20})
    assert not w.suggestion.isHidden() and w.suggestion.toPlainText() == "Hello there."
    sent = len(host.engine.sent)
    # the user edits the suggestion, listens, then applies exactly what is in the box
    w.suggestion.setPlainText("Hello there, friend.")
    w.listen_button.click()
    assert host.engine.sent[sent] == ("tts.preview", {"clip": 40, "text": "Hello there, friend."})
    host.engine.replies["tts.preview"] = {"seconds": 1.0}
    w.listen_button.click()
    assert "playPreview" in host.calls
    host.engine.replies["quickClip.fitToClip"] = {"applied": True, "mode": "text"}
    w.apply_button.click()
    assert ("quickClip.fitToClip", {"clip": 40, "mode": "text", "target": 20, "text": "Hello there, friend."}) in (
        host.engine.sent
    )
    assert w.suggestion.isHidden()
    w.close_for_quit()


def test_add_narration_speaks_at_the_chosen_clip(qt: Any) -> None:
    w, host = window(qt)
    w.enter()
    w.add_narration_button.click()
    assert all(c != "tts.create" for c, _p in host.engine.sent), "no text: nothing sent"
    w.script.setPlainText("  Hello.  ")
    w.clips.setCurrentRow(1)
    w.add_narration_button.click()
    assert last(host) == ("tts.create", {"text": "Hello.", "time": 2 * S})
    w.close_for_quit()


MODELS: dict[str, Any] = {
    "available": True,
    "default": "whisper-base",
    "models": [{"id": "whisper-base", "name": "Whisper base", "license": "MIT", "size": 1, "installed": True}],
}


def test_the_captions_step_transcribes_captions_restyles_and_edits(qt: Any) -> None:
    w, host = window(qt)
    state = reply(captions=CAPTIONS, steps=[{"id": x, "enabled": True} for x in STEP_LABELS])
    host.engine.replies["transcript.models"] = MODELS
    host.engine.replies["quickClip.captions"] = {"track": 90, "captions": 2, "style": "bold", "transcribed": 1}
    w.enter()
    assert w.make_captions_button.isEnabled()
    assert w.caption_list.count() == 0
    # one button: the model record first, then the captions with the installed model
    w.caption_style.setCurrentIndex(w.caption_style.findData("bold"))
    w.make_captions_button.click()
    assert ("transcript.models", {}) in host.engine.sent
    assert ("quickClip.captions", {"style": "bold", "model": "whisper-base"}) in host.engine.sent
    assert "2" in w.captions_status.text()
    # the state lists the captions; the style follows the engine's
    host.engine.replies["quickClip.state"] = state
    w.show_state(parse_state(state))
    assert w.caption_list.count() == 2 and w.caption_style.currentData() == "boxed"
    assert "\n" not in w.caption_list.item(1).text(), "a two-line caption is shown on one line"
    # another style restyles the existing track
    w.caption_style.setCurrentIndex(w.caption_style.findData("yellow"))
    w._caption_style_chosen(w.caption_style.currentIndex())
    assert last(host) == ("quickClip.captionStyle", {"style": "yellow"})
    # choosing a caption moves the playhead and shows its text; Apply sends only a change
    w.caption_list.setCurrentRow(1)
    assert ("playhead.set", {"time": 2 * S}) in host.engine.sent
    assert w.caption_text.toPlainText() == "Second speaker\nhere."
    n = len(host.engine.sent)
    w.caption_apply_button.click()
    assert len(host.engine.sent) == n, "unchanged text: nothing sent"
    w.caption_text.setPlainText("Second speaker\nis here.")
    w.caption_apply_button.click()
    assert last(host) == ("captions.setText", {"caption": 92, "text": "Second speaker\nis here."})
    w.close_for_quit()


def test_without_an_installed_model_the_licence_dialog_comes_first(qt: Any) -> None:
    from cfa4_qt.human_only import HUMAN_ONLY_PROPERTY
    from cfa4_qt.speech_model_dialog import SpeechModelDialog

    w, host = window(qt)
    host.engine.replies["transcript.models"] = {
        **MODELS,
        "models": [{**MODELS["models"][0], "installed": False}],
    }
    w.enter()
    w.make_captions_button.click()
    assert not any(c == "quickClip.captions" for c, _p in host.engine.sent), "nothing runs before the licence"
    dialogs = w.findChildren(SpeechModelDialog)
    assert dialogs and not dialogs[-1].download.isEnabled(), "download only after accepting the licence"
    dialog = dialogs[-1]
    assert dialog.accept_licence.property(HUMAN_ONLY_PROPERTY) and dialog.download.property(HUMAN_ONLY_PROPERTY)
    person: list[str] = []
    host.engine.execute_human = lambda command, *_a, **_k: person.append(command)  # type: ignore[attr-defined]
    dialog.accept_licence.setChecked(True)
    dialog.download.click()
    assert person == ["transcript.downloadModel"], "the download goes through the user-gesture path"
    assert not any(c == "transcript.downloadModel" for c, _p in host.engine.sent)
    dialog.reject()
    w.close_for_quit()


def test_a_failed_transcription_is_shown_and_the_step_goes_on(qt: Any) -> None:
    w, host = window(qt)
    host.engine.replies["transcript.models"] = MODELS
    w.enter()
    real = host.engine.execute

    def failing(command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        if command == "quickClip.captions":
            host.engine.sent.append((command, params))
            on_error("no speech was found in the quick clip, so there is nothing to caption")
            return
        real(command, params, on_reply, on_error)

    host.engine.execute = failing  # type: ignore[method-assign]
    w.make_captions_button.click()
    assert "no speech" in w.captions_status.text() and "no speech" in w.status.text()
    assert w.make_captions_button.isEnabled(), "the user can try again"
    w.close_for_quit()


# ----- framing (F2): follow faces, split screen -----

FACE_MODEL = {
    "id": "yunet",
    "name": "YuNet face detector",
    "license": "BSD-3-Clause",
    "source": "https://github.com/ShiqiYu/libfacedetection.train",
    "size": 322_906,
    "installed": False,
    "detectorAvailable": True,
    "downloadAvailable": True,
}


def test_the_reframe_subject_is_read_and_hostile_values_left_out() -> None:
    assert parse_state(reply(reframeSubject="face")).reframe_subject == "face"
    assert parse_state(reply(reframeSubject="saliency")).reframe_subject == "saliency"
    bad: Any
    for bad in (None, "nose", 1, ["face"], {"face": True}):
        assert parse_state(reply(reframeSubject=bad)).reframe_subject is None


def test_split_and_face_model_requests() -> None:
    assert list(SPLIT_LAYOUTS) == ["stacked", "sideBySide"]
    assert split_request("stacked", None) == ("quickClip.splitScreen", {"layout": "stacked"})
    assert split_request("sideBySide", 21) == ("quickClip.splitScreen", {"layout": "sideBySide", "clips": [21]})
    assert split_request("diagonal", None)[1]["layout"] == "stacked", "an unknown layout falls back to the default"
    assert face_model_plan({**FACE_MODEL, "installed": True}) == "ready"
    assert face_model_plan(FACE_MODEL) == "download"
    assert face_model_plan({**FACE_MODEL, "downloadAvailable": False}) == "unavailable"
    assert face_model_plan({**FACE_MODEL, "detectorAvailable": False, "installed": True}) == "unavailable"
    hostile: tuple[Any, ...] = (None, [], "x", {"installed": "yes"})
    for bad_record in hostile:
        assert face_model_plan(bad_record) == "unavailable"


def test_follow_faces_with_an_installed_model_switches_the_subject(qt: Any) -> None:
    w, host = window(qt)
    host.engine.replies["quickClip.open"] = reply(reframeSubject="saliency")
    host.engine.replies["quickClip.state"] = reply(reframeSubject="saliency")
    host.engine.replies["face.model"] = {**FACE_MODEL, "installed": True}
    w.enter()
    assert w.follow_faces.isEnabled() and not w.follow_faces.isChecked()
    w.follow_faces.click()
    assert ("quickClip.reframeSubject", {"subject": "face"}) in host.engine.sent
    host.engine.replies["quickClip.state"] = reply(reframeSubject="face")
    w.refresh()
    assert w.follow_faces.isChecked()
    w.follow_faces.click()
    assert ("quickClip.reframeSubject", {"subject": "saliency"}) in host.engine.sent
    w.close_for_quit()


def test_follow_faces_without_the_model_asks_for_the_licence_first(qt: Any) -> None:
    from cfa4_qt.quick_clip.face_model_dialog import FaceModelDialog

    w, host = window(qt)
    host.engine.replies["quickClip.open"] = reply(reframeSubject="saliency")
    host.engine.replies["quickClip.state"] = reply(reframeSubject="saliency")
    host.engine.replies["face.model"] = FACE_MODEL
    w.enter()
    w.follow_faces.click()
    assert not any(c in ("quickClip.reframeSubject", "face.downloadModel") for c, _p in host.engine.sent), (
        "nothing before the licence"
    )
    dialog = w.findChildren(FaceModelDialog)[-1]
    assert dialog.objectName() == "faceModel" and dialog.download.objectName() == "faceModel.download"
    assert not dialog.download.isEnabled(), "download only after accepting the licence"
    assert "323 KB" in dialog.info.text() and "BSD-3-Clause" in dialog.info.text()
    dialog.accept_licence.setChecked(True)
    host.engine.replies["face.downloadModel"] = {"model": "yunet", "following": True}
    dialog.download.click()
    assert ("face.downloadModel", {"licenseAccepted": True}) in host.engine.sent
    sent = [c for c, _p in host.engine.sent]
    assert sent.index("quickClip.reframeSubject") > sent.index("face.downloadModel"), (
        "the subject switches after the download"
    )
    # a cancelled dialog leaves the box as the engine has it
    w2, host2 = window(qt)
    host2.engine.replies["quickClip.open"] = reply(reframeSubject="saliency")
    host2.engine.replies["face.model"] = FACE_MODEL
    w2.enter()
    w2.follow_faces.click()
    w2.findChildren(FaceModelDialog)[-1].reject()
    assert not w2.follow_faces.isChecked()
    assert not any(c == "quickClip.reframeSubject" for c, _p in host2.engine.sent)
    w.close_for_quit()
    w2.close_for_quit()


def test_follow_faces_in_a_build_without_face_detection_says_so(qt: Any) -> None:
    w, host = window(qt)
    host.engine.replies["quickClip.open"] = reply(reframeSubject="saliency")
    host.engine.replies["face.model"] = {**FACE_MODEL, "detectorAvailable": False}
    w.enter()
    w.follow_faces.click()
    assert ("quickClip.reframeSubject", {"subject": "face"}) in host.engine.sent
    assert "not available" in w.status.text()
    w.close_for_quit()


def test_split_screen_sends_the_chosen_clip_and_layout(qt: Any) -> None:
    w, host = window(qt)
    w.enter()
    assert w.split_button.isEnabled()
    w.split_button.click()
    assert ("quickClip.splitScreen", {"layout": "stacked"}) in host.engine.sent
    w.clips.setCurrentRow(0)
    w.split_layout.setCurrentIndex(1)
    w.split_button.click()
    assert ("quickClip.splitScreen", {"layout": "sideBySide", "clips": [20]}) in host.engine.sent
    # no Auto Reframe yet (a 16:9 quick clip of 16:9 footage): nothing to follow
    assert not w.follow_faces.isEnabled()
    w.close_for_quit()


# ----- clip suggestions (F3) -----

SUGGESTIONS: dict[str, Any] = {
    "sequence": 7,
    "length": 15 * S,
    "energy": True,
    "suggestions": [
        {
            "rank": 2,
            "start": 20 * S,
            "end": 34 * S,
            "duration": 14 * S,
            "score": 71,
            "text": "Second stretch.",
            "reasons": ["boundaries"],
            "keywordHits": [],
        },
        {
            "rank": 1,
            "start": 2 * S,
            "end": 17 * S,
            "duration": 15 * S,
            "score": 88,
            "text": "The best stretch.",
            "reasons": ["length", "keywords", "rm -rf"],
            "keywordHits": ["best"],
        },
        None,
        {"rank": 3, "start": 5 * S, "end": 5 * S, "score": 50},
        {"rank": 4, "start": -1, "end": 9, "score": 50},
        {"rank": True, "start": 1, "end": 9, "score": 50},
    ],
}


def test_suggestions_are_read_best_first_and_hostile_entries_left_out() -> None:
    found = parse_suggestions(SUGGESTIONS)
    assert [c.rank for c in found] == [1, 2]
    best = found[0]
    assert (best.start, best.end, best.duration, best.score) == (2 * S, 17 * S, 15 * S, 88)
    assert best.reasons == ("length", "keywords"), "an unknown reason code is left out"
    assert best.keyword_hits == ("best",)
    bads: tuple[Any, ...] = (None, [], "x", {"suggestions": "x"}, {"suggestions": [{"rank": 1}]})
    for bad in bads:
        assert parse_suggestions(bad) == ()
    assert parse_suggestions({"suggestions": [{"rank": 1, "start": 0, "end": 9, "score": 900}]})[0].score == 100


def test_suggestion_requests() -> None:
    assert SUGGEST_LENGTHS[0] == 30
    assert suggest_request(15, "") == ("quickClip.suggestClips", {"length": 15})
    assert suggest_request(7, "  ") == ("quickClip.suggestClips", {"length": 30}), "an unknown length: the default"
    assert suggest_request(60, "launch, price  launch,demo") == (
        "quickClip.suggestClips",
        {"length": 60, "keywords": ["launch", "price", "demo"]},
    )
    many = " ".join(f"k{i}" for i in range(50))
    assert len(suggest_request(30, many)[1]["keywords"]) == 32
    assert len(suggest_request(30, "x" * 500)[1]["keywords"][0]) == 64
    best = parse_suggestions(SUGGESTIONS)[0]
    assert apply_suggestion_request(best) == ("quickClip.applySuggestion", {"start": 2 * S, "end": 17 * S})


def test_find_clips_lists_plays_and_keeps_only_on_use(qt: Any) -> None:
    w, host = window(qt)
    host.engine.replies["quickClip.suggestClips"] = SUGGESTIONS
    w.enter()
    assert w.suggest_button.isEnabled() and not w.suggest_use_button.isEnabled()
    w.suggest_length.setCurrentIndex(w.suggest_length.findData(15))
    w.suggest_keywords.setText("best")
    w.suggest_button.click()
    assert last(host) == ("quickClip.suggestClips", {"length": 15, "keywords": ["best"]})
    assert not any(c == "transcript.generate" for c, _p in host.engine.sent), "already transcribed"
    assert w.suggest_list.count() == 2 and w.suggest_list.currentRow() == 0
    assert "88" in w.suggest_list.item(0).text() and "best" in w.suggest_list.item(0).text()
    # listing and playing change nothing: only Use sends an edit
    n = len(host.engine.sent)
    w.suggest_play_button.click()
    assert host.calls[-1] == f"playRange {2 * S} {17 * S}"
    assert len(host.engine.sent) == n
    host.engine.replies["quickClip.applySuggestion"] = reply(duration=15 * S)
    w.suggest_list.setCurrentRow(1)
    w.suggest_use_button.click()
    assert last(host) == ("quickClip.applySuggestion", {"start": 20 * S, "end": 34 * S})
    assert w.suggest_list.count() == 0 and "Undo" in w.suggest_status.text()
    w.close_for_quit()


def test_find_clips_transcribes_first_and_an_edit_makes_the_list_stale(qt: Any) -> None:
    w, host = window(qt)
    state = reply(untranscribed=[3])
    host.engine.replies["quickClip.open"] = state
    host.engine.replies["transcript.models"] = MODELS
    host.engine.replies["transcript.generate"] = {"items": [3]}
    host.engine.replies["quickClip.suggestClips"] = SUGGESTIONS
    w.enter()
    assert w.state.untranscribed == (3,)
    w.suggest_button.click()
    sent = [c for c, _p in host.engine.sent]
    assert sent.index("transcript.generate") < sent.index("quickClip.suggestClips")
    assert ("transcript.generate", {"items": [3], "model": "whisper-base"}) in host.engine.sent
    assert w.suggest_list.count() == 2
    # the quick clip changed length: the list goes
    w.show_state(parse_state(reply(duration=3 * S)))
    assert w.suggest_list.count() == 0 and not w.suggest_use_button.isEnabled()
    w.close_for_quit()


def test_a_failed_search_is_shown_and_the_step_goes_on(qt: Any) -> None:
    w, host = window(qt)
    w.enter()
    real = host.engine.execute

    def failing(command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        if command == "quickClip.suggestClips":
            host.engine.sent.append((command, params))
            on_error("the quick clip has no transcript yet")
            return
        real(command, params, on_reply, on_error)

    host.engine.execute = failing  # type: ignore[method-assign]
    w.suggest_button.click()
    assert "no transcript" in w.suggest_status.text() and "no transcript" in w.status.text()
    assert w.suggest_button.isEnabled()
    w.close_for_quit()


# ----- template from a reference video (F3) -----


def test_template_state_and_requests() -> None:
    assert parse_state(reply()).template_shots is None
    st = parse_state(reply(template={"shots": [21, "x", -4, True, 20], "count": 2}))
    assert st.template_shots == (21, 20)
    bads: tuple[Any, ...] = (None, 5, [], {"shots": "x"}, {"count": 3})
    for bad in bads:
        assert parse_template(bad) is None
    assert template_request("", "9:16") is None
    assert template_request("/m/ref.mp4", "9:16") == (
        "quickClip.templateFromReference",
        {"path": "/m/ref.mp4", "aspect": "9:16"},
    )
    assert template_request("/m/ref.mp4", "2:1") == ("quickClip.templateFromReference", {"path": "/m/ref.mp4"})
    assert replace_shot_request(None, "/m/mine.mp4") is None
    assert replace_shot_request(21, "") is None
    assert replace_shot_request(21, "/m/mine.mp4") == ("quickClip.replaceShot", {"clip": 21, "path": "/m/mine.mp4"})


def test_template_from_reference_and_replace_shot(qt: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    from PySide6.QtWidgets import QFileDialog

    w, host = window(qt)
    w.enter()
    assert w.replace_shot_button.isHidden(), "only a template has shots to replace"
    picked = ["/m/ref.mp4"]
    monkeypatch.setattr(QFileDialog, "getOpenFileName", lambda *_a, **_k: (picked[0], ""))
    template = reply(template={"shots": [20, 21], "count": 2})
    host.engine.replies["quickClip.templateFromReference"] = {**template, "template": {"shots": 2, "beats": 0}}
    host.engine.replies["quickClip.state"] = template
    w.template_button.click()
    assert ("quickClip.templateFromReference", {"path": "/m/ref.mp4", "aspect": "9:16"}) in host.engine.sent
    assert "2" in w.status.text()
    w.show_state(parse_state(template))
    assert not w.replace_shot_button.isHidden() and not w.replace_shot_button.isEnabled(), "choose a shot first"
    w.clips.setCurrentRow(1)
    assert w.replace_shot_button.isEnabled()
    picked[0] = "/m/mine.mp4"
    w.replace_shot_button.click()
    assert last(host) == ("quickClip.replaceShot", {"clip": 21, "path": "/m/mine.mp4"})
    # a cancelled file dialog sends nothing
    picked[0] = ""
    n = len(host.engine.sent)
    w.replace_shot_button.click()
    w.template_button.click()
    assert len(host.engine.sent) == n
    w.close_for_quit()


def test_dub_state_voices_and_requests() -> None:
    st = parse_state(reply())
    assert st.dub is None and st.dub_languages == ()
    st = parse_state(
        reply(
            dub={"track": 40, "voice": "basic-female", "language": "en", "clips": 3},
            dubLanguages=["en", "HU", "x y", 5, "de"],
        )
    )
    assert st.dub is not None and (st.dub.track, st.dub.voice, st.dub.language, st.dub.clips) == (
        40,
        "basic-female",
        "en",
        3,
    )
    assert st.dub_languages == ("en", "de"), "only language codes"
    bads: tuple[Any, ...] = (
        None,
        5,
        {},
        {"track": "x", "voice": "v", "language": "en", "clips": 1},
        {"track": 1, "clips": -1},
    )
    for bad in bads:
        assert parse_dub(bad) is None
    voices = parse_voices(
        {
            "voices": [
                {"id": "basic-female", "name": "Basic", "language": "en-US", "installed": True},
                {"id": "af_heart", "name": "Heart", "language": "en-US", "installed": False},
                {"id": "", "name": "x", "language": "en"},
                "junk",
            ]
        }
    )
    assert [(v.id, v.installed) for v in voices] == [("basic-female", True), ("af_heart", False)]
    assert parse_voices(None) == ()
    assert list(DUB_ORIGINAL) == ["lower", "mute", "keep"], "lowering the original voice is the default"
    assert dub_request(None, None, "lower") == ("quickClip.dub", {"original": "lower"})
    assert dub_request("af_heart", "en", "mute") == (
        "quickClip.dub",
        {"original": "mute", "voice": "af_heart", "language": "en"},
    )
    assert dub_request(None, None, "loud") is None
    assert dub_request(None, "english!", "keep") is None


def test_quick_dub_button(qt: Any) -> None:
    w, host = window(qt)
    host.engine.replies["tts.voices"] = {
        "defaultVoice": "basic-female",
        "voices": [
            {"id": "basic-male", "name": "Basic Male", "language": "en-US", "installed": True},
            {"id": "basic-female", "name": "Basic Female", "language": "en-US", "installed": True},
            {"id": "af_heart", "name": "Heart", "language": "en-US", "installed": False},
        ],
    }
    w.enter()
    assert w.dub_voice.count() == 2, "only installed voices: no cloning, no missing download"
    assert w.dub_voice.currentData() == "basic-female"
    assert not w.dub_language.isEnabled(), "no translation engine: the transcript's language only"
    assert w.dub_language.toolTip()
    assert w.dub_button.isEnabled()
    # a quick clip still to transcribe: say so, send nothing
    w.show_state(parse_state(reply(untranscribed=[3])))
    n = len(host.engine.sent)
    w.dub_button.click()
    assert len(host.engine.sent) == n
    assert w.dub_status.text()
    # transcribed: the dub runs with the chosen voice and original handling
    w.show_state(parse_state(reply(dubLanguages=["en"])))
    assert w.dub_language.isEnabled()
    w.dub_original.setCurrentIndex(1)
    w.dub_language.setCurrentIndex(1)
    host.engine.replies["quickClip.dub"] = reply(
        dubbed={"segments": [{"clip": 1}, {"clip": 2}], "overflow": [2]},
        dub={"track": 40, "voice": "basic-female", "language": "en", "clips": 2},
    )
    w.dub_button.click()
    assert ("quickClip.dub", {"original": "mute", "voice": "basic-female", "language": "en"}) in host.engine.sent
    assert "2" in w.dub_status.text() and "1" in w.dub_status.text(), w.dub_status.text()
    assert w.dub_button.isEnabled(), "ready for another run"
    w.close_for_quit()


def test_activity_shows_running_work_before_an_error() -> None:
    a = Activity()
    assert a.state == "" and set(ACTIVITY_LABELS) == {"transcribing", "generating", "error"}
    a.start("generating")
    a.start("transcribing")
    assert a.state == "transcribing", "transcription first"
    a.finish("transcribing", "no speech model")
    assert a.state == "generating", "a running job hides the error"
    a.finish("generating")
    assert a.state == "", "the later success clears it"
    a.start("generating")
    a.finish("generating", "the voice is not installed")
    assert a.state == "error" and a.error == "the voice is not installed"
    a.start("transcribing")
    assert a.state == "transcribing" and a.error is None, "a new job clears the error"
    # hostile use: unknown kinds and extra finishes never go negative or raise
    a.start("nonsense")
    a.finish("nonsense")
    a.finish("transcribing")
    a.finish("transcribing")
    assert a.running == {"transcribing": 0, "generating": 0} and a.state == ""
    a.fail("")
    assert a.state == "error", "an empty message is still an error"
    a.succeed()
    assert a.state == ""


def test_the_status_bar_shows_transcript_generating_and_error(qt: Any) -> None:
    w, host = window(qt)
    w.enter()
    label = w.activity_label
    assert label.objectName() == "quickClip.activity"
    assert label.property("activity") == "" and label.isHidden()
    held: dict[str, tuple[Any, Any]] = {}
    plain = host.engine.execute

    def holding(command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        if command in ("quickClip.captions", "quickClip.dub"):
            host.engine.sent.append((command, dict(params)))
            held[command] = (on_reply, on_error)
        else:
            plain(command, params, on_reply, on_error)

    host.engine.execute = holding  # type: ignore[method-assign]
    host.engine.replies["transcript.models"] = MODELS
    host.engine.replies["tts.voices"] = {
        "defaultVoice": "basic-female",
        "voices": [{"id": "basic-female", "name": "Basic Female", "language": "en-US", "installed": True}],
    }
    w.show_state(parse_state(reply()))
    w.make_captions()
    assert label.property("activity") == "transcribing" and label.text() and not label.isHidden()
    w.engine.execute("tts.voices", {}, on_reply=lambda r, _b: w._show_voices(r), on_error=lambda _m: None)
    w.quick_dub()
    assert label.property("activity") == "transcribing", "transcription shown first"
    on_reply, _on_error = held.pop("quickClip.captions")
    on_reply({"track": 90, "captions": 2, "style": "bold", "transcribed": 1}, None)
    assert label.property("activity") == "generating"
    _on_reply, on_error = held.pop("quickClip.dub")
    on_error("the voice speaks English; the transcript is Hungarian")
    assert label.property("activity") == "error"
    assert label.text() == ACTIVITY_LABELS["error"] and "Hungarian" in label.toolTip()
    # the next command that succeeds clears it
    host.engine.replies["quickClip.state"] = reply()
    w.run("quickClip.state", {})
    assert label.property("activity") == "" and label.isHidden()
    w.close_for_quit()


def test_variant_requests_and_state() -> None:
    assert variants_request([], True) is None
    assert variants_request([VariantRow()], True) is None, "a blank row asks for nothing"
    rows = [
        VariantRow(name=" A ", hook="Did you know?"),
        VariantRow(),
        VariantRow(cta="Follow", voice="basic-male", language="en", aspect="1:1"),
    ]
    assert variants_request(rows, False) == (
        "quickClip.variants",
        {
            "variants": [
                {"name": "A", "hook": "Did you know?"},
                {"cta": "Follow", "voice": "basic-male", "language": "en", "aspect": "1:1"},
            ],
            "export": False,
        },
    )
    assert variants_request([VariantRow(hook="x" * 301)], True) is None
    assert variants_request([VariantRow(aspect="2:3")], True) is None
    assert variants_request([VariantRow(language="EN!")], True) is None
    assert variants_request([VariantRow(hook="h")] * 21, True) is None
    assert (
        parse_variants([{"sequence": 7, "name": "Q – A"}, {"sequence": "x"}, 3, None])
        == parse_state(reply(variants=[{"sequence": 7, "name": "Q – A"}])).variants
    )
    assert parse_state(reply(variants="hostile")).variants == ()


def test_the_export_step_makes_variants_from_the_table(qt: Any) -> None:
    w, host = window(qt)
    host.engine.replies["tts.voices"] = {
        "defaultVoice": "basic-female",
        "voices": [{"id": "basic-male", "name": "Basic Male", "language": "en-US", "installed": True}],
    }
    w.enter()
    w.show_state(parse_state(reply()))
    assert not w.variant_button.isEnabled(), "an empty table"
    w.add_variant()
    w.add_variant()
    assert w.variant_table.rowCount() == 2 and w.variant_button.isEnabled()
    language = w.variant_table.cellWidget(0, 4)
    assert not language.isEnabled() and language.toolTip(), "no translation model: disabled, with the reason"
    voice = w.variant_table.cellWidget(1, 3)
    assert voice.count() == 2, "the clip's own sound, then the installed voices"
    w.variant_table.item(0, 1).setText("Did you know?")
    voice.setCurrentIndex(1)
    w.variant_table.cellWidget(1, 5).setCurrentIndex(2)
    host.engine.replies["quickClip.variants"] = reply(
        made=[{"sequence": 50}, {"sequence": 51}],
        variants=[{"sequence": 50, "name": "a"}, {"sequence": 51, "name": "b"}],
    )
    w.make_variants()
    assert (
        "quickClip.variants",
        {
            "variants": [{"hook": "Did you know?"}, {"voice": "basic-male", "aspect": ASPECTS[1]}],
            "export": True,
        },
    ) in host.engine.sent
    assert "2" in w.variant_status.text()
    assert w.activity_label.property("activity") == "", "the voice was made"
    # a removed row is gone; a blank table says what to fill in and sends nothing
    w.variant_table.setCurrentCell(0, 0)
    w.remove_variant()
    w.remove_variant()
    w.add_variant()
    n = len(host.engine.sent)
    w.make_variants()
    assert len(host.engine.sent) == n and w.variant_status.text()
    w.close_for_quit()


def test_reveal_and_sticker_requests() -> None:
    assert reveal_request("typewriter", False) == ("quickClip.reveal", {"preset": "typewriter", "onBeat": False})
    assert reveal_request("spin", True) == ("quickClip.reveal", {"preset": "wordByWord", "onBeat": True})
    assert sticker_request(" NEW! ", "bubble", "top") == (
        "quickClip.sticker",
        {"text": "NEW!", "style": "bubble", "position": "top"},
    )
    assert sticker_request("ok", "neon", "left") == (
        "quickClip.sticker",
        {"text": "ok", "style": "badge", "position": "center"},
    )
    for bad in ["", "   ", "x" * (MAX_STICKER_TEXT + 1), "a\nb", "a\x00b"]:
        assert sticker_request(bad, "badge", "center") is None, repr(bad)


def test_the_captions_step_reveals_texts_and_adds_stickers(qt: Any) -> None:
    w, host = window(qt)
    w.enter()
    w.show_state(parse_state(reply()))
    assert w.reveal_button.isEnabled()
    assert not w.sticker_button.isEnabled(), "no sticker text yet"
    w.sticker_text.setText("NEW!")
    assert w.sticker_button.isEnabled()
    w.sticker_style.setCurrentIndex(1)
    host.engine.replies["quickClip.sticker"] = reply()
    w.add_sticker()
    assert ("quickClip.sticker", {"text": "NEW!", "style": "bubble", "position": "center"}) in host.engine.sent
    host.engine.replies["quickClip.reveal"] = reply(
        revealed={"clips": [{"clip": 1, "delay": 0.5}, {"clip": 2, "delay": 0}], "beatsNote": None}
    )
    w.reveal_on_beat.setChecked(False)
    w.reveal_texts()
    assert ("quickClip.reveal", {"preset": "wordByWord", "onBeat": False}) in host.engine.sent
    assert "2" in w.reveal_status.text()
    w.close_for_quit()
