#!/usr/bin/env python3
"""Copies the skill manager from ``CFA4-AI_modules`` into this repository, byte for byte, from one pinned
commit (CFA4-SKILLS-PLAN-001 chapter 16, D54). The copies are not edited here: a change is made upstream,
then ``REV`` moves and this script runs again. ``scripts/dev/vendor_skills.json`` records the SHA-256 of
every copy and ``python/tests/test_vendored_skills.py`` compares them.

The translations (``i18n/*.tsv``) are shared files: only the skill rows are added there, by hand.

Usage: python3 scripts/dev/vendor_skills.py <path-to-a-CFA4-AI_modules-checkout>
"""

from __future__ import annotations

import hashlib
import json
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
LEDGER = ROOT / "scripts" / "dev" / "vendor_skills.json"
URL = "https://github.com/ubuntuokos/CFA4-AI_modules"
# CFA4-AI_modules #802
REV = "fead036846edd60b545776ed52ef37f6ed7a3cbf"

# Copied to the same path here. A directory ends with "/".
PATHS = (
    "crates/skills/",
    "crates/engine/src/skills.rs",
    "python/cfa4_devtools/skillqa/",
    "python/cfa4_devtools/skillspector_licences.py",
    "python/cfa4_qt/panels/skills.py",
    "python/tests/test_qt_skills.py",
    "python/tests/test_skillqa_",
    "python/tests/test_skillspector_integration.py",
    "scripts/dev/install-skillspector.sh",
    "scripts/dev/skillspector.sh",
    "docs/development/skillspector.md",
    # the packaged entry point and the scanner installer with its pins (SKILLEVALUATOR-001 PK-1..PK-3)
    "config/dev/skillqa-policy.toml",
    "docs/development/skillevaluator/schemas/",
    "docs/development/skillevaluator/skillspector-2.13.7.lock",
    "docs/development/skillevaluator/skillspector-2.13.7.build.lock",
    "docs/development/skillevaluator/skillspector-version.env",
    "docs/third-party/skillspector/",
    "packaging/linux/stage-skillqa.sh",
    "packaging/linux/install-scanner.sh",
    "python/tests/skillqa_corpus/",
)


def git(repo: Path, *args: str) -> bytes:
    return subprocess.run(["git", "-C", str(repo), *args], check=True, capture_output=True).stdout


def wanted(path: str) -> bool:
    return any(path == p or (p.endswith(("/", "_")) and path.startswith(p)) for p in PATHS)


def main(argv: list[str]) -> int:
    if len(argv) != 1:
        print(__doc__, file=sys.stderr)
        return 2
    upstream = Path(argv[0])
    files: dict[str, str] = {}
    for line in git(upstream, "ls-tree", "-r", REV).decode().splitlines():
        meta, path = line.split("\t", 1)
        if not wanted(path):
            continue
        data = git(upstream, "show", f"{REV}:{path}")
        target = ROOT / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(data)
        target.chmod(0o755 if meta.startswith("100755") else 0o644)
        files[path] = hashlib.sha256(data).hexdigest()
    old = json.loads(LEDGER.read_text(encoding="utf-8"))["files"] if LEDGER.is_file() else {}
    for gone in sorted(set(old) - set(files)):
        (ROOT / gone).unlink(missing_ok=True)
    LEDGER.write_text(json.dumps({"source_repository": URL, "source_commit": REV, "files": dict(sorted(files.items()))}, indent=1) + "\n", encoding="utf-8")
    print(f"{len(files)} files from {REV[:12]}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
