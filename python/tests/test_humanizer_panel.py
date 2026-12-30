"""CFA4-HUMANIZER-001 the Humanizer panel only calls engine commands; its Text tab, offers
Accept only for a rewrite the engine passed, and Reject leaves the project alone."""

from __future__ import annotations

import os
import time
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtWidgets  # noqa: E402

from cfa4_qt.panels.humanizer import HumanizerPanel, diff_html, hint_line  # noqa: E402
from cfa4_qt.panels.humanizer_check import CheckTab  # noqa: E402
from cfa4_qt.panels.humanizer_voice import VoiceTab, parse_lexicon  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        self.calls.append((command, params or {}))
        reply: Any = {}
        if command == "captions.list":
            reply = {"tracks": [{"captions": [{"id": 7, "text": "Ez 50% volt."}]}]}
        elif command == "humanize.text.verify":
            ok = "50%" in (params or {})["candidate"]
            reply = {"ok": ok, "violations": [] if ok else [{"change": "missing", "kind": "number", "value": "50%"}]}
        if on_reply:
            on_reply(reply, None)  # the real Engine passes the binary part too
        return 1


def test_accept_only_after_a_passing_check(app: Any) -> None:
    engine = FakeEngine()
    panel = HumanizerPanel(engine)
    panel.reload()
    panel.source_combo.setCurrentIndex(2)
    panel._source_picked(2)
    assert not panel.accept_button.isEnabled()

    panel.rewrite.setPlainText("Ez 50 volt.")
    panel.verify()
    assert not panel.accept_button.isEnabled()
    assert "50%" in panel.report.toPlainText()

    panel.rewrite.setPlainText("Ez bizony 50% volt.")
    panel.verify()
    assert panel.accept_button.isEnabled()
    panel.rewrite.setPlainText("Ez bizony 50% volt!")  # any edit needs a new check
    assert not panel.accept_button.isEnabled()

    panel.verify()
    panel.accept()
    applied = [p for c, p in engine.calls if c == "humanize.text.apply"]
    assert applied == [{"caption": 7, "text": "Ez bizony 50% volt!", "lang": "hu-HU"}]


def test_reject_changes_nothing_and_narration_goes_to_text_to_speech(app: Any) -> None:
    engine = FakeEngine()
    panel = HumanizerPanel(engine)
    panel.narration_text = lambda: "Ez 50% volt."
    sent: list[str] = []
    panel.to_narration.connect(sent.append)
    panel.source_combo.setCurrentIndex(1)
    panel._source_picked(1)
    panel.rewrite.setPlainText("Mást írtam 50% körül.")
    panel.reject()
    assert not [c for c, _p in engine.calls if c.endswith("apply")] and not sent

    panel.rewrite.setPlainText("Ez bizony 50% volt.")
    panel.verify()
    panel.accept()
    assert sent == ["Ez bizony 50% volt."]


def test_report_texts(app: Any) -> None:
    assert diff_html("a <b> c", "a d c") == "a <s>&lt;b&gt;</s> <u>d</u> c"
    assert "delve" in hint_line({"kind": "phrase", "value": "delve"})


def cell(tab: VoiceTab) -> QtWidgets.QTableWidgetItem:
    item = tab.table.item(0, 1)
    assert item is not None
    return item


def test_voice_tab_edits_the_plan_and_reads_the_lexicon(app: Any) -> None:
    assert parse_lexicon("SQL = ess cue ell\nno sign\n = x\n") == [{"written": "SQL", "spoken": "ess cue ell"}]
    engine = FakeEngine()
    tab = VoiceTab(engine)
    tab.source.setPlainText("Hello.")
    tab.plan()
    assert engine.calls[-1] == ("humanize.voice.plan", {"text": "Hello."})
    tab.show_plan({"phrases": [{"text": "Hello.", "lengthScale": 1.0, "pauseMs": 0}], "lexicon": []})
    cell(tab).setText("1,2")
    assert tab.current()["phrases"] == [{"text": "Hello.", "lengthScale": 1.2, "pauseMs": 0}]
    tab.save_take()
    cell(tab).setText("fast")
    tab._with_script(lambda _s: None)
    assert len(engine.calls) == 1, "a value that is not a number is not sent"
    tab._pick_take(0)
    assert cell(tab).text() == "1.20"


def test_real_engine_drives_the_tabs(app: Any) -> None:
    """Regression: the reply callbacks must take what the real EngineClient passes."""
    from cfa4_qt.engine import EngineClient, locate_engine

    exe = locate_engine()
    if exe is None:
        pytest.skip("no cfa4-cli engine built")
    engine = EngineClient(exe)
    engine.start()

    def wait(ready: Any) -> None:
        end = time.monotonic() + 30
        while not ready():
            assert time.monotonic() < end, "no reply from the engine"
            app.processEvents()
            time.sleep(0.01)

    try:
        engine.execute("file.openDemoProject", {})
        panel = HumanizerPanel(engine)
        panel.source.setPlainText("Ez 50% volt.")
        panel.rewrite.setPlainText("Ez 50% lett.")
        panel.verify()
        wait(panel.accept_button.isEnabled)
        panel.voice_tab.source.setPlainText("Hello there. Bye.")
        panel.voice_tab.plan()
        wait(lambda: panel.voice_tab.table.rowCount() == 2)
        engine.execute("tts.create", {"text": "Hello there.", "at": 0, "wait": True})
        panel.check_tab.run_checks()
        wait(lambda: panel.check_tab.tree.topLevelItemCount() == 1)
    finally:
        engine.stop()


def test_check_report_moves_the_playhead(app: Any) -> None:
    engine = FakeEngine()
    tab = CheckTab(engine)
    finding = {"check": "C1", "verdict": "drift", "message": "The captions follow the speech", "start": 42}
    tab.show_report({"clips": [{"clip": 3, "start": 7, "findings": [finding]}]})
    top = tab.tree.topLevelItem(0)
    assert top is not None
    row = top.child(0)
    assert row is not None
    tab._go(row, 0)
    assert engine.calls[-1] == ("playhead.set", {"time": 42})


def test_check_target_applies_to_one_clip_and_picture_tab_is_off(app: Any) -> None:
    engine = FakeEngine()
    tab = CheckTab(engine)
    tab.target.setValue(2.0)
    assert tab.params() == {}, "no narration known yet"
    tab.show_report({"clips": [{"clip": 3, "start": 0, "findings": []}]})
    assert tab.params() == {"clip": 3, "target": 2 * 254_016_000_000}
    panel = HumanizerPanel(FakeEngine())
    assert panel.tabs.count() == 4
    assert not panel.tabs.isTabEnabled(2)
