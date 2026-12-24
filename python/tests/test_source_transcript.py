"""The Text panel's Source view: the words of the Source monitor's clip mark its In and Out."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")


def test_source_words_set_marks_and_insert() -> None:
    from cfa4_qt.panels.text import TextPanel

    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    panel = TextPanel(None)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.command.connect(lambda c, p: sent.append((c, p)))
    panel.source_toggle.setChecked(True)
    panel.set_source({"item": 7})
    tab = panel.transcript
    words = [{"i": 0, "text": "one", "start": 0, "end": 10, "markIn": 0, "markOut": 8}, {"i": 1, "text": "two", "start": 11, "end": 20, "markIn": 8, "markOut": 16}]
    tab.set_data({"item": 7, "words": words, "paragraphs": [{"from": 0, "to": 1, "start": 0}]}, False)
    assert not tab.insert.isEnabled() and tab.extract.isHidden()
    tab.select(0)
    tab.select(1, extend=True)
    assert sent[-2:] == [("markers.markIn", {"target": "source", "time": 0}), ("markers.markOut", {"target": "source", "time": 16})]
    assert tab.insert.isEnabled()
    tab.insert.click()
    assert sent[-1] == ("source.insert", {})
    # a subclip is inserted whole, so words cannot pick a part of it
    sent.clear()
    tab.set_data({"item": 7, "subclip": True, "words": words, "paragraphs": []}, False)
    tab.select(1)
    assert sent == [] and not tab.insert.isEnabled()
    # back to the sequence view: the sequence commands return
    panel.source_toggle.setChecked(False)
    assert tab.insert.isHidden() and not tab.extract.isHidden()
    panel.close()
    app.processEvents()
