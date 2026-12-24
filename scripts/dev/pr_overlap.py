#!/usr/bin/env python3
"""CFA4-DEV-AI-ORCHESTRATION-001 F3 / TC-02 (GAP-C2): warn when open PRs change the same files.

Read-only. It lists the files of every open PR (REST only, through `gh api --jq`), and prints each file that
two or more PRs change, marking the shared files of `docs/coordination.md` §2.5 (codec registry, effect lists,
`i18n/*.tsv`, `docs/*-parity.md`, `Cargo.toml`, `Cargo.lock`). It warns, it never blocks and never writes:
exit 0 always, unless `--fail-on-overlap` is given (for a script, not for CI).

Usage:  scripts/dev/pr_overlap.py [--repo owner/repo] [--pr N] [--fail-on-overlap]
        --pr N  only the overlaps that involve PR N (what a session runs before it pushes).
"""

from __future__ import annotations

import argparse
import fnmatch
import json
import subprocess
import sys
from collections import defaultdict

SHARED = (
    "crates/codecs/*",
    "crates/export/src/lib.rs",
    "i18n/*.tsv",
    "docs/*-parity.md",
    "Cargo.toml",
    "Cargo.lock",
)


def is_shared(path: str) -> bool:
    return any(fnmatch.fnmatchcase(path, pattern) for pattern in SHARED)


def overlaps(files_by_pr: dict[int, set[str]]) -> dict[str, list[int]]:
    """File -> sorted PR numbers, for files that two or more PRs change."""
    owners: dict[str, list[int]] = defaultdict(list)
    for number, files in files_by_pr.items():
        for name in files:
            owners[name].append(number)
    return {name: sorted(prs) for name, prs in sorted(owners.items()) if len(prs) > 1}


def _gh(args: list[str]) -> str:
    done = subprocess.run(["gh", "api", *args], capture_output=True, text=True, check=False, timeout=60)
    if done.returncode != 0:
        raise RuntimeError(done.stderr.strip() or "gh api failed")
    return done.stdout


def open_prs(repo: str) -> list[int]:
    out = _gh([f"repos/{repo}/pulls?state=open&per_page=100", "--jq", ".[].number"])
    return [int(line) for line in out.split()]


def pr_files(repo: str, number: int) -> set[str]:
    files: set[str] = set()
    for page in range(1, 31):
        out = _gh([f"repos/{repo}/pulls/{number}/files?per_page=100&page={page}", "--jq", ".[].filename"])
        names = out.split("\n")
        found = [n for n in names if n]
        files.update(found)
        if len(found) < 100:
            break
    return files


def report(found: dict[str, list[int]], only: int | None) -> list[str]:
    lines = []
    for name, prs in found.items():
        if only is not None and only not in prs:
            continue
        mark = " [közös fájl, coordination §2.5]" if is_shared(name) else ""
        lines.append(f"{name}: " + ", ".join(f"#{n}" for n in prs) + mark)
    return lines


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", default="ubuntuokos/CFA4-editor")
    parser.add_argument("--pr", type=int, default=None)
    parser.add_argument("--fail-on-overlap", action="store_true")
    args = parser.parse_args(argv)
    try:
        files_by_pr = {n: pr_files(args.repo, n) for n in open_prs(args.repo)}
    except (RuntimeError, OSError, subprocess.TimeoutExpired, json.JSONDecodeError, ValueError) as exc:
        print(f"pr_overlap: nem sikerült lekérdezni a GitHubot ({exc}); nincs jelzés.", file=sys.stderr)
        return 0
    lines = report(overlaps(files_by_pr), args.pr)
    if not lines:
        print("Nincs átfedés a nyitott PR-ok között.")
        return 0
    print("Átfedő fájlok a nyitott PR-ok között (jelzés, nem tiltás):")
    print("\n".join(lines))
    return 1 if args.fail_on_overlap else 0


if __name__ == "__main__":
    raise SystemExit(main())
