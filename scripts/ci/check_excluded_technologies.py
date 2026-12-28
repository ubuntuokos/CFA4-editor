# SPDX-License-Identifier: GPL-3.0-or-later
"""Check docs/excluded-technologies.md (CFA4-EXCLUSION-REGISTER-001, R2-R5).

Offline, stdlib only. Exits 1 with one line per problem, 0 when the register is valid.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from pathlib import Path

REGISTER = Path("docs/excluded-technologies.md")
HEADER = ["id", "Technológia", "Ok", "Kapu", "Hatókör", "Forrás", "Állapot"]
CATEGORIES = {"TELJ", "INTEG", "STAB", "MIN", "LIC", "BIZT", "GYF", "SZAB", "PLAT", "TULAJ", "ELÉR"}
# A reason from this set keeps the technology out of the performance gate.
NO_GATE = {"LIC", "BIZT", "GYF", "SZAB", "PLAT", "TULAJ"}
GATE_VALUES = {"igen", "nem", "tulajdonosi döntés kell"}
ID_RE = re.compile(r"^EX-\d{3}$")
STATE_RE = re.compile(r"^(kizárva|feltételesen kizárva|feloldva \((\d{4}-\d{2}-\d{2}), (.+)\))$")
CODE_RE = re.compile(r"`([^`]+)`")
SEPARATOR_RE = re.compile(r"^\|(\s*:?-{3,}:?\s*\|)+$")
PR_REF_RE = re.compile(r"#\d+")
ROW_ID_RE = re.compile(r"^\|\s*(EX-\d+)\s*\|")


def _canonical_in_plans(root: Path, source: str) -> bool:
    """A `docs/plans/**.md` source whose copy was removed because the plan lives only in CFA4-Plans.

    AGENTS.md R1.14d: the plan is read from CFA4-Plans, so an absent local copy is not an error while the
    register `docs/plans/README.md` exists. (The CFA4-Plans file itself cannot be checked offline.)
    """
    parts = Path(source).parts
    return (
        len(parts) >= 3
        and parts[:2] == ("docs", "plans")
        and source.endswith(".md")
        and (root / "docs/plans/README.md").is_file()
    )


def split_row(line: str) -> list[str]:
    """Split a Markdown table row into trimmed cells."""
    return [cell.strip() for cell in line.strip().strip("|").split("|")]


def register_rows(text: str) -> tuple[list[tuple[int, list[str]]], list[str]]:
    """Return the rows of the register table (with line numbers) and structural errors."""
    lines = text.splitlines()
    start = None
    for number, line in enumerate(lines):
        if line.startswith("|") and split_row(line) == HEADER:
            start = number
            break
    if start is None:
        return [], [f"{REGISTER}: register table header not found: | {' | '.join(HEADER)} |"]
    errors: list[str] = []
    separator = lines[start + 1].strip() if start + 1 < len(lines) else ""
    if not SEPARATOR_RE.match(separator) or len(split_row(separator)) != len(HEADER):
        return [], [f"{REGISTER}:{start + 2}: the separator row under the header is missing or malformed"]
    rows: list[tuple[int, list[str]]] = []
    end = len(lines)
    for number in range(start + 2, len(lines)):
        line = lines[number]
        if not line.startswith("|"):
            end = number
            break
        rows.append((number + 1, split_row(line)))
    if not rows:
        return [], [f"{REGISTER}: the register table has no rows"]
    # A register row after the end of the table (e.g. after a blank line) would escape every check.
    for number in range(end, len(lines)):
        if ROW_ID_RE.match(lines[number].strip()):
            errors.append(
                f"{REGISTER}:{number + 1}: register row outside the table (blank line or text inside the table?)"
            )
    return rows, errors


def base_ids(root: Path) -> set[str] | None:
    """The ids of the register on the base revision (CFA4_EXCLUSION_BASE, default origin/main), if available."""
    ref = os.environ.get("CFA4_EXCLUSION_BASE", "origin/main")
    try:
        shown = subprocess.run(
            ["git", "-C", str(root), "show", f"{ref}:{REGISTER.as_posix()}"],
            capture_output=True,
            text=True,
            check=False,
        )
    except OSError:
        return None
    if shown.returncode != 0:
        return None
    rows, _ = register_rows(shown.stdout)
    return {cells[0] for _, cells in rows if cells}


def check(root: Path) -> list[str]:
    """Return every problem found in the register under ``root``."""
    path = root / REGISTER
    try:
        text = path.read_text(encoding="utf-8")
    except OSError as error:
        return [f"{REGISTER}: cannot read: {error}"]
    rows, errors = register_rows(text)
    seen: dict[str, int] = {}
    for line_no, cells in rows:
        where = f"{REGISTER}:{line_no}"
        if len(cells) != len(HEADER):
            errors.append(f"{where}: {len(cells)} cells, expected {len(HEADER)}")
            continue
        ident, technology, reasons, gate, scope, sources, state = cells
        if not ID_RE.match(ident):
            errors.append(f"{where}: id {ident!r} is not EX-NNN")
        elif ident in seen:
            errors.append(f"{where}: id {ident} already used on line {seen[ident]}")
        else:
            seen[ident] = line_no
        if not technology:
            errors.append(f"{where}: empty technology")
        if not scope:
            errors.append(f"{where}: empty scope")
        codes = {code.strip() for code in reasons.split(",") if code.strip()}
        if not codes:
            errors.append(f"{where}: no reason category")
        unknown = sorted(codes - CATEGORIES)
        if unknown:
            errors.append(f"{where}: unknown reason category {', '.join(unknown)}")
        if gate not in GATE_VALUES:
            errors.append(f"{where}: gate {gate!r} is not one of: {', '.join(sorted(GATE_VALUES))}")
        elif gate == "igen" and codes & NO_GATE:
            errors.append(
                f"{where}: gate 'igen' with a reason that keeps it out of the gate: "
                + ", ".join(sorted(codes & NO_GATE))
            )
        state_match = STATE_RE.match(state)
        if state_match and state_match.group(3) is not None:
            reference = state_match.group(3)
            refs = CODE_RE.findall(reference)
            if not PR_REF_RE.search(reference) and not any((root / ref).is_file() for ref in refs):
                errors.append(
                    f"{where}: a lifted entry needs a reference: a PR (#NNN) or an existing file in backticks"
                )
        if not state_match:
            errors.append(
                f"{where}: state {state!r} is not 'kizárva', 'feltételesen kizárva' or 'feloldva (YYYY-MM-DD, …)'"
            )
        paths = CODE_RE.findall(sources)
        if not paths:
            errors.append(f"{where}: no source path in backticks")
        for source in paths:
            target = root / source
            if source.startswith("/") or ".." in Path(source).parts:
                errors.append(f"{where}: source {source!r} is not a file in the repository")
            elif not target.is_file() and not _canonical_in_plans(root, source):
                errors.append(f"{where}: source {source!r} is not a file in the repository")
    # R4: ids are never removed or reused, so they run EX-001, EX-002, … without a gap.
    numbers = [int(ident[3:]) for ident in seen]
    if numbers and numbers != list(range(1, len(numbers) + 1)):
        errors.append(
            f"{REGISTER}: ids must run from EX-001 upwards in order without a gap (an entry is never deleted)"
        )
    previous = base_ids(root)
    if previous is not None:
        for ident in sorted(previous - set(seen)):
            errors.append(f"{REGISTER}: {ident} exists on the base revision and was removed (mark it lifted instead)")
    return errors


def main() -> int:
    errors = check(Path.cwd())
    for error in errors:
        print(f"::error::{error}")
    if errors:
        print(f"FAIL: {len(errors)} problem(s) in {REGISTER}")
        return 1
    print(f"PASS: {REGISTER} is valid")
    return 0


if __name__ == "__main__":
    sys.exit(main())
