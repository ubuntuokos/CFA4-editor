"""F8: the Production Board panel, against a fake engine (the Rust side is tested in `crates/engine`)."""

from __future__ import annotations

import os
from typing import Any

import pytest

os.environ.setdefault("QT_QPA_PLATFORM", "offscreen")
QtWidgets = pytest.importorskip("PySide6.QtWidgets")

from cfa4_qt.panels import production_board as pb  # noqa: E402

STAGES = ["REF", "STORY", "CHARACTER", "KEYFRAMES", "CLIPS", "AUDIO", "FINAL"]


class FakeEngine:
    running = True

    def __init__(self) -> None:
        self.calls: list[str] = []
        self.reply: Any = {
            "stages": [{"stage": s, "state": "READY" if s == "REF" else "NOT_STARTED"} for s in STAGES],
            "rules": [{"id": "ref.present", "stage": "REF", "kind": "measured", "mode": "observe"}, {"id": "final.look", "stage": "FINAL", "kind": "subjective", "mode": "observe"}],
            "approval": {"ready": False, "reason": "REF is READY"},
        }
        self.error = ""

    def execute(self, command: str, params: dict[str, Any] | None = None, on_reply: Any = None, on_error: Any = None) -> int:
        self.calls.append(command)
        if self.error and on_error:
            on_error(self.error)
        elif on_reply:
            on_reply(self.reply)
        return 1


@pytest.fixture
def panel(qtbot: Any = None) -> Any:
    app = QtWidgets.QApplication.instance() or QtWidgets.QApplication([])
    assert app is not None
    return pb.ProductionBoardPanel(FakeEngine())


def test_it_lists_the_seven_stages_and_the_rules_of_the_selected_one(panel: Any) -> None:
    panel.refresh()
    assert panel.stages.count() == 7
    assert panel.stages.item(0).text() == "REF  READY"
    assert panel.current_stage() == "REF"
    assert panel.rules.count() == 1 and "ref.present" in panel.rules.item(0).text()
    panel.stages.setCurrentRow(6)
    assert panel.rules.count() == 1 and "final.look" in panel.rules.item(0).text()
    assert "REF is READY" in panel.approval.text()
    names = [p[0] for p in panel.automation_parts()]
    assert "production.stage.REF" in names


def test_ready_for_approval_and_bad_engine_data(panel: Any) -> None:
    panel.engine.reply["approval"] = {"ready": True}
    panel.refresh()
    assert "REF is READY" not in panel.approval.text() and panel.approval.text()
    panel.engine.reply = {"stages": "nonsense", "rules": 5, "approval": []}
    panel.refresh()
    assert panel.stages.count() == 0 and panel.rules.count() == 0


def test_an_engine_error_is_shown_and_there_is_no_decision_button(panel: Any) -> None:
    panel.engine.error = "no active sequence"
    panel.refresh()
    assert "no active sequence" in panel.note.text()
    labels = {b.text() for b in panel.findChildren(QtWidgets.QPushButton)}
    assert labels == {panel.refresh_button.text()}
