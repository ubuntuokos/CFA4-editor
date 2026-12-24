"""CFA4-HUMANIZER-001 H1a: the Humanizer panel's Text tab only calls engine commands, offers
Accept only for a rewrite the engine passed, and Reject leaves the project alone."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtWidgets  # noqa: E402

from cfa4_qt.panels.humanizer import HumanizerPanel, diff_html, hint_line  # noqa: E402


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
        on_reply(reply)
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
