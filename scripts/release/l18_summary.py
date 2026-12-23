#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Per-format L-18 evidence table for the job summary (CFA4-FEJLESZTESI-ELLENOR-001, ch. 5, point 23).

Reads the finished build output and prints a Markdown table: one row per L-18 point, one column per
package format. A cell says PROVEN only when this run holds the evidence; everything else says
NOT PROVEN (R8: missing evidence is never PASS). It builds nothing, installs nothing and makes no
network call, so it adds no second packaging flow. The checks themselves are done by
`verify_cfa4_packages.py` (run by the build step, `--audit-ok`) and by the F15 / TV-K3 work.

Usage: l18_summary.py --dist DIR [--audit-ok true|false] [--f5-report FILE]
"""

from __future__ import annotations

import argparse
import hashlib
import sys
from pathlib import Path

FORMATS = {
    "deb": ".deb",
    "AppImage": ".AppImage",
    "Flatpak": ".flatpak",
    "tar.gz": "-x86_64.tar.gz",
}
PROVEN = "PROVEN"
NOT = "NOT PROVEN"


def sums(dist: Path) -> dict[str, str]:
    path = dist / "SHA256SUMS"
    found: dict[str, str] = {}
    if path.is_file():
        for line in path.read_text(encoding="utf-8").splitlines():
            parts = line.split()
            if len(parts) == 2:
                found[parts[1].lstrip("*")] = parts[0]
    return found


def digest(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def package_of(dist: Path, suffix: str) -> Path | None:
    for path in sorted(dist.glob("cfa4-*")):
        if path.name.endswith(suffix) and "-source" not in path.name and "restricted" not in path.name:
            return path
    return None


def table(dist: Path, audit_ok: bool, f5_report: Path | None) -> str:
    listed = sums(dist)
    packages = {fmt: package_of(dist, suffix) for fmt, suffix in FORMATS.items()}
    present = {fmt: (PROVEN if p is not None else NOT) for fmt, p in packages.items()}
    sha = {}
    for fmt, p in packages.items():
        ok = p is not None and listed.get(p.name) == digest(p)
        sha[fmt] = PROVEN if ok else NOT
    audit = {fmt: (PROVEN if audit_ok and p is not None else NOT) for fmt, p in packages.items()}
    f5 = PROVEN if f5_report is not None and f5_report.is_file() and f5_report.stat().st_size > 0 else NOT
    rows = [
        ("Package built", present),
        ("(4) SHA-256 of the package matches SHA256SUMS (recomputed here)", sha),
        (
            "(1)(4)(5) Audit passed: catalogs packaged, contents, docs incl. SBOM `cfa4.cdx.json`, FFmpeg pin",
            audit,
        ),
        ("(4) Staged runtime report (F5) present", {fmt: f5 for fmt in packages}),
        ("(1) Language switch hu/en/es on the installed package", {fmt: NOT for fmt in packages}),
        ("(2) Recipes folder is the packaged data (L-4)", {fmt: NOT for fmt in packages}),
        ("(3) `--smoke --screenshot` on the installed package", {fmt: NOT for fmt in packages}),
        ("(5) `cargo deny` of the packaged build", {fmt: NOT for fmt in packages}),
        ("(6) No model in the package (L-6)", {fmt: NOT for fmt in packages}),
    ]
    head = "| L-18 point | " + " | ".join(FORMATS) + " |"
    sep = "|---|" + "---|" * len(FORMATS)
    body = ["| " + label + " | " + " | ".join(cells[f] for f in FORMATS) + " |" for label, cells in rows]
    note = (
        "\nNOT PROVEN means this run holds no evidence; it is not a failure and not a pass "
        "(the installed-package checks belong to F15 and TV-K3). Nothing was published (RELEASE HOLD)."
    )
    return "\n".join([head, sep, *body]) + "\n" + note


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--dist", type=Path, required=True)
    parser.add_argument("--audit-ok", default="false")
    parser.add_argument("--f5-report", type=Path)
    args = parser.parse_args(argv)
    print(table(args.dist, args.audit_ok.lower() == "true", args.f5_report))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
