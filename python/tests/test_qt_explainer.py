"""The explainer script window (CFA4-EXPLAINER-VIDEO-001): preview first, then build or update."""

from __future__ import annotations

from typing import Any

import pytest

pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels.explainer import ExplainerDialog, scene_lines
from PySide6.QtCore import QEvent
from PySide6.QtWidgets import QApplication, QWidget

SCENE = {"id": "a", "start": 0, "duration": 254_016_000_000, "warnings": ["w"]}


class Engine:
    """Answers like the command: a video the sequence already has refuses a second build."""

    def __init__(self) -> None:
        self.built = False
        self.calls: list[tuple[str, bool]] = []

    def execute(self, command: str, params: dict[str, Any], on_reply: Any, on_error: Any) -> None:
        dry = bool(params.get("dryRun"))
        self.calls.append((command, dry))
        if (command == "explainer.build") == self.built:
            on_error("refused")
            return
        if not dry:
            self.built = True
        on_reply({"scenes": [SCENE]}, None)


def test_scene_lines_ignore_junk() -> None:
    assert scene_lines(None) == []
    assert scene_lines({"scenes": ["x", {"id": "a"}, SCENE]}) == ["a   0.00 s   +1.00 s   ⚠ w"]


def test_preview_picks_build_or_update() -> None:
    app = QApplication.instance() or QApplication([])
    parent, engine = QWidget(), Engine()
    messages: list[str] = []
    dialog = ExplainerDialog(parent, engine, messages.append)  # type: ignore[arg-type]
    assert not dialog.build_button.isEnabled() and not dialog.update_button.isEnabled()
    dialog.path.setText("list.json")
    dialog.preview()
    assert dialog.build_button.isEnabled() and not dialog.update_button.isEnabled()
    dialog.build_button.click()
    assert engine.calls[-1] == ("explainer.build", False)
    assert dialog.scenes.count() == 1 and messages
    assert dialog.update_button.isEnabled() and not dialog.build_button.isEnabled()
    dialog.preview()
    assert engine.calls[-1] == ("explainer.update", True)
    assert dialog.update_button.isEnabled()
    parent.deleteLater()
    app.processEvents()


class Busy(Engine):
    """A build that has not answered yet."""

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        if command == "explainer.cancel" or not params.get("dryRun"):
            self.calls.append((command, False))
            return
        super().execute(command, params, on_reply=on_reply, on_error=on_error)


def test_cancel_stops_a_running_build() -> None:
    app = QApplication.instance() or QApplication([])
    parent, engine = QWidget(), Busy()
    dialog = ExplainerDialog(parent, engine, lambda _m: None)  # type: ignore[arg-type]
    dialog.path.setText("list.json")
    dialog.preview()
    assert not dialog.cancel_button.isEnabled()
    dialog.build_button.click()
    dialog.cancel_button.click()
    assert engine.calls[-1] == ("explainer.cancel", False)
    assert not dialog.cancel_button.isEnabled()
    parent.deleteLater()
    app.processEvents()


class Slow(Engine):
    """Keeps every reply until the test delivers it."""

    def __init__(self) -> None:
        super().__init__()
        self.pending: list[Any] = []

    def execute(self, command: str, params: dict[str, Any], on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((command, bool(params.get("dryRun"))))
        self.pending.append(on_reply)


def test_closing_during_a_preview_cancels_it_and_drops_the_late_reply() -> None:
    app = QApplication.instance() or QApplication([])
    parent, engine = QWidget(), Slow()
    dialog = ExplainerDialog(parent, engine, lambda _m: None)  # type: ignore[arg-type]
    dialog.path.setText("list.json")
    dialog.preview()
    assert dialog.cancel_button.isEnabled()
    dialog.path.editingFinished.emit()  # the same path again: no second preview
    assert engine.calls == [("explainer.build", True)]
    dialog.reject()
    assert engine.calls[-1] == ("explainer.cancel", False)
    engine.pending[0]({"scenes": [SCENE]}, None)
    assert dialog.scenes.count() == 0 and not dialog.build_button.isEnabled()
    parent.deleteLater()
    app.sendPostedEvents(None, QEvent.Type.DeferredDelete)
    engine.pending[0]({"scenes": [SCENE]}, None)  # the window is gone: nothing to touch
