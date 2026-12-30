#!/usr/bin/env python3
"""CFA4-DEV-AI-ORCHESTRATION-001 F7 / TC-08: check a design-review registry file (read-only).

The registry DATA is a review record, so it lives in the CFA4-Plans repository (AGENTS.md R1.14d), never here. This tool
only holds the schema and the check. Pass the path of a registry file; it is a TOML file of `[[finding]]` tables:

  id           unique, e.g. "REV-001"
  review       what was reviewed (plan id and chapter, or phase)
  severity     "critical", "major" or "minor"
  status       "open", "fixed" or "accepted"
  title        short name
  fix          required when `fixed`: the commit SHA, PR number or plan chapter that closes it
  accepted_by  required when `accepted`: who accepted the compromise
  decided      required when `accepted`: date, YYYY-MM-DD
  commit       optional: the commit the finding was made against

Rule (FINAL 1.0 TC-08): every critical finding has a verifiable state. A critical finding that is `open` is a blocker;
`fixed` needs a `fix`; `accepted` needs `accepted_by` and `decided`. It reports; exit 0 always, 1 only with
`--fail-on-blocker` (open critical or a critical finding without its proof) and 2 when the file cannot be read.

Usage:  scripts/dev/review_registry.py REGISTRY.toml [--json] [--fail-on-blocker]
"""

from __future__ import annotations

import argparse
import json
import re
import sys
import tomllib
from pathlib import Path
from typing import Any

SEVERITIES = ("critical", "major", "minor")
STATUSES = ("open", "fixed", "accepted")
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")


def check(registry: dict[str, Any]) -> dict[str, list[str]]:
    """`problems` (schema errors), `blockers` (critical, open or unproven) and `open` (other open findings)."""
    problems: list[str] = []
    blockers: list[str] = []
    open_items: list[str] = []
    findings = registry.get("finding", [])
    if not isinstance(findings, list) or not findings:
        return {"problems": ["a nyilvántartás nem tartalmaz [[finding]] bejegyzést"], "blockers": [], "open": []}
    seen: set[str] = set()
    for finding in findings:
        fid = str(finding.get("id", "?"))
        if fid in seen:
            problems.append(f"{fid}: duplikált azonosító")
        seen.add(fid)
        for field in ("id", "review", "severity", "status", "title"):
            if not finding.get(field):
                problems.append(f"{fid}: hiányzó mező: {field}")
        severity, status = finding.get("severity"), finding.get("status")
        if severity not in SEVERITIES:
            problems.append(f"{fid}: ismeretlen súlyosság: {severity!r}")
        if status not in STATUSES:
            problems.append(f"{fid}: ismeretlen állapot: {status!r}")
        proof = _proof_problem(finding)
        if proof:
            (blockers if severity == "critical" else problems).append(f"{fid}: {proof}")
        elif status == "open":
            (blockers if severity == "critical" else open_items).append(f"{fid}: nyitott {severity} megállapítás")
    return {"problems": problems, "blockers": blockers, "open": open_items}


def _proof_problem(finding: dict[str, Any]) -> str | None:
    status = finding.get("status")
    if status == "fixed" and not finding.get("fix"):
        return "javított, de nincs `fix` hivatkozás (commit, PR vagy fejezet)"
    if status == "accepted":
        if not finding.get("accepted_by"):
            return "elfogadott kompromisszum `accepted_by` nélkül"
        if not DATE.match(str(finding.get("decided", ""))):
            return "elfogadott kompromisszum érvényes `decided` dátum (ÉÉÉÉ-HH-NN) nélkül"
    return None


def render(result: dict[str, list[str]]) -> str:
    verdict = "BLOKKOLÓ" if result["blockers"] or result["problems"] else "RENDBEN"
    lines = [f"# Felülvizsgálati nyilvántartás (TC-08): {verdict}", ""]
    for title, key in (("Blokkoló (kritikus)", "blockers"), ("Sémahiba", "problems"), ("Nyitott", "open")):
        if result[key]:
            lines += [f"## {title}", *[f"- {item}" for item in result[key]], ""]
    return "\n".join(lines).rstrip("\n") + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("registry", type=Path)
    parser.add_argument("--json", action="store_true")
    parser.add_argument("--fail-on-blocker", action="store_true")
    args = parser.parse_args(argv)
    try:
        with args.registry.open("rb") as handle:
            registry = tomllib.load(handle)
    except (OSError, tomllib.TOMLDecodeError) as exc:
        print(f"review_registry: a fájl nem olvasható ({exc}).", file=sys.stderr)
        return 2
    result = check(registry)
    print(
        json.dumps(result, ensure_ascii=False, indent=2) if args.json else render(result), end="\n" if args.json else ""
    )
    return 1 if args.fail_on_blocker and (result["blockers"] or result["problems"]) else 0


if __name__ == "__main__":
    raise SystemExit(main())
