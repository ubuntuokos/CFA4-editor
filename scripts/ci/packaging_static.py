#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Static checks of the distribution packaging (CFA4-FEJLESZTESI-ELLENOR-001, ch. 5, point 21).

Reads text only: no build, no network, no auto-fix (R6.2). Blocking (exit 1):
 (b) the i18n catalogs are in every format's file list (`package.sh` for the .deb, the tarball
     and the AppImage; each Flatpak manifest) - L-16, R5.8;
 (c) with `--base REF`: a changed file under `packaging/` adds no aarch64 / arm64 / riscv64 line
     (R5.1, L-15; existing historical lines stay until the audited removal project);
 (e) every Flatpak `--filesystem` grant is on the inventory below (L-16): widening it needs a
     reviewed change of this list together with the manifest.
Report-only (prints FINDINGS): (a) there is no package content inventory file yet (F15 owns it),
so the "inventory row missing" check cannot run.
(d) desktop-file-validate / appstreamcli and (f) latest / FFmpeg hash are run by the workflow and by
`rules_guard`.

Usage: python3 -I scripts/ci/packaging_static.py [--base REF] [root]
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

CATALOG_COPY = re.compile(r"i18n/\*\.tsv\b")
CATALOG_USERS = (
    "packaging/linux/package.sh",
    "packaging/linux/flatpak/io.github.ubuntuokos.cfa4.yml",
)
FLATPAK_MANIFESTS = (
    "packaging/linux/flatpak/io.github.ubuntuokos.cfa4.yml",
    "packaging/linux/flatpak/io.github.ubuntuokos.cfa4.bundle.yml",
)
# "xdg-run/pipewire-0" is the PipeWire socket of the live studio (CFA4-LIVE-STUDIO-001, documented in the manifest).
ALLOWED_FILESYSTEM = {"home", "/media", "/run/media", "/mnt", "xdg-run/pipewire-0"}
FILESYSTEM = re.compile(r"^\s*-\s*--filesystem=(\S+)")
OTHER_PLATFORM = re.compile(r"\b(aarch64|arm64|riscv64|riscv)\b", re.IGNORECASE)


def added_lines(root: Path, base: str) -> list[tuple[str, str]]:
    out = subprocess.run(
        ["git", "-C", str(root), "diff", "--unified=0", f"{base}...HEAD", "--", "packaging"],
        capture_output=True,
        text=True,
        check=True,
    ).stdout
    found: list[tuple[str, str]] = []
    current = ""
    for line in out.splitlines():
        if line.startswith("+++ b/"):
            current = line[6:]
        elif line.startswith("+") and not line.startswith("+++"):
            found.append((current, line[1:]))
    return found


def main(argv: list[str]) -> int:
    base = None
    args = list(argv)
    if "--base" in args:
        i = args.index("--base")
        base = args[i + 1]
        del args[i : i + 2]
    root = Path(args[0] if args else ".").resolve()
    errors: list[str] = []
    review: list[str] = []

    for rel in CATALOG_USERS:
        path = root / rel
        if not path.is_file():
            errors.append(f"{rel}: missing, so the i18n catalogs are not packaged (L-16)")
        elif not CATALOG_COPY.search(path.read_text(encoding="utf-8")):
            errors.append(f"{rel}: does not copy i18n/*.tsv into the package (L-16, R5.8)")

    for rel in FLATPAK_MANIFESTS:
        path = root / rel
        if not path.is_file():
            continue
        for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
            match = FILESYSTEM.match(line)
            if match and match.group(1) not in ALLOWED_FILESYSTEM:
                errors.append(f"{rel}:{number}: --filesystem={match.group(1)} is not on the inventory (L-16)")

    if base:
        for rel, line in added_lines(root, base):
            if OTHER_PLATFORM.search(line):
                errors.append(f"{rel}: adds a non-x86_64 line (R5.1, L-15): {line.strip()[:80]}")

    if not any((root / "packaging").glob("**/*inventory*")) and not any((root / "docs").glob("**/*package-inventory*")):
        review.append("no package content inventory file yet (F15, L-16): row checks cannot run")

    for item in errors:
        print(f"::error::{item}")
    for item in review:
        print(f"::notice::REVIEW: {item}")
    print(f"blocking problems: {len(errors)}; review items: {len(review)}")
    if review:
        print("FINDINGS")
    return 1 if errors else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
