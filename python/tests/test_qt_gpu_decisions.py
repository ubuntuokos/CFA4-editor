# SPDX-License-Identifier: GPL-3.0-or-later
"""The GPU Decisions panel (CFA4-DONOR-UPSTASH-WORKFLOW-001, UI-3, G-AC-13)."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.human_only import HUMAN_ONLY  # noqa: E402
from cfa4_qt.panels import gpu_decisions as gd  # noqa: E402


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

    def take(self, command: str) -> tuple[Any, Any, dict[str, Any]]:
        for i, (c, params, ok, err) in enumerate(self.pending):
            if c == command:
                del self.pending[i]
                return ok, err, params
        raise AssertionError(f"no pending {command}")


DECISIONS = {"decisions": [{"decision_id": "d1", "decided_at_ms": 0, "chosen_backend": "tract@0.22", "task": "onnx", "device_id": "cpu:0",
                            "state": "closed", "outcome": "succeeded"}], "next": "d1"}
DETAIL = {"record": {"decision_id": "d1", "rationale": "only validated path", "inputs": {"task_id": "t1"}}, "state": "closed",
          "outcomes": [{"attempt": 1, "status": "succeeded", "estimated_vram_bytes": 1e9, "peak_vram_bytes": 2e9, "run_ms": 1500}], "reviews": []}
POLICIES = {"version": 0, "candidates": [{"candidate_id": "r1", "content": {"exclude": {"technology": "x"}}, "state": "proposed",
                                          "proposed_by": "analysis", "evidence": ["d1"], "reason": None}]}


def test_a_decision_is_shown_with_its_reason_and_what_came_of_it(app: Any) -> None:
    engine = FakeEngine()
    panel = gd.GpuDecisionsPanel(engine)
    panel.watch(True)
    engine.take("gpuDecisions.list")[0](DECISIONS, None)
    assert panel.more.isEnabled()
    first = panel.decisions.topLevelItem(0)
    assert first is not None and first.text(2) == "tract@0.22"
    first.setSelected(True)
    ok, _err, params = engine.take("gpuDecisions.get")
    assert params == {"id": "d1"}
    ok(DETAIL, None)
    rows = {}
    for i in range(panel.detail.topLevelItemCount()):
        item = panel.detail.topLevelItem(i)
        assert item is not None
        rows[item.text(0)] = item.text(1)
    assert rows["Reason"] == "only validated path"
    assert (rows["Estimated video memory"], rows["Peak video memory"], rows["Duration"]) == ("1.00 GB", "2.00 GB", "1.5 s")
    panel.more.click()
    assert engine.take("gpuDecisions.list")[2] == {"before": "d1"}


def test_only_the_person_gives_a_verdict_and_it_needs_a_reason(app: Any, monkeypatch: pytest.MonkeyPatch) -> None:
    engine = FakeEngine()
    panel = gd.GpuDecisionsPanel(engine)
    sent: list[tuple[str, dict[str, Any]]] = []
    panel.human_command.connect(lambda c, p: sent.append((c, p)))
    for button in panel.verdicts.values():
        assert button.property(HUMAN_ONLY) is True and button.objectName() == "" and not button.isEnabled()
    panel.set_rules(POLICIES)
    rule = panel.rules.topLevelItem(0)
    assert rule is not None
    rule.setSelected(True)
    assert panel.verdicts["approve"].isEnabled() and not panel.verdicts["revoke"].isEnabled()
    monkeypatch.setattr(panel, "ask_reason", lambda: "")
    panel.verdicts["approve"].click()
    assert not sent
    monkeypatch.setattr(panel, "ask_reason", lambda: "seen")
    panel.verdicts["approve"].click()
    assert sent == [("gpuDecisions.decidePolicy", {"candidateId": "r1", "action": "approve", "reason": "seen"})]


def test_hostile_answers_and_errors_do_not_crash(app: Any) -> None:
    engine = FakeEngine()
    panel = gd.GpuDecisionsPanel(engine)
    panel.refresh()
    junk: Any
    for junk in (None, 5, [], {"decisions": 1, "rows": "x", "candidates": [1, {}], "devices": [{"memory": 3}], "next": 4}):
        panel.add_decisions(junk)
        panel.set_detail(junk)
        panel.set_experience(junk)
        panel.set_rules(junk)
        panel.set_devices(junk)
    assert gd.detail_rows({"record": 1, "outcomes": [{"attempt": "x"}]})
    engine.take("gpuDecisions.list")[1]("AI_RUNTIME_DATABASE_UNAVAILABLE: down")
    assert "database" in panel.status.text()
