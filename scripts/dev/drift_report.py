#!/usr/bin/env python3
"""CFA4-DEV-AI-ORCHESTRATION-001 F7 / TC-09: the drift between the requirement graph and the repository (read-only).

Runs the existing graph check (`cfa4_devtools.spec_graph.check`, F2 / WP3) and sorts what it finds by the requirement's status:
  BLOCKING  an `active` or `conflict` requirement whose source, anchor, module, plan or rule no longer matches the repository
  OPEN      a `planned` requirement with the same kind of gap: expected until the work is built, so it is only listed
  GRAPH     a problem that names no requirement (empty graph, duplicate id, unknown rule …): treated as blocking
It also counts what the offline check cannot see: requirements with an external source (anchor not verified) and
rules that no requirement refers to. It reports; it changes nothing; exit 0 always, 1 only with `--fail-on-blocking`.

Usage:  PYTHONPATH=python scripts/dev/drift_report.py [--json] [--fail-on-blocking]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
from pathlib import Path
from typing import Any

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "python"))

from cfa4_devtools import spec_graph  # noqa: E402

REQ_PREFIX = re.compile(r"^(CFA4-REQ-\d{3}):\s*(.*)$")


def classify(graph: dict[str, Any], problems: list[str]) -> dict[str, Any]:
    status = {str(r.get("id")): str(r.get("status")) for r in spec_graph.requirements(graph)}
    blocking: list[str] = []
    open_items: list[str] = []
    graph_level: list[str] = []
    for problem in problems:
        match = REQ_PREFIX.match(problem)
        if not match:
            graph_level.append(problem)
        elif status.get(match.group(1)) == "planned":
            open_items.append(problem)
        else:
            blocking.append(problem)
    reqs = spec_graph.requirements(graph)
    referenced = {str(rule) for r in reqs for rule in r.get("rules", [])}
    unreferenced = sorted(spec_graph.rule_ids() - referenced)
    external = sorted(str(r.get("id")) for r in reqs if spec_graph.external(r.get("source")))
    return {
        "requirements": len(reqs),
        "blocking": blocking + graph_level,
        "open": open_items,
        "external_unverified": external,
        "rules_without_requirement": unreferenced,
    }


def render(report: dict[str, Any]) -> str:
    verdict = "BLOCKING" if report["blocking"] else "NINCS BLOKKOLÓ ELTÉRÉS"
    lines = [f"# Eltérés-riport (TC-09): {verdict}", "", f"- Követelmények: {report['requirements']}"]
    lines.append(f"- Blokkoló eltérés: {len(report['blocking'])}")
    lines.append(f"- Nyitott (tervezett, még nem épült): {len(report['open'])}")
    lines.append(f"- Külső forrású, offline nem ellenőrzött horgony: {len(report['external_unverified'])}")
    lines.append(f"- Szabály követelmény nélkül: {len(report['rules_without_requirement'])}")
    for title, items in (("Blokkoló", report["blocking"]), ("Nyitott", report["open"])):
        if items:
            lines += ["", f"## {title}", *[f"- {item}" for item in items]]
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--fail-on-blocking", action="store_true")
    args = parser.parse_args(argv)
    graph = spec_graph.load()
    report = classify(graph, spec_graph.check(graph))
    print(
        json.dumps(report, ensure_ascii=False, indent=2) if args.json else render(report), end="\n" if args.json else ""
    )
    return 1 if args.fail_on_blocking and report["blocking"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
