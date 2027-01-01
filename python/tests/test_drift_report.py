"""CFA4-DEV-AI-ORCHESTRATION-001 F7 / TC-09: the read-only drift report against injected gaps."""

from __future__ import annotations

import copy
import importlib.util
import json
import sys
from pathlib import Path
from typing import Any

import pytest

ROOT = Path(__file__).resolve().parents[2]
_spec = importlib.util.spec_from_file_location("drift_report", ROOT / "scripts" / "dev" / "drift_report.py")
assert _spec is not None and _spec.loader is not None
DR = importlib.util.module_from_spec(_spec)
sys.modules[_spec.name] = DR
_spec.loader.exec_module(DR)


def _graph() -> dict[str, Any]:
    graph: dict[str, Any] = DR.spec_graph.load()
    return graph


def test_the_repository_graph_has_no_blocking_drift() -> None:
    graph = _graph()
    report = DR.classify(graph, DR.spec_graph.check(graph))
    assert report["blocking"] == []
    assert report["requirements"] == len(DR.spec_graph.requirements(graph))


def test_active_requirement_with_a_dangling_module_is_blocking() -> None:
    graph = copy.deepcopy(_graph())
    req = next(r for r in DR.spec_graph.requirements(graph) if r["status"] == "active")
    req["modules"] = [*req.get("modules", []), "crates/does-not-exist"]
    report = DR.classify(graph, DR.spec_graph.check(graph))
    assert any(req["id"] in item and "dangling" in item for item in report["blocking"])
    assert report["open"] == []


def test_planned_requirement_with_a_missing_module_is_only_open() -> None:
    graph = copy.deepcopy(_graph())
    req = copy.deepcopy(next(r for r in DR.spec_graph.requirements(graph) if r["status"] == "active"))
    req["id"], req["status"], req["modules"] = "CFA4-REQ-999", "planned", ["crates/not-built-yet"]
    DR.spec_graph.requirements(graph).append(req)
    report = DR.classify(graph, DR.spec_graph.check(graph))
    assert any("CFA4-REQ-999" in item for item in report["open"])
    assert not any("CFA4-REQ-999" in item for item in report["blocking"])


def test_missing_anchor_is_blocking_and_graph_level_problem_is_blocking() -> None:
    graph = copy.deepcopy(_graph())
    req = next(
        r
        for r in DR.spec_graph.requirements(graph)
        if r["status"] == "active" and not DR.spec_graph.external(r["source"])
    )
    req["anchor"] = "this text is nowhere in the source ©"
    report = DR.classify(graph, DR.spec_graph.check(graph))
    assert any("anchor not found" in item for item in report["blocking"])
    empty = DR.classify({"requirement": []}, DR.spec_graph.check({"requirement": []}))
    assert empty["blocking"] == ["the graph holds no [[requirement]]"]


def test_render_and_main_exit_codes(monkeypatch: pytest.MonkeyPatch, capsys: pytest.CaptureFixture[str]) -> None:
    assert DR.main([]) == 0
    assert "Eltérés-riport" in capsys.readouterr().out
    assert DR.main(["--json", "--fail-on-blocking"]) == 0
    assert json.loads(capsys.readouterr().out)["blocking"] == []

    monkeypatch.setattr(DR.spec_graph, "check", lambda graph: ["CFA4-REQ-001: dangling path x"])
    assert DR.main(["--fail-on-blocking"]) == 1
    assert "BLOCKING" in capsys.readouterr().out
    assert DR.main([]) == 0
