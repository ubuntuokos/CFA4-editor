#!/usr/bin/env python3
"""CFA4-DEV-AI-ORCHESTRATION-001 F6 (GAP-C4): check the hand-over block of a PR description.

Read-only. When the description carries an `Átadva:` line (docs/coordination.md §2.12), it must also carry the
`Átadási blokk:` with the six fields below, each filled in, so the receiving session can continue from the PR
alone. A description without an `Átadva:` line is not a hand-over and passes. It reports; it blocks nothing.

Usage:  scripts/dev/handoff_check.py --pr N [--repo owner/repo]     (reads the description with `gh api --jq`)
        scripts/dev/handoff_check.py --body-file FILE
Exit status: 0 = PASS or no hand-over, 1 = the block is missing or incomplete, 2 = the PR could not be read.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

FIELDS = ("Feladat", "Állapot", "Utolsó kapu", "Nyitott blokkolók", "SPEC-hivatkozások", "Következő lépés")
HANDOVER = re.compile(r"^Átadva: ", re.MULTILINE)
BLOCK = re.compile(r"^Átadási blokk:[ \t]*$", re.MULTILINE)
PLACEHOLDER = re.compile(r"^(<[^>]*>|…|\.\.\.|-|TODO)$")


def check(body: str) -> list[str]:
    """Problems found in the description; empty when it is not a hand-over or the block is complete."""
    if not HANDOVER.search(body):
        return []
    match = BLOCK.search(body)
    if match is None:
        return ["Az `Átadva:` sor mellett hiányzik az `Átadási blokk:`."]
    rest = body[match.end() :]
    values: dict[str, str] = {}
    for line in rest.splitlines():
        stripped = line.strip()
        if not stripped:
            if values:
                break
            continue
        item = re.match(r"^[-*]\s+([^:]+):\s*(.*)$", stripped)
        if item is None:
            break
        values[item.group(1).strip()] = item.group(2).strip()
    problems = []
    for name in FIELDS:
        value = values.get(name)
        if value is None:
            problems.append(f"Hiányzó mező: {name}.")
        elif not value or PLACEHOLDER.match(value):
            problems.append(f"Üres vagy kitöltetlen mező: {name}.")
    return problems


def pr_body(repo: str, number: int) -> str:
    done = subprocess.run(
        ["gh", "api", f"repos/{repo}/pulls/{number}", "--jq", '.body // ""'],
        capture_output=True,
        text=True,
        check=False,
        timeout=60,
    )
    if done.returncode != 0:
        raise RuntimeError(done.stderr.strip() or "gh api failed")
    return done.stdout


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", default="ubuntuokos/CFA4-editor")
    parser.add_argument("--pr", type=int, default=None)
    parser.add_argument("--body-file", type=Path, default=None)
    args = parser.parse_args(argv)
    if (args.pr is None) == (args.body_file is None):
        parser.error("exactly one of --pr and --body-file is needed")
    try:
        body = args.body_file.read_text(encoding="utf-8") if args.body_file else pr_body(args.repo, args.pr)
    except (RuntimeError, OSError, subprocess.TimeoutExpired) as exc:
        print(f"handoff_check: nem sikerült beolvasni ({exc}).", file=sys.stderr)
        return 2
    problems = check(body)
    if problems:
        print("Átadás: HIÁNYOS")
        print("\n".join(problems))
        return 1
    print("Átadás: PASS" if HANDOVER.search(body) else "Nincs átadás ezen a PR-on.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
