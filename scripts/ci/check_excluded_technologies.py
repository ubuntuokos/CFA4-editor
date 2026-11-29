# SPDX-License-Identifier: GPL-3.0-or-later
"""Check docs/excluded-technologies.md (CFA4-EXCLUSION-REGISTER-001, R2-R5).

Offline, stdlib only. Exits 1 with one line per problem, 0 when the register is valid.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

REGISTER = Path("docs/excluded-technologies.md")
HEADER = ["id", "Technológia", "Ok", "Kapu", "Hatókör", "Forrás", "Állapot"]
CATEGORIES = {"TELJ", "INTEG", "STAB", "MIN", "LIC", "BIZT", "GYF", "SZAB", "PLAT", "TULAJ", "ELÉR"}
# A reason from this set keeps the technology out of the performance gate.
NO_GATE = {"LIC", "BIZT", "GYF", "SZAB", "PLAT", "TULAJ"}
GATE_VALUES = {"igen", "nem", "tulajdonosi döntés kell"}
ID_RE = re.compile(r"^EX-\d{3}$")
STATE_RE = re.compile(r"^(kizárva|feltételesen kizárva|feloldva \(\d{4}-\d{2}-\d{2}, .+\))$")
CODE_RE = re.compile(r"`([^`]+)`")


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
    rows: list[tuple[int, list[str]]] = []
    for number in range(start + 2, len(lines)):
        line = lines[number]
        if not line.startswith("|"):
            break
        rows.append((number + 1, split_row(line)))
    if not rows:
        return [], [f"{REGISTER}: the register table has no rows"]
    return rows, []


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
        if not STATE_RE.match(state):
            errors.append(
                f"{where}: state {state!r} is not 'kizárva', 'feltételesen kizárva' or 'feloldva (YYYY-MM-DD, …)'"
            )
        paths = CODE_RE.findall(sources)
        if not paths:
            errors.append(f"{where}: no source path in backticks")
        for source in paths:
            target = root / source
            if source.startswith("/") or ".." in Path(source).parts or not target.is_file():
                errors.append(f"{where}: source {source!r} is not a file in the repository")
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
