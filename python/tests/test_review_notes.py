"""CFA4-FINAL-PLAN F4 (W-1): the Review Notes panel lists the engine's Tacks and asks for changes."""

from typing import Any

SEQUENCE = {"id": 7, "settings": {"frame_rate": {"num": 25, "den": 1}}}
TACK = {"id": 3, "kind": "question", "text": "too dark?", "start": 254_016_000_000, "end": 508_032_000_000, "stale": False}


class _Engine:
    """Answers ``tack.list`` with what the test put in."""

    running = True

    def __init__(self) -> None:
        self.tacks: list[dict[str, Any]] = [TACK]

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        assert (command, params) == ("tack.list", {"sequence": 7})
        on_reply({"sequence": 7, "tacks": self.tacks}, None)


def test_the_panel_lists_goes_to_adds_and_removes() -> None:
    from PySide6.QtWidgets import QApplication

    from cfa4_qt.panels.review_notes import ReviewNotesPanel

    app = QApplication.instance() or QApplication([])
    engine = _Engine()
    panel = ReviewNotesPanel(engine)  # type: ignore[arg-type]
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.show()
    panel.set_sequence(SEQUENCE)
    assert panel.list.count() == 1 and not panel.empty.isVisible()
    assert panel.list.item(0).text() == "00:00:01:00 – 00:00:02:00  Question: too dark?"
    assert not panel.add_button.isEnabled() and not panel.remove_button.isEnabled()

    panel.list.itemClicked.emit(panel.list.item(0))
    panel.text.setText("  fix the title ")
    panel.kind.setCurrentIndex(2)
    panel.add_button.click()
    panel.list.setCurrentRow(0)
    panel.remove_button.click()
    assert sent == [
        ("playhead.set", {"time": 254_016_000_000}),
        ("tack.add", {"text": "fix the title", "kind": "error"}),
        ("tack.remove", {"id": 3}),
    ]

    engine.tacks = [{**TACK, "stale": True}]
    panel.refresh()
    assert panel.list.item(0).text().endswith("(changed since the note was made)")
    panel.set_sequence(None)
    assert panel.list.count() == 0 and not panel.add_button.isEnabled()
    panel.close()
    app.processEvents()
