"""File ▸ Import External File… (CFA4-VIDEO-EXTERNAL-SOURCES-001 F4): the dialog only calls the
engine commands ``external.import`` and ``external.list``; a fake engine checks the requests."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtWidgets  # noqa: E402

from cfa4_qt.external_import_dialog import ExternalImportDialog, open_external_import  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.fail: str | None = None

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        self.calls.append((command, params or {}))
        if self.fail and command == "external.import":
            if on_error:
                on_error(self.fail)
            return 0
        reply: Any = {}
        if command == "external.import":
            reply = {"provider": "file:srt", "item": 5, "revision": 1}
        elif command == "external.list":
            reply = {
                "items": [
                    {
                        "item": 5,
                        "name": "Seq",
                        "records": [
                            {"record": {"provider": "file:srt", "revision": 1, "retrieval": {"file_name": "a.srt"}}}
                        ],
                    },
                    "garbage",
                    {"item": "x"},
                ]
            }
        if on_reply:
            on_reply(reply, None)
        return 0


class FakeWindow(QtWidgets.QMainWindow):
    def __init__(self) -> None:
        super().__init__()
        self.engine = FakeEngine()
        self.refreshes = 0
        self.selected = 7

    def schedule_refresh(self) -> None:
        self.refreshes += 1

    def selected_item(self) -> int | None:
        return self.selected


@pytest.fixture
def win(app: Any) -> Any:
    w = FakeWindow()
    yield w
    w.deleteLater()


def test_text_files_need_no_item_and_json_needs_one(win: Any) -> None:
    d = ExternalImportDialog(win, win)
    assert not d.run.isEnabled()
    d.set_ui_state({"path": "/x/talk.srt"})
    assert d.run.isEnabled()
    d.set_ui_state({"path": "/x/t.json"})
    assert not d.run.isEnabled()
    d.set_ui_state({"item": 7})
    assert d.run.isEnabled()


def test_import_sends_the_engine_command_and_lists_origins(win: Any) -> None:
    d = open_external_import(win)
    assert d.item.value() == 7, "the selected item is proposed"
    d.set_ui_state({"path": "/x/talk.srt"})
    d.run_import()
    assert win.engine.calls[0] == ("external.import", {"path": "/x/talk.srt", "item": 7})
    assert win.engine.calls[1][0] == "external.list"
    assert win.refreshes == 1
    state = d.ui_state()
    assert len(state["records"]) == 1 and "file:srt" in state["records"][0] and "a.srt" in state["records"][0]
    assert open_external_import(win) is d, "one dialog per window"


def test_an_engine_error_is_shown_and_nothing_else_runs(win: Any) -> None:
    win.engine.fail = "bad file"
    d = ExternalImportDialog(win, win)
    d.set_ui_state({"path": "/x/talk.srt"})
    d.run_import()
    assert d.ui_state()["status"] == "bad file"
    assert [c[0] for c in win.engine.calls] == ["external.import"]
    assert d.run.isEnabled(), "the user can try again"
