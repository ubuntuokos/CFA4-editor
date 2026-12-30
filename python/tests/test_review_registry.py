"""CFA4-DEV-AI-ORCHESTRATION-001 F7 / TC-08: the review-registry check on small in-memory and temporary registries."""

from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location("review_registry", ROOT / "scripts" / "dev" / "review_registry.py")
assert _spec is not None and _spec.loader is not None
RR = importlib.util.module_from_spec(_spec)
sys.modules[_spec.name] = RR
_spec.loader.exec_module(RR)


def _finding(**over: Any) -> dict[str, Any]:
    base: dict[str, Any] = {"id": "REV-1", "review": "P-1 ch.3", "severity": "critical", "status": "open", "title": "t"}
    base.update(over)
    return base


def test_open_critical_is_a_blocker_open_minor_is_only_open() -> None:
    result = RR.check({"finding": [_finding(), _finding(id="REV-2", severity="minor")]})
    assert result["blockers"] == ["REV-1: nyitott critical megállapítás"]
    assert result["open"] == ["REV-2: nyitott minor megállapítás"]
    assert result["problems"] == []


def test_fixed_needs_a_fix_reference() -> None:
    assert RR.check({"finding": [_finding(status="fixed", fix="PR #1")]}) == {
        "problems": [],
        "blockers": [],
        "open": [],
    }
    result = RR.check({"finding": [_finding(status="fixed")]})
    assert result["blockers"] and "fix" in result["blockers"][0]


def test_accepted_needs_who_and_a_valid_date() -> None:
    ok = _finding(status="accepted", accepted_by="István", decided="2026-12-30")
    assert RR.check({"finding": [ok]})["blockers"] == []
    assert RR.check({"finding": [{**ok, "accepted_by": ""}]})["blockers"]
    assert RR.check({"finding": [{**ok, "decided": "30.12.2026"}]})["blockers"]


def test_unproven_non_critical_is_a_schema_problem_not_a_blocker() -> None:
    result = RR.check({"finding": [_finding(severity="major", status="fixed")]})
    assert result["blockers"] == [] and result["problems"]


def test_schema_errors_duplicates_and_empty_registry() -> None:
    result = RR.check({"finding": [_finding(severity="huge"), _finding(status="maybe"), _finding(title="")]})
    text = " ".join(result["problems"])
    assert "súlyosság" in text and "állapot" in text and "duplikált" in text and "title" in text
    assert RR.check({})["problems"] == ["a nyilvántartás nem tartalmaz [[finding]] bejegyzést"]


def test_main_reads_a_file_and_sets_exit_codes(tmp_path: Path, capsys: pytest.CaptureFixture[str]) -> None:
    good = tmp_path / "good.toml"
    good.write_text('[[finding]]\nid="R1"\nreview="x"\nseverity="critical"\nstatus="fixed"\ntitle="t"\nfix="abc123"\n')
    bad = tmp_path / "bad.toml"
    bad.write_text('[[finding]]\nid="R1"\nreview="x"\nseverity="critical"\nstatus="open"\ntitle="t"\n')
    assert RR.main([str(good), "--fail-on-blocker"]) == 0
    assert "RENDBEN" in capsys.readouterr().out
    assert RR.main([str(bad), "--fail-on-blocker"]) == 1
    assert "BLOKKOLÓ" in capsys.readouterr().out
    assert RR.main([str(bad)]) == 0
    capsys.readouterr()
    assert RR.main([str(bad), "--json"]) == 0
    assert json.loads(capsys.readouterr().out)["blockers"]
    assert RR.main([str(tmp_path / "missing.toml")]) == 2
    assert "nem olvasható" in capsys.readouterr().err
