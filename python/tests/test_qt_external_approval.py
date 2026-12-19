"""The approval window of an external request (CFA4-VIDEO-EXTERNAL-SOURCES-001 F3.5): Cancel is the
default, there is no "always", the approve button waits for the GUI's own human path, and no widget
has an automation id (ADR 0017 §3)."""

from __future__ import annotations

import os
from typing import Any

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

import pytest

pytest.importorskip("PySide6")

from PySide6 import QtWidgets  # noqa: E402

from cfa4_qt.external_approval_dialog import ExternalApprovalDialog, open_pending_approval, rows, size_text  # noqa: E402

INFO: dict[str, Any] = {
    "request_id": "r1",
    "provider": "oembed:example",
    "provider_name": "Example",
    "purpose": "oembed",
    "url": "https://example.org/oembed?url=https%3A%2F%2Fexample.org%2Fv%2F1",
    "host": "example.org",
    "leaves_machine": ["url", "ip", "user_agent", "unknown"],
    "max_bytes": 1048576,
    "licence_note": "see the provider",
    "tos_source": "https://example.org/terms",
    "tos_date": "2026-12-01",
    "target": {"kind": "metadata_only"},
}


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


@pytest.fixture(autouse=True)
def _no_leftover_windows(app: Any) -> Any:
    """The other GUI tests look at the application's top-level widgets; leave none behind."""
    yield
    for w in QtWidgets.QApplication.topLevelWidgets():
        w.close()
        w.deleteLater()
    QtWidgets.QApplication.sendPostedEvents(None, 0)
    QtWidgets.QApplication.processEvents()


class FakeEngine:
    def __init__(self, pending: list[Any]) -> None:
        self.pending = pending
        self.calls: list[tuple[str, dict[str, Any]]] = []

    def execute(
        self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None
    ) -> int:
        self.calls.append((command, params or {}))
        if on_reply:
            on_reply({"pending": self.pending}, None)
        return 0


class Win(QtWidgets.QMainWindow):
    def __init__(self, pending: list[Any] | None = None, human: Any = None) -> None:
        super().__init__()
        self.engine = FakeEngine(pending if pending is not None else [])
        if human is not None:
            self.human_execute = human


def test_size_text() -> None:
    assert size_text(1048576) == "1 MiB"
    assert size_text(1536) == "1.5 KiB"
    assert size_text(12) == "12 B"
    assert size_text(None) == "" and size_text(-1) == "" and size_text(True) == ""


def test_rows_show_what_leaves_and_the_limit() -> None:
    labelled = dict(rows(INFO))
    assert "Example (oembed:example)" in labelled["Provider"]
    assert labelled["Address called"] == INFO["url"]
    assert "IP address" in labelled["Leaves this computer"]
    assert "unknown" not in labelled["Leaves this computer"]
    assert labelled["Leaves this computer"].count("\n") == 2
    assert labelled["Size limit"] == "1 MiB"
    assert "Size reported" not in labelled
    assert labelled["Target"] == "Only project metadata"
    file_info = {**INFO, "target": {"kind": "file", "path": "/tmp/x"}, "content_length": 2048}
    assert dict(rows(file_info))["Size reported"] == "2 KiB"
    assert "/tmp/x" in dict(rows(file_info))["Target"]
    assert rows({}) and all(isinstance(a, str) and isinstance(b, str) for a, b in rows({}))


def test_cancel_is_the_default_and_nothing_has_an_automation_id(app: Any) -> None:
    dlg = ExternalApprovalDialog(Win(), INFO)
    assert dlg.cancel.isDefault() and not dlg.approve.isDefault()
    assert not dlg.approve.autoDefault()
    assert dlg.objectName() == ""
    for w in dlg.findChildren(QtWidgets.QWidget):
        assert not w.objectName().startswith(("external", "dialog.")), w.objectName()
    texts = [b.text() for b in dlg.findChildren(QtWidgets.QPushButton)]
    assert not any("always" in t.lower() for t in texts)


def test_without_the_human_path_approve_is_disabled_and_cancel_only_closes(app: Any) -> None:
    win = Win()
    dlg = ExternalApprovalDialog(win, INFO)
    assert not dlg.approve.isEnabled()
    assert dlg.note.text()
    dlg.approve.click()
    assert dlg.decision is None
    dlg.cancel.click()
    assert dlg.decision is None  # the request stays waiting
    assert win.engine.calls == []  # nothing was sent to the engine


def test_with_the_human_path_a_decision_goes_through_it(app: Any) -> None:
    sent: list[tuple[str, dict[str, Any]]] = []

    def human(command: str, params: dict[str, Any], done: Any, failed: Any) -> None:
        sent.append((command, params))
        done({"requestId": params["requestId"]}, None)

    win = Win(human=human)
    dlg = ExternalApprovalDialog(win, INFO)
    assert dlg.approve.isEnabled()
    dlg.approve.click()
    assert dlg.decision == "approve"
    assert sent == [("external.approval.decide", {"requestId": "r1", "decision": "approve"})]
    assert win.engine.calls == []  # never through the shared entry point

    dlg2 = ExternalApprovalDialog(win, INFO)
    dlg2.cancel.click()
    assert dlg2.decision == "cancel"
    assert sent[1][1]["decision"] == "cancel"


def test_a_failed_decision_keeps_the_window_open(app: Any) -> None:
    def human(command: str, params: dict[str, Any], done: Any, failed: Any) -> None:
        failed("could not be logged")

    dlg = ExternalApprovalDialog(Win(human=human), INFO)
    dlg.approve.click()
    assert dlg.decision is None
    assert dlg.note.text() == "could not be logged"
    assert dlg.cancel.isEnabled()


def test_open_pending_approval_shows_the_first_waiting_request(app: Any) -> None:
    win = Win(pending=["garbage", INFO])
    dlg = open_pending_approval(win)
    assert dlg is not None and dlg.request_id == "r1"
    assert win.engine.calls == [("external.approval.list", {})]
    assert open_pending_approval(Win(pending=[])) is None
