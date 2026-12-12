#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""One project, one plan file (AGENTS.md R1.14b, docs/plans/CFA4-EGY-PROJEKT-EGY-TERV-001.md).

The project register is `docs/plans/README.md`. This check fails when:
  1. a file or folder at the top of `docs/plans/` belongs to no registered project: it is neither
     `<PROJECT-ID>.md` (the project's plan file), nor `<PROJECT-ID>/` (its folder for machine data),
     nor on the list of files still to be merged;
  2. a project folder `<PROJECT-ID>/` holds a Markdown file (text goes into the plan file);
  3. the register is malformed: unknown state, duplicate project, a plan file that is missing
     although the project is not marked as still to be merged, a to-be-merged entry of an unknown
     project or of a path that does not exist;
  4. with `--base REF`: the list of files still to be merged gained a path that the base did not
     list (the list only shrinks; a project merges its files and removes their lines).

    python3 scripts/ci/check_plan_index.py [--root DIR] [--base GIT-REF]
"""

from __future__ import annotations

import argparse
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from pathlib import Path

PLANS = Path("docs/plans")
REGISTER = PLANS / "README.md"
STATES = {"fut", "vár", "lezárt", "összevonandó", "nincs megadva"}
ID_FORMAT = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")
ROW = re.compile(r"^\|\s*`?([^|`]+?)`?\s*\|[^|]*\|\s*([^|]+?)\s*\|\s*([^|]*?)\s*\|\s*$")
PENDING = re.compile(r"^- `([^`]+)` → `?([^`\s]+)`?\s*$")
PROJECTS_HEADING = "## Projektek"
PENDING_HEADING = "## Összevonandó fájlok"


@dataclass
class Register:
    projects: dict[str, str] = field(default_factory=dict)  # id -> state
    pending: dict[str, str] = field(default_factory=dict)  # path relative to docs/plans -> project id
    errors: list[str] = field(default_factory=list)


def parse(text: str) -> Register:
    reg = Register()
    section = ""
    for number, line in enumerate(text.splitlines(), start=1):
        if line.startswith("## "):
            section = line.strip()
            continue
        if section == PROJECTS_HEADING and line.startswith("|"):
            if set(line.replace("|", "").strip()) <= set("-: ") or line.startswith("| Projekt"):
                continue
            found = ROW.match(line)
            if not found:
                reg.errors.append(f"README.md:{number}: a project row needs 4 columns: {line.strip()}")
                continue
            pid, state = found.group(1).strip(), found.group(2).strip()
            if not ID_FORMAT.match(pid):
                reg.errors.append(f"README.md:{number}: invalid project id {pid!r}")
            if pid in reg.projects:
                reg.errors.append(f"README.md:{number}: project {pid} is registered twice")
            if state not in STATES:
                reg.errors.append(f"README.md:{number}: {pid}: unknown state {state!r} (allowed: {sorted(STATES)})")
            reg.projects[pid] = state
        elif section == PENDING_HEADING and line.startswith("- "):
            found = PENDING.match(line)
            if not found:
                reg.errors.append(f"README.md:{number}: expected - `path` → PROJECT-ID: {line.strip()}")
                continue
            path, pid = found.group(1), found.group(2)
            if path in reg.pending:
                reg.errors.append(f"README.md:{number}: {path} is listed twice")
            reg.pending[path] = pid
    return reg


def _covered(rel: str, pending: dict[str, str]) -> bool:
    return rel in pending or any(p.endswith("/") and rel.startswith(p) for p in pending)


def check(root: Path, base_text: str | None = None) -> list[str]:
    plans = root / PLANS
    register_file = root / REGISTER
    if not register_file.is_file():
        return [f"{REGISTER} is missing: the project register is required (R1.14b)"]
    reg = parse(register_file.read_text(encoding="utf-8"))
    errors = list(reg.errors)

    for path, pid in sorted(reg.pending.items()):
        if pid not in reg.projects:
            errors.append(f"to be merged: {path} names an unregistered project {pid}")
        if not (plans / path.rstrip("/")).exists():
            errors.append(f"to be merged: {path} does not exist (remove its line once merged)")

    for pid, state in sorted(reg.projects.items()):
        if state != "összevonandó" and not (plans / f"{pid}.md").is_file():
            errors.append(f"{pid}: plan file {pid}.md is missing (state {state!r})")

    for entry in sorted(plans.iterdir()):
        name = entry.name
        if name == "README.md":
            continue
        rel = name + "/" if entry.is_dir() else name
        if _covered(rel, reg.pending):
            continue
        if entry.is_file() and name.endswith(".md") and name[: -len(".md")] in reg.projects:
            continue
        if entry.is_dir() and name in reg.projects:
            for inner in sorted(entry.rglob("*.md")):
                inner_rel = inner.relative_to(plans).as_posix()
                if not _covered(inner_rel, reg.pending):
                    errors.append(
                        f"{inner_rel}: text goes into the plan file {name}.md as a chapter, "
                        "a project folder holds machine data only (R1.14b)"
                    )
            continue
        errors.append(
            f"{rel}: belongs to no registered project. A project has one plan file, docs/plans/<PROJECT-ID>.md; "
            "a new stage, report, validation or change is a chapter of it, not a new file (R1.14b)"
        )

    if base_text is not None:
        base = parse(base_text)
        for path in sorted(set(reg.pending) - set(base.pending)):
            errors.append(f"to be merged: {path} is new on the list; the list only shrinks (R1.14b)")
    return errors


def _base_register(root: Path, ref: str) -> str | None:
    result = subprocess.run(
        ["git", "-C", str(root), "show", f"{ref}:{REGISTER.as_posix()}"],
        capture_output=True,
        text=True,
        check=False,
    )
    return result.stdout if result.returncode == 0 else None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path("."))
    parser.add_argument("--base", help="git ref of the PR base; enables the shrink-only check")
    args = parser.parse_args(argv)
    base_text = _base_register(args.root, args.base) if args.base else None
    errors = check(args.root, base_text)
    for error in errors:
        print(f"::error::{error}" if "GITHUB_ACTIONS" in os.environ else error)
    if errors:
        print(f"plan index: {len(errors)} problem(s)", file=sys.stderr)
        return 1
    print("plan index: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
