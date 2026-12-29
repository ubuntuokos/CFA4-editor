"""The Script panel (upstream #2726) against the real Rust engine."""

from __future__ import annotations

import os
from collections.abc import Callable, Iterator
from pathlib import Path
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtCore = pytest.importorskip("PySide6.QtCore")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.engine import EngineClient, locate_engine
from cfa4_qt.panels.script import ScriptPanel, script_items

REAL = locate_engine()


@pytest.fixture(scope="module")
def app() -> Iterator[Any]:
    yield QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def wait_until(app: Any, predicate: Callable[[], object], timeout_ms: int = 10_000) -> bool:
    timer = QtCore.QElapsedTimer()
    timer.start()
    while not predicate():
        if timer.elapsed() > timeout_ms:
            return False
        app.processEvents(QtCore.QEventLoop.ProcessEventsFlag.AllEvents, 20)
    return True


def test_script_items_reads_the_bin_tree() -> None:
    project = {"root": {"children": [
        {"item": 3, "type": "Script", "name": "a"}, {"item": 4, "type": "Movie", "name": "b"},
        {"id": 2, "name": "bin", "children": [{"item": 5, "type": "Script", "name": "c"}]},
    ]}}
    assert script_items(project) == [(3, "a"), (5, "c")]
    assert script_items(None) == []


@pytest.mark.skipif(REAL is None, reason="the engine is not built")
def test_import_edit_take_and_delete(app: Any, tmp_path: Path) -> None:
    assert REAL is not None
    engine = EngineClient(REAL, ["--data-dir", str(tmp_path / "data")])
    panel = ScriptPanel()
    failures: list[str] = []
    replies: list[object] = []
    revision = [0]

    def send(command: str, params: dict[str, Any]) -> None:
        engine.execute(command, params, on_reply=lambda r, _b: replies.append(r), on_error=failures.append)

    def refresh() -> None:
        revision[0] += 1
        done: list[object] = []
        engine.execute("project.inspect", {}, on_reply=lambda r, _b: done.append(r))
        assert wait_until(app, lambda: done)
        panel.set_project(done[0], revision[0])

    def run(action: Callable[[], object]) -> None:
        count = len(replies)
        action()
        assert wait_until(app, lambda: len(replies) > count or failures)
        assert not failures, failures
        refresh()

    try:
        engine.start()
        panel.attach(engine)
        panel.command.connect(send)
        panel.resize(900, 600)
        panel.show()
        run(lambda: send("file.newSequence", {"name": "s"}))
        run(lambda: panel.command.emit("script.importText", {"name": "scene", "text": "one\ntwo\nthree"}))
        assert wait_until(app, lambda: len(panel.lines()) == 3)
        assert panel.items == [(panel.item, "scene")]

        # Enter splits a row at the caret
        panel.canvas.begin_edit(0)
        assert panel.canvas.editor is not None
        panel.canvas.editor.setCursorPosition(1)
        run(panel.canvas._enter)
        assert wait_until(app, lambda: [line["text"] for line in panel.lines()] == ["o", "ne", "two", "three"])

        send("file.newBarsAndTone", {})
        assert wait_until(app, lambda: len(replies) >= 4 or failures)
        refresh()
        sources: list[int] = []
        engine.execute("project.inspect", {}, on_reply=lambda r, _b: sources.extend(
            c["item"] for c in r["root"]["children"] if "item" in c and c["type"] not in ("Script", "Sequence")))
        assert wait_until(app, lambda: sources)

        # a dropped clip covers the selected rows
        panel.select_row(1)
        panel.select_row(2, extend=True)
        row = panel.canvas.rows[1]
        run(lambda: panel.drop_sources(sources[:1], QtCore.QPoint(panel.canvas.text_width + 150, row.center().y())))
        assert wait_until(app, lambda: len(panel.canvas.candles) == 1)
        candle = panel.canvas.candles[0]
        assert candle.rows == (1, 2)
        assert panel.canvas.candle_at(candle.rect.center()) is candle
        assert panel.canvas.grab().width() > 0  # the lined page paints

        panel.pick(("take", candle.take["id"]))
        run(panel.delete_picked)
        assert wait_until(app, lambda: not panel.canvas.candles and not panel.slates())
    finally:
        panel.close()
        engine.stop()
