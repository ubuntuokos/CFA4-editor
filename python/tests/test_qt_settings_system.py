"""Hardware & Devices ▸ System Settings (root) in the Qt editor (CFA4-SETTINGS-HW-003 R3,
docs/plans/CFA4-SETTINGS-HW-003.md, ADR-0018): the components' states, Plan… shows the exact
commands, Apply… sends only the digest of the plan on screen, Undo… shows the undo plan, the
``systemHelperDone`` event reports the result, and a build without the helper says so. A stub
engine answers; nothing runs as root.
"""

from __future__ import annotations

import os
from typing import TYPE_CHECKING, Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
if TYPE_CHECKING:
    from PySide6 import QtWidgets
else:
    QtWidgets = pytest.importorskip("PySide6.QtWidgets", exc_type=ImportError)

from cfa4_qt.panels.settings import MENU, PreferencesDialog  # noqa: E402
from cfa4_qt.panels.settings_system import SystemReport, plan_lines  # noqa: E402

SCHEMA: dict[str, Any] = {
    "groups": [{"id": "general", "title": "General"}, {"id": "hardware", "title": "Hardware & Devices"}],
    "categories": [{"id": "general", "title": "General", "group": "general", "rows": [], "defaults": {}}],
}


def components(gpu: str = "missing", applied: int = 0, can_apply: bool = True) -> dict[str, Any]:
    return {
        "ok": True,
        "components": [
            {"check": {"component": "gpu-access", "state": gpu, "details": ["/dev/dri/renderD128: needs group render"], "guidance": [], "can_apply": True},
             "applied": [{}] * applied, "log": [{"at": "2026-12-06T10:00:00Z", "event": "apply", "text": "gpasswd -a alice render"}] * applied},
            {"check": {"component": "vaapi-drivers", "state": "not_needed", "details": ["NVIDIA uses NVDEC"], "guidance": [], "can_apply": True}},
            {"check": {"component": "npu-check", "state": "not_needed", "details": ["No NPU."], "guidance": [], "can_apply": False}},
        ],
        "install": {"canApply": can_apply, "missing": [] if can_apply else ["pkexec", "cfa4-system-helper"]},
    }


PLAN = {
    "ok": True,
    "plan": {"component": "gpu-access", "user": "alice", "kind": "apply", "logout_needed": True, "notes": ["Log out and in again afterwards: group membership applies to new sessions only."],
             "actions": [{"describe": "Add user alice to group render", "argv": ["gpasswd", "-a", "alice", "render"], "undo": ["gpasswd", "-d", "alice", "render"]}]},
    "text": "{}",
    "digest": "ab" * 32,
}
UNDO_PLAN = {
    "ok": True,
    "plan": {"component": "gpu-access", "user": "alice", "kind": "undo", "logout_needed": True, "notes": [],
             "actions": [{"describe": "Undo: Add user alice to group render", "argv": ["gpasswd", "-d", "alice", "render"], "undo": None}]},
    "text": "{}",
    "digest": "cd" * 32,
}


class StubEngine:
    def __init__(self, report: dict[str, Any] | None = None) -> None:
        self.sent: list[tuple[str, dict[str, Any]]] = []
        self.report = report or components()

    def call(self, method: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        p = params or {}
        self.sent.append((method, p))
        if method == "system.components":
            on_reply(self.report, None)
        elif method == "system.plan":
            on_reply(UNDO_PLAN if p.get("undo") else PLAN, None)
        elif method in ("system.apply", "system.disable"):
            on_reply({"started": True, "job": 7}, None)
        elif method == "hardware.inventory":
            on_reply({"inventory": {"devices": []}, "plans": []}, None)
        return len(self.sent)

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.sent.append((command, params or {}))
        replies = {"prefs.schema": SCHEMA, "prefs.get": {"values": {}}, "prefs.set": {}}
        if command in replies and on_reply:
            on_reply(replies[command], None)
        return len(self.sent)


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


def find(d: Any, kind: Any, name: str) -> Any:
    w = d.findChild(kind, name)
    assert w is not None, name
    return w


def test_report_and_plan_parse_odd_answers() -> None:
    r = SystemReport.parse(components())
    assert [c.id for c in r.components] == ["gpu-access", "vaapi-drivers", "npu-check"]
    assert r.can_apply and r.needs_attention()
    assert SystemReport.parse(None).components == ()
    assert SystemReport.parse({"components": [{"check": {"state": "ok"}}, 5]}).components == ()
    lines, n = plan_lines(PLAN["plan"])
    assert n == 1 and "   $ gpasswd -a alice render" in lines and any("gpasswd -d alice render" in x for x in lines)
    assert plan_lines(None) == ([], 0)


def test_the_page_is_last_in_its_group_and_shows_the_states(app: Any) -> None:
    assert ("systemComponents", "System Settings (root)…") in MENU
    engine = StubEngine()
    d = PreferencesDialog(None, engine, "systemComponents")
    assert d.findChild(QtWidgets.QPushButton, "settings.category.systemComponents") is not None
    assert ("system.components", {}) in engine.sent
    assert find(d, QtWidgets.QLabel, "settings.system.gpu-access.state").text() == "State: Missing"
    assert "needs group render" in find(d, QtWidgets.QLabel, "settings.system.gpu-access.details").text()
    assert find(d, QtWidgets.QLabel, "settings.system.vaapi-drivers.state").text() == "State: Not needed"
    # npu-check only checks: no Plan / Apply / Undo
    assert d.findChild(QtWidgets.QPushButton, "settings.system.npu-check.plan") is None
    assert find(d, QtWidgets.QPushButton, "settings.system.npu-check.check").isEnabled()
    # Apply is off until a plan is on screen; Undo is off until the helper applied something
    assert not find(d, QtWidgets.QPushButton, "settings.system.gpu-access.apply").isEnabled()
    assert not find(d, QtWidgets.QPushButton, "settings.system.gpu-access.undo").isEnabled()
    assert d.findChild(QtWidgets.QLabel, "settings.system.install") is None
    d.close()


def test_apply_runs_only_the_plan_on_screen_and_reports_the_result(app: Any) -> None:
    engine = StubEngine()
    d = PreferencesDialog(None, engine, "systemComponents")
    find(d, QtWidgets.QPushButton, "settings.system.gpu-access.plan").click()
    assert ("system.plan", {"component": "gpu-access", "undo": False}) in engine.sent
    text = find(d, QtWidgets.QPlainTextEdit, "settings.system.gpu-access.planText").toPlainText()
    assert "gpasswd -a alice render" in text and "Undo: gpasswd -d alice render" in text
    apply = find(d, QtWidgets.QPushButton, "settings.system.gpu-access.apply")
    assert apply.isEnabled()
    apply.click()
    assert ("system.apply", {"component": "gpu-access", "digest": "ab" * 32}) in engine.sent
    assert "password" in find(d, QtWidgets.QLabel, "settings.system.gpu-access.message").text()
    assert not find(d, QtWidgets.QPushButton, "settings.system.gpu-access.check").isEnabled(), "busy while the helper runs"
    engine.report = components("pending_logout", applied=1)
    d._engine_event({"event": "systemHelperDone", "job": 7, "component": "gpu-access", "verb": "apply",
                     "result": {"ok": True, "logoutNeeded": True}})
    assert "Log out and in" in find(d, QtWidgets.QLabel, "settings.system.gpu-access.message").text()
    assert find(d, QtWidgets.QLabel, "settings.system.gpu-access.state").text() == "State: Waiting for logout"
    assert d.findChild(QtWidgets.QPlainTextEdit, "settings.system.gpu-access.planText") is None, "a run plan is not run twice"
    assert "gpasswd -a alice render" in find(d, QtWidgets.QPlainTextEdit, "settings.system.log").toPlainText()
    # Undo… shows the undo plan; its Apply runs system.disable with that plan's digest
    find(d, QtWidgets.QPushButton, "settings.system.gpu-access.undo").click()
    assert ("system.plan", {"component": "gpu-access", "undo": True}) in engine.sent
    run = find(d, QtWidgets.QPushButton, "settings.system.gpu-access.apply")
    assert run.text() == "Run Undo…"
    run.click()
    assert ("system.disable", {"component": "gpu-access", "digest": "cd" * 32}) in engine.sent
    d._engine_event({"event": "systemHelperDone", "job": 7, "component": "gpu-access", "verb": "disable",
                     "result": {"ok": False, "cancelled": True}})
    assert "nothing was changed" in find(d, QtWidgets.QLabel, "settings.system.gpu-access.message").text()
    d.close()


def test_a_failure_shows_the_rollback(app: Any) -> None:
    engine = StubEngine()
    d = PreferencesDialog(None, engine, "systemComponents")
    find(d, QtWidgets.QPushButton, "settings.system.gpu-access.plan").click()
    find(d, QtWidgets.QPushButton, "settings.system.gpu-access.apply").click()
    d._engine_event({"event": "systemHelperDone", "job": 7, "component": "gpu-access",
                     "result": {"ok": False, "error": "gpasswd failed", "rolledBack": ["gpasswd -d alice render"]}})
    msg = find(d, QtWidgets.QLabel, "settings.system.gpu-access.message").text()
    assert "gpasswd failed" in msg and "Rolled back: gpasswd -d alice render" in msg
    d.close()


def test_a_build_without_the_helper_checks_but_does_not_apply(app: Any) -> None:
    engine = StubEngine(components(can_apply=False))
    d = PreferencesDialog(None, engine, "systemComponents")
    assert "pkexec" in find(d, QtWidgets.QLabel, "settings.system.install").text()
    find(d, QtWidgets.QPushButton, "settings.system.gpu-access.plan").click()
    assert not find(d, QtWidgets.QPushButton, "settings.system.gpu-access.apply").isEnabled()
    d.close()


def test_accelerators_links_to_the_root_page_when_something_is_missing(app: Any) -> None:
    engine = StubEngine()
    d = PreferencesDialog(None, engine, "accelerators")
    link = find(d, QtWidgets.QPushButton, "settings.accelerators.systemLink")
    link.click()
    assert d.page == "systemComponents"
    d.close()
    d = PreferencesDialog(None, StubEngine(components("ok")), "accelerators")
    assert d.findChild(QtWidgets.QPushButton, "settings.accelerators.systemLink") is None
    d.close()
