"""ADR 0017 (R5.12) Qt6 tests: control-channel refusal, gate lock, element hiding and human_execute."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")

from PySide6.QtWidgets import QApplication, QMainWindow, QPushButton  # noqa: E402

from cfa4_qt.commands import CommandRegistry  # noqa: E402
from cfa4_qt.control import ControlError, ControlServer  # noqa: E402
from cfa4_qt.engine import EngineClient  # noqa: E402
from cfa4_qt.external_approval_dialog import ExternalApprovalDialog  # noqa: E402
from cfa4_qt.main_window import MainWindow  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QApplication.instance() or QApplication([])


INFO: dict[str, Any] = {
    "request_id": "req-gui-1",
    "provider": "oembed:example",
    "provider_name": "Example",
    "purpose": "oembed",
    "url": "https://example.org/oembed?url=https%3A%2F%2Fexample.org%2Fv%2F1",
    "host": "example.org",
    "leaves_machine": ["url", "ip", "user_agent"],
    "max_bytes": 1 << 20,
    "content_length": None,
    "licence_note": None,
    "tos_source": "https://example.org/terms",
    "tos_date": "2026-12-01",
    "target": {"kind": "metadata_only"},
}


class FakeEngine:
    def __init__(self) -> None:
        self.calls: list[tuple[str, dict[str, Any]]] = []
        self.executes: list[tuple[str, dict[str, Any]]] = []

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.calls.append((method, dict(params or {})))
        if method == "human.challenge" and callable(on_reply):
            on_reply({"challenge": "tok-123", "command": (params or {}).get("command")}, None)
        elif method == "human.execute" and callable(on_reply):
            on_reply({"decision": (params or {}).get("params", {}).get("decision", "approve")}, None)
        return len(self.calls)

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.executes.append((command, dict(params or {})))
        if callable(on_reply):
            on_reply({"ok": True}, None)
        return len(self.executes)

    def human_execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        return EngineClient.human_execute(self, command, params, on_reply=on_reply, on_error=on_error)  # type: ignore[arg-type]


class FakeWin(QMainWindow):
    def __init__(self) -> None:
        super().__init__()
        self.setObjectName("cfa4.main")
        self.engine = FakeEngine()
        self.registry = CommandRegistry(lambda _cmd: None)
        self.registry.load(
            [
                {"id": "external.approval.decide", "label": "Decide External Request", "menu": [], "shortcut": "", "params": "{}", "humanOnly": True, "enabled": True},
                {"id": "expr.approve", "label": "Approve Expression", "menu": [], "shortcut": "", "params": "{}", "humanOnly": True, "enabled": True},
                {"id": "timeline.play", "label": "Play", "menu": [], "shortcut": "", "params": "{}", "humanOnly": False, "enabled": True},
            ]
        )
        self.invoked: list[str] = []
        self.refreshes = 0
        self.external_approval: Any = None
        btn = QPushButton("Play", self)
        btn.setObjectName("transport.play")
        self.setCentralWidget(btn)

    def ui_command(self, _cid: str, _params: dict[str, Any]) -> bool:
        return False

    def invoke(self, cid: str) -> None:
        self.invoked.append(cid)

    def run_preset(self, cid: str, _params: dict[str, Any]) -> None:
        self.invoked.append(cid)

    def schedule_refresh(self) -> None:
        self.refreshes += 1


def test_control_refuses_human_only_on_engine_execute_and_menu_invoke(app: Any) -> None:
    win = FakeWin()
    ctrl = ControlServer(win)  # type: ignore[arg-type]
    replies: list[tuple[bool, Any]] = []

    with pytest.raises(ControlError, match="HUMAN_ONLY_REFUSED"):
        ctrl.dispatch("engine.execute", {"command": "external.approval.decide", "params": {"requestId": "r1", "decision": "approve"}}, lambda ok, val: replies.append((ok, val)))
    with pytest.raises(ControlError, match="HUMAN_ONLY_REFUSED"):
        ctrl.dispatch("ui.menu.invoke", {"command": "expr.approve"}, lambda ok, val: replies.append((ok, val)))

    assert win.engine.executes == []
    assert win.invoked == []
    # both refusals reported to engine audit hook
    audit_calls = [p for m, p in win.engine.calls if m == "human.audit.refusal"]
    assert len(audit_calls) == 2
    assert {c["channel"] for c in audit_calls} == {"control.engine.execute", "control.ui.menu.invoke"}

    # engine.commands exposes humanOnly flag
    ctrl.dispatch("engine.commands", {}, lambda ok, val: replies.append((ok, val)))
    cmds = {c["id"]: c for c in replies[-1][1]}
    assert cmds["external.approval.decide"]["humanOnly"] is True
    assert cmds["timeline.play"]["humanOnly"] is False


def test_open_approval_dialog_locks_control_input_and_is_hidden_from_ui_elements(app: Any) -> None:
    win = FakeWin()
    win.resize(400, 300)
    win.show()
    ctrl = ControlServer(win)  # type: ignore[arg-type]

    dlg = ExternalApprovalDialog(win, INFO, win)
    win.external_approval = dlg
    dlg.show()
    app.processEvents()

    # ADR 0017 §7 protection-scope notice is shown
    assert dlg.scope_note.text()

    # ADR 0017 §3: neither the dialog nor its buttons appear in ui.elements
    replies: list[tuple[bool, Any]] = []
    ctrl.dispatch("ui.elements", {}, lambda ok, val: replies.append((ok, val)))
    elems = replies[-1][1]
    labels = {e["label"] for e in elems}
    assert dlg.approve.text() not in labels
    assert dlg.cancel.text() not in labels
    assert dlg.windowTitle() not in labels
    assert dlg.approve.objectName() == ""
    assert dlg.cancel.objectName() == ""

    # ADR 0017 §4 + A-1: input methods are locked while dialog is open
    blocked: list[tuple[str, dict[str, Any]]] = [
        ("ui.click", {"x": 10, "y": 10}),
        ("ui.key", {"key": "Return"}),
        ("ui.type", {"text": " "}),
        ("ui.menu.invoke", {"command": "timeline.play"}),
    ]
    for method, params in blocked:
        with pytest.raises(ControlError, match="HUMAN_ONLY_REFUSED"):
            ctrl.dispatch(method, params, lambda ok, val: replies.append((ok, val)))

    # Read-only methods remain allowed while dialog is open
    ctrl.dispatch("engine.commands", {}, lambda ok, val: replies.append((ok, val)))
    assert replies[-1][0] is True

    dlg.close()
    app.processEvents()


def test_main_window_human_execute_uses_challenge_and_refuses_during_control_dispatch(app: Any) -> None:
    win = FakeWin()
    ctrl = ControlServer(win)  # type: ignore[arg-type]

    # Bind MainWindow.human_execute to FakeWin to verify the exact guard & challenge sequence
    errors: list[str] = []
    results: list[Any] = []

    ctrl._dispatching = True
    MainWindow.human_execute(win, "external.approval.decide", {"requestId": "r1", "decision": "approve"}, on_reply=lambda r, _b: results.append(r), on_error=errors.append)  # type: ignore[arg-type]
    ctrl._dispatching = False
    assert errors and errors[0].startswith("HUMAN_ONLY_REFUSED")
    assert results == []

    # Normal user-gesture call succeeds via human.challenge -> human.execute
    MainWindow.human_execute(win, "external.approval.decide", {"requestId": "r1", "decision": "approve"}, on_reply=lambda r, _b: results.append(r), on_error=errors.append)  # type: ignore[arg-type]
    assert [m for m, _p in win.engine.calls] == ["human.challenge", "human.execute"]
    assert win.engine.calls[1][1]["challenge"] == "tok-123"
    assert results == [{"decision": "approve"}]
    assert win.refreshes == 1
