"""Requirement and SPEC graph of the AI orchestration (F2 / WP3, TC-03).

`docs/development/ai-orchestration/spec/requirements.toml` holds the requirements by reference (source
file and anchor, never the text). This module loads and checks it, and renders the readable
`SPEC.md` view. `python -m cfa4_devtools.spec_graph --write` regenerates the view, `--check` fails
when it is stale. Only the standard library is used.
"""

from __future__ import annotations

import argparse
import re
import sys
import tomllib
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
SPEC_DIR = ROOT / "docs/development/ai-orchestration/spec"
GRAPH = SPEC_DIR / "requirements.toml"
VIEW = SPEC_DIR / "SPEC.md"
RULES = ROOT / "docs/development/ai-orchestration/rules.toml"
PLAN_INDEX = ROOT / "docs/plans/README.md"

KINDS = {"principle", "rule", "plan"}
STATUSES = {"active", "planned", "conflict"}
ID_FORMAT = re.compile(r"^CFA4-REQ-\d{3}$")
REQUIRED = ("id", "title", "source", "anchor", "kind", "status")
LIST_FIELDS = ("modules", "plans", "rules", "issues", "conflicts_with")


def load(path: Path = GRAPH) -> dict[str, Any]:
    with path.open("rb") as handle:
        return tomllib.load(handle)


def requirements(graph: dict[str, Any]) -> list[dict[str, Any]]:
    found = graph.get("requirement", [])
    return found if isinstance(found, list) else []


def external(path: object) -> bool:
    """A reference may point outside the repository: plans and measurements live in CFA4-Plans (R1.14d)."""
    return str(path).startswith(("https://", "http://"))


def norm(text: str) -> str:
    """Collapse whitespace so an anchor still matches where the source wraps the line."""
    return " ".join(text.split())


def rule_ids() -> set[str]:
    return {str(rule["id"]) for rule in load(RULES).get("rule", [])}


def check(graph: dict[str, Any]) -> list[str]:
    """Return one message per problem; an empty list means the graph matches the repository."""
    problems: list[str] = []
    reqs = requirements(graph)
    if not reqs:
        return ["the graph holds no [[requirement]]"]
    known_rules = rule_ids()
    ids = [str(req.get("id", "")) for req in reqs]
    for req in reqs:
        rid = str(req.get("id", "?"))
        for field in REQUIRED:
            if not req.get(field):
                problems.append(f"{rid}: missing field {field}")
        if not ID_FORMAT.match(rid):
            problems.append(f"{rid}: id is not CFA4-REQ-NNN")
        if ids.count(rid) > 1:
            problems.append(f"{rid}: duplicate id")
        if req.get("kind") not in KINDS:
            problems.append(f"{rid}: unknown kind {req.get('kind')!r}")
        if req.get("status") not in STATUSES:
            problems.append(f"{rid}: unknown status {req.get('status')!r}")
        for field in LIST_FIELDS:
            if not isinstance(req.get(field, []), list):
                problems.append(f"{rid}: {field} must be a list")
        source = ROOT / str(req.get("source", ""))
        if external(req.get("source")):
            pass  # external source: the anchor cannot be checked offline, the link is the reference
        elif not source.is_file():
            problems.append(f"{rid}: source {req.get('source')} does not exist")
        elif norm(str(req.get("anchor", ""))) not in norm(source.read_text(encoding="utf-8")):
            problems.append(f"{rid}: anchor not found in {req.get('source')}")
        for path in list(req.get("modules", [])) + list(req.get("plans", [])):
            if not external(path) and not (ROOT / str(path)).exists():
                problems.append(f"{rid}: dangling path {path}")
        for plan in req.get("plans", []):
            if str(plan).startswith("docs/plans/") and str(plan) != "docs/plans/README.md":
                if Path(str(plan)).name not in PLAN_INDEX.read_text(encoding="utf-8"):
                    problems.append(f"{rid}: plan {plan} is not in docs/plans/README.md")
        for rule in req.get("rules", []):
            if rule not in known_rules:
                problems.append(f"{rid}: unknown rule {rule}")
        for issue in req.get("issues", []):
            if not isinstance(issue, int) or isinstance(issue, bool) or issue <= 0:
                problems.append(f"{rid}: issue {issue!r} is not a positive number")
        problems += _conflicts(req, rid, set(ids))
    problems += _scope(graph, reqs)
    return problems


def _conflicts(req: dict[str, Any], rid: str, ids: set[str]) -> list[str]:
    problems: list[str] = []
    for other in req.get("conflicts_with", []):
        if other not in ids:
            problems.append(f"{rid}: conflicts_with unknown requirement {other}")
    if req.get("status") == "conflict":
        problems.append(f"{rid}: conflict is still open")
    if req.get("conflicts_with") and not req.get("resolution"):
        problems.append(f"{rid}: conflicts_with without a resolution")
    return problems


def _scope(graph: dict[str, Any], reqs: list[dict[str, Any]]) -> list[str]:
    named = {str(plan) for req in reqs for plan in req.get("plans", [])}
    problems: list[str] = []
    for plan in graph.get("scope_plans", []):
        if not external(plan) and not (ROOT / str(plan)).is_file():
            problems.append(f"scope plan {plan} does not exist")
        elif plan not in named:
            problems.append(f"scope plan {plan} has no requirement")
    return problems


def render(graph: dict[str, Any]) -> str:
    """The readable SPEC.md view. Deterministic: the test compares it with the committed file."""
    lines = [
        "# SPEC – követelmény- és SPEC-gráf (CFA4-DEV-AI-ORCHESTRATION-001, F2 / WP3)",
        "",
        "Generált nézet: ne szerkeszd kézzel. A forrás a [`requirements.toml`](requirements.toml);",
        "újragenerálás: `.venv/bin/python -m cfa4_devtools.spec_graph --write`.",
        "A követelmény szövege a forrásfájlban van, itt csak hivatkozás áll.",
        "",
        "| Azonosító | Követelmény | Forrás | Modul | Terv | Szabály | Issue | Állapot |",
        "|---|---|---|---|---|---|---|---|",
    ]
    for req in requirements(graph):
        cells = [
            f"`{req['id']}`",
            str(req["title"]),
            f"`{req['source']}`",
            _join(req.get("modules", [])),
            _join(req.get("plans", [])),
            _join(req.get("rules", []), code=True),
            ", ".join(f"#{n}" for n in req.get("issues", [])) or "–",
            str(req["status"]),
        ]
        lines.append("| " + " | ".join(cells) + " |")
    lines.append("")
    return "\n".join(lines)


def _join(items: list[Any], code: bool = True) -> str:
    return ", ".join(f"`{item}`" if code else str(item) for item in items) or "–"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    group = parser.add_mutually_exclusive_group(required=True)
    group.add_argument("--write", action="store_true", help="regenerate SPEC.md")
    group.add_argument("--check", action="store_true", help="fail when the graph or SPEC.md is stale")
    args = parser.parse_args(argv)
    graph = load()
    text = render(graph)
    if args.write:
        VIEW.write_text(text, encoding="utf-8")
        return 0
    problems = check(graph)
    if not VIEW.is_file() or VIEW.read_text(encoding="utf-8") != text:
        problems.append("SPEC.md is stale; run with --write")
    for problem in problems:
        print(problem, file=sys.stderr)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
