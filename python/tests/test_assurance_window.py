"""The audit window (CFA4-AUDIT-PROJECT-001 F7): its rows, and that only a person can judge."""

from __future__ import annotations

from pathlib import Path
from typing import Any

import pytest
from cfa4_qt.assurance import model

ROOT = Path(__file__).resolve().parents[2]

@pytest.fixture(scope="module")
def qapp() -> Any:
    from PySide6.QtWidgets import QApplication

    return QApplication.instance() or QApplication([])


ANSWER = {
    "report": {
        "status": "FAIL",
        "release_readiness": "HOLD",
        "summary": {"PASS": 1, "FAIL": 0, "NOT_TESTED": 1},
        "run": {
            "results": [
                {"rule_id": "CAR-SEC-001", "scope": "*", "status": "PASS", "severity": "BLOCKER", "evidence": [{"sha256": "ab"}]},
                {"rule_id": "CAR-ARCH-002", "scope": "*", "status": "NOT_TESTED", "severity": "MAJOR", "detail": "<b>x</b>"},
            ]
        },
    },
    "expired": ["CAR-SEC-001 *"],
    "verdicts": [
        {"ruleId": "CAR-ARCH-002", "scope": "*", "status": "FAIL", "actor": "a", "note": "old"},
        {"ruleId": "CAR-ARCH-002", "scope": "*", "status": "PASS", "actor": "a", "note": "new"},
    ],
}


class Engine:
    engine = Path("/bin/false")

    def __init__(self, answers: dict[str, Any]) -> None:
        self.answers = answers
        self.calls: list[tuple[str, Any]] = []

    def call(self, method: str, params: Any = None, on_reply: Any = None, on_error: Any = None) -> None:
        self.calls.append((method, params))
        if on_reply is not None and method in self.answers:
            on_reply(self.answers[method], None)


def test_rows_keep_the_stored_status_and_show_the_last_judgement_beside_it() -> None:
    first, second = model.results(ANSWER)
    assert first.expired and first.evidence == ("ab",)
    assert second.status == "NOT_TESTED"
    assert second.judged == "PASS (a): new"
    assert model.summary(ANSWER) == "FAIL · PASS 1, FAIL 0, NOT_TESTED 1 · HOLD"


@pytest.mark.parametrize("answer", [None, [], {"report": 1}, {"report": {"run": {"results": [1, None]}}}])
def test_a_broken_answer_gives_no_rows(answer: Any) -> None:
    assert model.results(answer) == []


def test_only_a_known_profile_starts_a_run() -> None:
    assert model.run_arguments("/r", "full", True, "/o")[-1] == "--offline"
    with pytest.raises(ValueError):
        model.run_arguments("/r", "--save", False, "/o")


def test_no_command_line_or_engine_command_records_a_judgement() -> None:
    cli = ROOT / "apps" / "cfa4-cli" / "src"
    users = [p.name for p in cli.rglob("*.rs") if "HUMAN_VERDICT" in p.read_text(encoding="utf-8")]
    assert users == ["serve.rs"]
    others = [p for p in (ROOT / "crates").rglob("*.rs") if "assurance.recordVerdict" in p.read_text(encoding="utf-8")]
    assert [p.name for p in others] == ["assurance_api.rs"]


def test_the_judgement_is_human_only(qapp: Any) -> None:
    from cfa4_qt.assurance.verdict_dialog import VerdictDialog
    from cfa4_qt.human_only import HUMAN_ONLY_PROPERTY
    from PySide6.QtWidgets import QComboBox, QLineEdit, QPushButton, QWidget

    engine = Engine({"assurance.recordVerdict": {"recorded": True}})
    dialog = VerdictDialog(engine, "run", model.results(ANSWER)[1])
    widgets: list[QWidget] = [dialog, *dialog.findChildren(QComboBox), *dialog.findChildren(QLineEdit), *dialog.findChildren(QPushButton)]
    assert all(not w.objectName().startswith("assurance") for w in widgets)
    assert all(w.property(HUMAN_ONLY_PROPERTY) for w in widgets)
    assert not dialog.ok.isEnabled(), "nothing is chosen for the person"
    dialog.status.setCurrentText("PASS")
    dialog.note.setText("read it")
    dialog.path.setText("/tmp/proof.txt")
    dialog.ok.click()
    assert engine.calls[-1][0] == "assurance.recordVerdict"
    assert dialog.result() == 1


def test_the_window_fills_its_views(qapp: Any) -> None:
    from cfa4_qt.assurance.window import AssuranceWindow

    engine = Engine(
        {
            "assurance.rules": {"rules": [{"id": "CAR-ARCH-002", "manual": True}]},
            "assurance.runs": {"runs": [{"runId": "r1", "startedAt": "t", "profile": "full", "status": "FAIL"}]},
            "assurance.report": ANSWER,
            "assurance.findings": {"findings": [{"ruleId": "CAR-SEC-001", "state": "open"}]},
            "assurance.legacy": {"records": [{"label": "R0", "originalStatus": "PASS", "mapped": "NOT_TESTED"}]},
            "assurance.evidence": {"text": "proof"},
        }
    )
    window = AssuranceWindow(engine)
    window.refresh()
    view = window.runs
    assert view.results.rowCount() == 2
    assert not view.judge.isEnabled()
    view.results.selectRow(1)
    assert view.judge.isEnabled()
    view.results.selectRow(0)
    assert not view.judge.isEnabled()
    assert "proof" in view.evidence.toPlainText()
    assert window.findings.table.rowCount() == 1
    assert window.history.table.rowCount() == 1


def test_the_chosen_run_is_exported_as_markdown_and_pdf(qapp: Any, tmp_path: Path) -> None:
    from cfa4_qt.assurance.run_view import RunView

    markdown = "# CFA4 audit\n\n| a | b |\n|---|---|\n| 1 | <img src=x> |\n"
    engine = Engine({"assurance.report": {**ANSWER, "markdown": markdown}})
    view = RunView(engine)
    errors: list[str] = []
    view.failed.connect(errors.append)
    view.export_report(tmp_path / "r.md")
    view.export_report(tmp_path / "r.pdf")
    assert (tmp_path / "r.md").read_text(encoding="utf-8") == markdown
    assert (tmp_path / "r.pdf").read_bytes().startswith(b"%PDF")
    assert not errors
    view.export_report(tmp_path / "missing" / "r.pdf")
    assert errors
