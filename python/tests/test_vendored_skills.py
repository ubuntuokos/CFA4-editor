"""The vendored skill manager is what ``scripts/dev/vendor_skills.py`` copied (CFA4-SKILLS-PLAN-001, D54)."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def test_the_copies_match_the_ledger() -> None:
    ledger = json.loads((ROOT / "scripts" / "dev" / "vendor_skills.json").read_text(encoding="utf-8"))
    assert len(ledger["source_commit"]) == 40 and ledger["files"]
    changed = [p for p, digest in ledger["files"].items() if not (ROOT / p).is_file() or hashlib.sha256((ROOT / p).read_bytes()).hexdigest() != digest]
    assert changed == [], "edit these in CFA4-AI_modules, then run scripts/dev/vendor_skills.py"


def test_no_unlisted_file_sits_beside_the_copies() -> None:
    ledger = json.loads((ROOT / "scripts" / "dev" / "vendor_skills.json").read_text(encoding="utf-8"))
    for directory in (ROOT / "crates" / "skills", ROOT / "python" / "cfa4_devtools" / "skillqa"):
        here = {p.relative_to(ROOT).as_posix() for p in directory.rglob("*") if p.is_file() and "__pycache__" not in p.parts}
        assert here <= set(ledger["files"])
