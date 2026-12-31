"""CFA4-DEV-AI-ORCHESTRATION-001 F7 / TC-04: the read-only evidence record, without network access."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location("evidence_report", ROOT / "scripts" / "dev" / "evidence_report.py")
assert _spec is not None and _spec.loader is not None
ER = importlib.util.module_from_spec(_spec)
sys.modules[_spec.name] = ER
_spec.loader.exec_module(ER)


def test_success_is_verified() -> None:
    assert ER.classify_check("cfa4-gate", "completed", "success", set()) == "VERIFIED"


@pytest.mark.parametrize("conclusion", ["failure", "timed_out", "cancelled", "action_required"])
def test_failure_is_blocked(conclusion: str) -> None:
    assert ER.classify_check("cfa4-gate", "completed", conclusion, set()) == "BLOCKED"


@pytest.mark.parametrize("status,conclusion", [("completed", "skipped"), ("completed", "neutral"), ("queued", None)])
def test_skipped_neutral_or_running_is_pending_never_success(status: str, conclusion: str | None) -> None:
    assert ER.classify_check("Rust workspace", status, conclusion, set()) == "PENDING"


def test_full_gate_without_label_is_not_run_not_blocked() -> None:
    assert ER.classify_check("full-validation-gate", "completed", "failure", set()) == "PENDING"


def test_full_gate_with_label_failure_is_blocked() -> None:
    assert ER.classify_check("full-validation-gate", "completed", "failure", {"cfa4-full-validation"}) == "BLOCKED"


def test_overall_needs_all_verified_and_an_approval() -> None:
    assert ER.overall(["VERIFIED", "VERIFIED"], "István") == "VERIFIED"
    assert ER.overall(["VERIFIED", "VERIFIED"], None) == "PENDING"
    assert ER.overall(["VERIFIED", "PENDING"], "István") == "PENDING"
    assert ER.overall([], "István") == "PENDING"
    assert ER.overall(["PENDING", "BLOCKED"], "István") == "BLOCKED"


def test_trailers_collect_models_and_sessions_without_duplicates() -> None:
    messages = [
        "x\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nClaude-Session: https://claude.ai/code/session_a",
        "y\n\nCo-Authored-By: Claude Sonnet 5.5 <noreply@anthropic.com>\nClaude-Session: https://claude.ai/code/session_a",
    ]
    assert ER.trailers(messages) == (["Claude Sonnet 5.5"], ["https://claude.ai/code/session_a"])


def test_approval_and_task_lines() -> None:
    body = "Munkamenet: x\n\nProjekt: P-1, F7. Jóváhagyás: István, kártya (2026-12-29).\n"
    assert ER.approval_line(body) == "István, kártya (2026-12-29)."
    assert ER.task_line(body).startswith("P-1, F7.")
    assert ER.approval_line("nincs") is None


def _record(approval: str | None = "István") -> dict[str, object]:
    return {
        "pr": 1,
        "task": "t",
        "agent": "a",
        "model": "m",
        "base_sha": "b",
        "head_sha": "h",
        "diff": "+1 −0, 1 fájl",
        "checks": [
            {"name": "cfa4-gate", "state": "VERIFIED", "status": "completed", "conclusion": "success", "url": "u"}
        ],
        "approval": approval,
        "status": "VERIFIED",
    }


def test_render_marks_missing_approval() -> None:
    assert "Jóváhagyás: HIÁNYZIK" in ER.render(_record(None))
    assert "| cfa4-gate | VERIFIED | success | u |" in ER.render(_record())


def test_main_json_and_unreadable(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    monkeypatch.setattr(ER, "collect", lambda repo, number: _record())
    assert ER.main(["--pr", "1", "--json"]) == 0
    assert json.loads(capsys.readouterr().out)["status"] == "VERIFIED"

    def boom(repo: str, number: int) -> dict[str, object]:
        raise RuntimeError("no network")

    monkeypatch.setattr(ER, "collect", boom)
    assert ER.main(["--pr", "1"]) == 2
    assert "nem sikerült" in capsys.readouterr().err
