"""Parity test for the requirement and SPEC graph (CFA4-DEV-AI-ORCHESTRATION-001, F2 / WP3, TC-03).

Fails on: a missing source or anchor, a duplicate id, a dangling module, plan, rule or issue
reference, a plan in the introduced scope without a requirement, an open conflict, or a stale
`SPEC.md`. It proves the references are real; it does not prove a requirement is met.
"""

from __future__ import annotations

from cfa4_devtools import spec_graph as sg


def test_graph_matches_repository() -> None:
    assert sg.check(sg.load()) == []


def test_spec_view_is_current() -> None:
    assert sg.VIEW.read_text(encoding="utf-8") == sg.render(sg.load())


def test_check_reports_defects() -> None:
    graph = sg.load()
    base = dict(sg.requirements(graph)[0])
    broken = {
        "scope_plans": ["docs/plans/CFA4-AI-ORCHESTRATION-F2-001.md"],
        "requirement": [
            {**base, "anchor": "no such anchor text"},
            {**base, "modules": ["crates/nope"], "rules": ["CFA4-RULE-999"], "issues": [0]},
            {**base, "id": "CFA4-REQ-900", "status": "conflict", "conflicts_with": ["CFA4-REQ-901"]},
        ],
    }
    text = "\n".join(sg.check(broken))
    for expected in (
        "duplicate id",
        "anchor not found",
        "dangling path crates/nope",
        "unknown rule CFA4-RULE-999",
        "is not a positive number",
        "unknown requirement CFA4-REQ-901",
        "conflict is still open",
        "without a resolution",
        "has no requirement",
    ):
        assert expected in text, expected
