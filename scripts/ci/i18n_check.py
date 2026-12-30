#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Fast, non-compiling checks of the interface catalogs (CFA4-FEJLESZTESI-ELLENOR-001, ch. 5, point 16-17).

Blocking (exit 1): (f) every catalog has a `.tsv.attribution` sidecar or an `ATTRIBUTION.md` row (R4.2; blocking
since owner decision 2026-12-29, the main branch was green on it); (a) every `i18n/*.tsv` line has three columns, is UTF-8, has no duplicate
(context, source) pair; (b) `{name}` placeholders match between source and translation (L-12);
(c) no translation without a source (L-12); (d) every `tv.*`, `recipe.*`, `style.*`, `sfx.*`,
`agent.*`, `story.*`, `board.*` key has an `hu` and an `es` translation (L-10, L-12); (e) translation
files exist only under `i18n/` and nothing calls `lupdate`/`lrelease` (R5.8, L-9).

Report-only (REVIEW REQUIRED, never blocks): per-catalog coverage against `hu`. Prints `FINDINGS` when there is something to look at.
It never writes a catalog and never calls the network (no auto-fix).

Usage: python3 -I scripts/ci/i18n_check.py [root]
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

PLACEHOLDER = re.compile(r"\{\w+\}")
KEY_PREFIXES = ("tv.", "recipe.", "style.", "sfx.", "agent.", "story.", "board.")
REQUIRED_LANGS = ("hu", "es")
FOREIGN_SUFFIXES = (".ts", ".qm", ".po", ".mo", ".xlf")
TOOL_CALL = re.compile(r"\b(lupdate|lrelease)\b")
TOOL_SUFFIXES = {".py", ".rs", ".sh", ".yml", ".yaml", ".toml", ".txt", ".cmake"}
SKIP_TOOL_SCAN = (
    "vendor/",
    "docs/",
    "scripts/ci/i18n_check.py",
    "scripts/ci/test_i18n_check.py",
    "scripts/ci/rules_guard.py",
)
PARTIAL = {"en", "en-gb", "en-au"}
# The entries-vs-hu share is informational (hu also holds engine labels); only a large gap is flagged.
COVERAGE = 0.90


def tracked(root: Path) -> list[str]:
    out = subprocess.run(["git", "-C", str(root), "ls-files"], capture_output=True, text=True, check=True).stdout
    return out.splitlines()


def parse(path: Path, errors: list[str]) -> dict[tuple[str, str], str]:
    rel = f"i18n/{path.name}"
    try:
        text = path.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        errors.append(f"{rel}: not UTF-8")
        return {}
    entries: dict[tuple[str, str], str] = {}
    for number, line in enumerate(text.splitlines(), 1):
        if not line.strip() or line.startswith("#"):
            continue
        cols = line.split("\t")
        if len(cols) != 3:
            errors.append(f"{rel}:{number}: {len(cols)} columns, expected 3")
            continue
        context, source, translation = cols
        if not source:
            errors.append(f"{rel}:{number}: translation without a source")
            continue
        if not translation:
            errors.append(f"{rel}:{number}: empty translation")
            continue
        if (context, source) in entries:
            errors.append(f"{rel}:{number}: duplicate entry {context!r}/{source[:40]!r}")
            continue
        if sorted(PLACEHOLDER.findall(source)) != sorted(PLACEHOLDER.findall(translation)):
            errors.append(f"{rel}:{number}: placeholders differ: {source[:50]!r}")
        entries[(context, source)] = translation
    return entries


def key_of(context: str, source: str) -> str | None:
    for candidate in (context, source):
        if candidate.startswith(KEY_PREFIXES):
            return candidate
    return None


def main() -> int:
    root = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    errors: list[str] = []
    review: list[str] = []
    catalogs = {p.stem: parse(p, errors) for p in sorted((root / "i18n").glob("*.tsv"))}

    # (d) required keys have hu and es
    keys = {k for entries in catalogs.values() for (c, s) in entries if (k := key_of(c, s))}
    for lang in REQUIRED_LANGS:
        have = {k for (c, s) in catalogs.get(lang, {}) if (k := key_of(c, s))}
        for key in sorted(keys - have):
            errors.append(f"i18n/{lang}.tsv: key {key!r} has no {lang} translation")

    # (e) translation files only in i18n/, no lupdate/lrelease
    files = tracked(root)
    for rel in files:
        if rel.startswith(("vendor/", "i18n/")):
            continue
        if rel.endswith(FOREIGN_SUFFIXES):
            errors.append(f"{rel}: translation file outside i18n/ (R5.8, L-9)")
    for rel in files:
        if rel.startswith(SKIP_TOOL_SCAN) or Path(rel).suffix not in TOOL_SUFFIXES:
            continue
        try:
            text = (root / rel).read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for number, line in enumerate(text.splitlines(), 1):
            if TOOL_CALL.search(line):
                errors.append(f"{rel}:{number}: lupdate/lrelease is not used (R5.8, L-9)")

    # coverage (report-only) and sidecars (blocking, R4.2)
    base = len(catalogs.get("hu", {}))
    try:
        attribution_md = (root / "ATTRIBUTION.md").read_text(encoding="utf-8")
    except OSError:
        attribution_md = ""
    lines = ["| catalog | entries | vs hu | sidecar | ATTRIBUTION.md row |", "|---|---|---|---|---|"]
    for lang, entries in catalogs.items():
        share = len(entries) / base if base else 0.0
        sidecar = (root / "i18n" / f"{lang}.tsv.attribution").exists()
        row = f"i18n/{lang}.tsv" in attribution_md
        lines.append(
            f"| {lang} | {len(entries)} | {share:.1%} | {'yes' if sidecar else 'no'} | {'yes' if row else 'no'} |"
        )
        if lang not in PARTIAL and share < COVERAGE:
            review.append(f"{lang}: {share:.1%} of the hu entries (below {COVERAGE:.0%})")
        if not sidecar and not row:
            errors.append(f"i18n/{lang}.tsv: neither a .tsv.attribution sidecar nor an ATTRIBUTION.md row (R4.2)")
    print("\n".join(lines))
    for item in errors:
        print(f"::error::{item}")
    for item in review:
        print(f"::notice::REVIEW: {item}")
    print(f"blocking problems: {len(errors)}; review items: {len(review)}")
    if review:
        print("FINDINGS")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main())
