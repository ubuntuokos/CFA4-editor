# SPDX-License-Identifier: GPL-3.0-or-later
"""The Workflows panel (CFA4-DONOR-UPSTASH-WORKFLOW-001, UI-1): read only, hostile input safe."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels import workflows as wf  # noqa: E402


@pytest.fixture(scope="module")
def app() -> Any:
    return QtWidgets.QApplication.instance() or QtWidgets.QApplication([])


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.pending: list[tuple[str, dict[str, Any], Any, Any]] = []

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.pending.append((command, params or {}, on_reply, on_error))
        return len(self.pending)

    def take(self, command: str) -> tuple[Any, Any]:
        for i, (c, _p, ok, err) in enumerate(self.pending):
            if c == command:
                del self.pending[i]
                return ok, err
        raise AssertionError(f"no pending {command}")


RUNS = {"runs": [{"runId": "r1", "workplanId": "cut", "state": "WAITING", "waitReason": "gpu", "activeSteps": ["b"]}]}
RUN = {"runId": "r1", "steps": [
    {"id": "a", "dependsOn": [], "attempts": [
        {"attempt": 1, "state": "FAILED", "failureClass": "resource", "failureCode": "VRAM"},
        {"attempt": 2, "state": "SUCCEEDED", "startedAt": 1000, "finishedAt": 61000, "output": {"asset": "out.mov"},
         "requested": {"cpuMilli": 2000, "ramBytes": 2e9, "gpu": {"vramBytes": 4e9}}, "granted": {"cpuMilli": 1000}},
    ]},
    {"id": "b", "dependsOn": ["a"], "attempts": []},
]}


def test_runs_and_the_steps_of_the_selected_run(app: Any) -> None:
    engine = FakeEngine()
    panel = wf.WorkflowsPanel(engine)
    panel.watch(True)
    panel.refresh()  # a second poll while the first is unanswered asks nothing more
    assert [c for c, *_ in engine.pending] == ["workflow.list"]
    engine.take("workflow.list")[0](RUNS, None)
    run = panel.runs.topLevelItem(0)
    assert run is not None
    assert (run.text(0), run.text(1), run.text(2)) == ("cut", "Waiting for resources (gpu)", "b")
    run.setSelected(True)
    assert engine.pending[-1][:2] == ("workflow.get", {"runId": "r1"})
    engine.take("workflow.get")[0](RUN, None)
    first, second = panel.steps.topLevelItem(0), panel.steps.topLevelItem(1)
    assert first is not None and second is not None
    older = first.child(0)
    assert older is not None
    assert [first.text(i) for i in (0, 1, 2, 7)] == ["a", "Done", "2", "out.mov"]
    assert first.text(4) == "CPU 2 · RAM 2.0 GB · VRAM 4.0 GB → CPU 1"
    assert first.childCount() == 1 and older.text(7) == "resource VRAM"
    assert (second.text(1), second.text(3)) == ("Planned", "a")
    panel.watch(False)
    assert not panel.poll.isActive()


def test_unavailable_empty_and_hostile_answers(app: Any) -> None:
    engine = FakeEngine()
    panel = wf.WorkflowsPanel(engine)
    panel.refresh()
    engine.take("workflow.list")[1]("workflows are not available")
    assert panel.status.text() == "workflows are not available"
    panel.refresh()
    engine.take("workflow.list")[0]({"runs": []}, None)
    assert panel.status.text() == "No workflows in this project."
    lists: list[Any] = [None, [], {"runs": "x"}, {"runs": [7, {"runId": 5, "activeSteps": "no", "state": []}]}]
    for answer in lists:
        panel.set_runs(answer)
    panel.selected = "r"
    details: list[Any] = [None, {"runId": "other"}, {"runId": "r", "steps": [{"id": 4, "attempts": [{"requested": "x", "startedAt": True, "output": 1}]}]}]
    for answer in details:
        panel.set_run(answer)
    assert panel.steps.topLevelItemCount() == 1


def test_workflows_is_a_window_panel_without_actions(app: Any) -> None:
    from cfa4_qt.window_menu import PANELS

    assert "Workflows" in [p.title for p in PANELS]
    assert not wf.WorkflowsPanel(FakeEngine()).findChildren(QtWidgets.QAbstractButton)
