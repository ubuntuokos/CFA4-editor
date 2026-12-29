#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""One project, one plan file (AGENTS.md R1.14b, docs/plans/CFA4-EGY-PROJEKT-EGY-TERV-001.md).

The project register is `docs/plans/README.md`. This check fails when:
  1. a file or folder at the top of `docs/plans/` belongs to no registered project: it is neither
     `<PROJECT-ID>.md` (the project's plan file), nor `<PROJECT-ID>/` (its folder for machine data),
     nor on the list of files still to be merged;
  2. a project folder `<PROJECT-ID>/` holds a Markdown file (text goes into the plan file), or, with
     `--base REF`, a folder still to be merged gained a Markdown file that the base did not have;
  3. the register is malformed: unknown state, duplicate project, a plan file that is missing
     although the project is not marked as still to be merged, a to-be-merged entry of an unknown
     project or of a path that does not exist;
  4. with `--base REF`: the list of files still to be merged gained a path that the base did not
     list (the list only shrinks; a project merges its files and removes their lines). A `--base`
     that names no commit is an error; a base commit without a register is the first rollout.

    The check also reads `docs/coordination-exceptions.md` (owner exceptions, coordination.md
    §2.15) from the base commit (`--base`), not from the PR's own files: when an exception in the
    base is valid for this check and PR at the current time, the check passes (`--pr N` or the pull
    request number from the GitHub event). An expired exception does not count. Without `--base`
    the check applies no exception (there is no base source).

    python3 scripts/ci/check_plan_index.py [--root DIR] [--base GIT-REF] [--pr NUMBER]
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
from dataclasses import dataclass, field
from datetime import UTC, datetime
from pathlib import Path
from zoneinfo import ZoneInfo

PLANS = Path("docs/plans")
REGISTER = PLANS / "README.md"
EXCEPTIONS = Path("docs/coordination-exceptions.md")
EXCEPTIONS_HEADING = "## Kivételek"
CHECK_NAMES = {"cfa4-plan-index", "cargo-check"}
TIMEZONE = ZoneInfo("Europe/Budapest")
# "kanonikus-plans": the plan lives in CFA4-Plans only (AGENTS.md R1.14d); the plan file may be missing here.
STATES = {"fut", "vár", "lezárt", "összevonandó", "nincs megadva", "kanonikus-plans"}
NO_LOCAL_FILE_STATES = {"összevonandó", "kanonikus-plans"}
ID_FORMAT = re.compile(r"^[A-Za-z0-9][A-Za-z0-9._-]*$")
ROW = re.compile(r"^\|\s*`?([^|`]+?)`?\s*\|[^|]*\|\s*([^|]+?)\s*\|\s*([^|]*?)\s*\|\s*$")
PENDING = re.compile(r"^- \[`([^`]+)`\]\(([^)\s]+)\) → `?([^`\s]+)`?\s*$")
# The first register (plan 1.1) listed pending files without a link; accepted only when reading a base register.
LEGACY_PENDING = re.compile(r"^- `([^`]+)` → `?([^`\s]+)`?\s*$")
# Exception target: `#PR`, `<check name>` or `#PR/<check name>` (a slash needs a check name).
EXCEPTION_TARGET = re.compile(r"^(?:#[0-9]+(?:/[A-Za-z0-9._-]+)?|[A-Za-z0-9][A-Za-z0-9._-]*)$")
PROJECTS_HEADING = "## Projektek"
PENDING_HEADING = "## Összevonandó fájlok"


@dataclass
class Register:
    projects: dict[str, str] = field(default_factory=dict)  # id -> state
    pending: dict[str, str] = field(default_factory=dict)  # path relative to docs/plans -> project id
    errors: list[str] = field(default_factory=list)


def parse(text: str, *, legacy: bool = False) -> Register:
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
            old = LEGACY_PENDING.match(line) if legacy and not found else None
            if old:
                reg.pending[old.group(1)] = old.group(2)
                continue
            if not found:
                reg.errors.append(f"README.md:{number}: expected - [`path`](path) → PROJECT-ID: {line.strip()}")
                continue
            path, target, pid = found.group(1), found.group(2), found.group(3)
            if target != path:
                reg.errors.append(f"README.md:{number}: the link of {path} points to {target}")
            if path in reg.pending:
                reg.errors.append(f"README.md:{number}: {path} is listed twice")
            reg.pending[path] = pid
    return reg


def _covered(rel: str, pending: dict[str, str]) -> bool:
    return rel in pending or any(p.endswith("/") and rel.startswith(p) for p in pending)


@dataclass
class Base:
    register: str | None  # the base's register text; None when the base has none (first rollout)
    files: set[str]  # paths under docs/plans in the base commit, relative to docs/plans
    exceptions: str | None = None  # the base's exceptions text; None when the base has none


def check(root: Path, base: Base | None = None) -> list[str]:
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
        if state not in NO_LOCAL_FILE_STATES and not (plans / f"{pid}.md").is_file():
            errors.append(f"{pid}: plan file {pid}.md is missing (state {state!r})")

    for entry in sorted(plans.iterdir()):
        name = entry.name
        if name == "README.md":
            continue
        rel = name + "/" if entry.is_dir() else name
        if _covered(rel, reg.pending):
            if entry.is_dir() and base is not None:
                for inner in sorted(entry.rglob("*.md")):
                    inner_rel = inner.relative_to(plans).as_posix()
                    if inner_rel not in base.files and inner_rel not in reg.pending:
                        errors.append(
                            f"{inner_rel}: new text in a folder still to be merged; it goes into the plan file "
                            "of its project as a chapter (R1.14b)"
                        )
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
            "a new stage, report, validation or change is a chapter of it, not a new file (R1.14b). "
            "If it is a new project the owner approved, add its row to docs/plans/README.md and quote "
            "the approval in the PR description"
        )

    if base is not None and base.register is not None:
        base_reg = parse(base.register, legacy=True)
        for path in sorted(set(reg.pending) - set(base_reg.pending)):
            # A base project row whose own file moves under a larger project is a regrouping, not new text.
            stem = path[: -len(".md")] if path.endswith(".md") else ""
            if stem in base_reg.projects and stem not in reg.projects:
                continue
            errors.append(f"to be merged: {path} is new on the list; the list only shrinks (R1.14b)")
    return errors


def _git(root: Path, *args: str) -> subprocess.CompletedProcess[str]:
    return subprocess.run(["git", "-C", str(root), *args], capture_output=True, text=True, check=False)


def load_base(root: Path, ref: str) -> Base | str:
    """The base commit's register and file list, or an error message when `ref` names no commit."""
    commit = _git(root, "rev-parse", "--verify", "--quiet", f"{ref}^{{commit}}")
    if commit.returncode != 0:
        return f"--base {ref}: no such commit"
    sha = commit.stdout.strip()
    listing = _git(root, "ls-tree", "-r", "--name-only", sha, "--", PLANS.as_posix())
    if listing.returncode != 0:
        return f"--base {ref}: cannot list {PLANS}: {listing.stderr.strip()}"
    prefix = PLANS.as_posix() + "/"
    files = {line[len(prefix) :] for line in listing.stdout.splitlines() if line.startswith(prefix)}
    register: str | None = None
    if REGISTER.relative_to(PLANS).as_posix() in files:
        shown = _git(root, "show", f"{sha}:{REGISTER.as_posix()}")
        if shown.returncode != 0:
            return f"--base {ref}: cannot read {REGISTER}: {shown.stderr.strip()}"
        register = shown.stdout
    listed_exceptions = _git(root, "ls-tree", sha, "--", EXCEPTIONS.as_posix())
    if listed_exceptions.returncode != 0:
        return f"--base {ref}: cannot list {EXCEPTIONS}: {listed_exceptions.stderr.strip()}"
    exceptions: str | None = None
    if listed_exceptions.stdout.strip():
        shown_exceptions = _git(root, "show", f"{sha}:{EXCEPTIONS.as_posix()}")
        if shown_exceptions.returncode != 0:
            return f"--base {ref}: cannot read {EXCEPTIONS}: {shown_exceptions.stderr.strip()}"
        exceptions = shown_exceptions.stdout
    return Base(register=register, files=files, exceptions=exceptions)


@dataclass
class ExceptionEntry:
    target: str
    reason: str
    owner: str
    expires: datetime
    line: int


def parse_exceptions(text: str) -> tuple[list[ExceptionEntry], list[str]]:
    """Read the `## Kivételek` section: one `- target | reason | owner | expiry` line per exception."""
    entries: list[ExceptionEntry] = []
    errors: list[str] = []
    in_section = False
    for number, line in enumerate(text.splitlines(), start=1):
        if line.startswith("## "):
            in_section = line.strip() == EXCEPTIONS_HEADING
            continue
        if not in_section or not line.strip():
            continue
        if not line.startswith("- "):
            errors.append(f"{EXCEPTIONS}:{number}: only `- target | reason | owner | expiry` lines belong here")
            continue
        parts = [p.strip() for p in line[2:].split("|")]
        if len(parts) != 4 or not all(parts):
            errors.append(f"{EXCEPTIONS}:{number}: expected 4 non-empty fields separated by `|`")
            continue
        target, reason, owner, expiry_text = parts
        if not EXCEPTION_TARGET.match(target):
            errors.append(f"{EXCEPTIONS}:{number}: target {target!r} is not `#PR`, `<check name>` or `#PR/<check name>`")
            continue
        try:
            # An ambiguous repeated local time (DST fall-back) is its first occurrence: fold=0.
            expires = datetime.strptime(expiry_text, "%Y-%m-%d %H:%M").replace(tzinfo=TIMEZONE, fold=0)
        except ValueError:
            errors.append(f"{EXCEPTIONS}:{number}: expiry {expiry_text!r} is not `YYYY-MM-DD HH:MM`")
            continue
        entries.append(ExceptionEntry(target=target, reason=reason, owner=owner, expires=expires, line=number))
    return entries, errors


def _target_matches(target: str, check_name: str, pr: int | None) -> bool:
    if check_name not in CHECK_NAMES:
        return False
    if target.startswith("#"):
        pr_text, _, check_part = target[1:].partition("/")
        # A PR-scoped exception needs a known, matching PR; without one it does not count.
        if not pr_text.isdigit() or pr is None or int(pr_text) != pr:
            return False
        return check_part == check_name if check_part else True
    return target == check_name


def _utc_instant(value: datetime) -> datetime | None:
    """The UTC instant of `value`, or None when it falls below year 1 (always in the past)."""
    try:
        return value.astimezone(UTC)
    except OverflowError:
        return None


def valid_exceptions(
    text: str | None, check_name: str, pr: int | None, now: datetime | None = None
) -> tuple[list[str], list[ExceptionEntry]]:
    """Return (malformed-line errors, active exceptions) for this check and PR.

    `text` is the exceptions register of the base commit; None means no source, so no exception.
    """
    if text is None:
        return [], []
    entries, errors = parse_exceptions(text)
    if now is None:
        now = datetime.now(TIMEZONE)
    # Compare instants in UTC: equal tzinfo objects would otherwise compare wall times and ignore fold.
    now_utc = _utc_instant(now)
    if now_utc is None:
        return errors, []
    active = []
    for e in entries:
        expires_utc = _utc_instant(e.expires)
        if expires_utc is not None and expires_utc > now_utc and _target_matches(e.target, check_name, pr):
            active.append(e)
    return errors, active


MERGE_GROUP_REF = re.compile(r"refs/heads/gh-readonly-queue/(?:[^/]+/)*pr-([0-9]+)-[0-9a-fA-F]+")


def _pr_from_event() -> int | None:
    event_path = os.environ.get("GITHUB_EVENT_PATH")
    if not event_path:
        return None
    try:
        event = json.loads(Path(event_path).read_text(encoding="utf-8"))
        number = event.get("pull_request", {}).get("number") or event.get("number")
        if number is not None:
            return int(number)
        # merge_group has no pull_request object: the PR is only in head_ref
        # (`refs/heads/gh-readonly-queue/<base>/pr-<N>-<sha>`); match a single-PR group only.
        head_ref = event.get("merge_group", {}).get("head_ref")
        found = MERGE_GROUP_REF.fullmatch(head_ref) if isinstance(head_ref, str) else None
        if found and head_ref.count("/pr-") == 1:
            return int(found.group(1))
        return None
    except (OSError, ValueError, TypeError, AttributeError):
        return None


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=Path("."))
    parser.add_argument("--base", help="git ref of the PR base; enables the shrink-only check")
    parser.add_argument("--pr", type=int, help="pull request number for owner exceptions")
    args = parser.parse_args(argv)
    base: Base | None = None
    if args.base:
        loaded = load_base(args.root, args.base)
        if isinstance(loaded, str):
            print(f"::error::{loaded}" if "GITHUB_ACTIONS" in os.environ else loaded)
            return 2
        base = loaded
    errors = check(args.root, base)
    if errors:
        pr = args.pr if args.pr is not None else _pr_from_event()
        if base is None:
            print("plan index: a tulajdonosi kivételhez --base kell (a nyilvántartás a báziscommitból olvasódik)")
        exception_errors, active = valid_exceptions(
            base.exceptions if base is not None else None, "cfa4-plan-index", pr
        )
        errors.extend(exception_errors)
        if active and not exception_errors:
            for entry in active:
                print(f"plan index: ok (tulajdonosi kivétel, lejár: {entry.expires:%Y-%m-%d %H:%M}, sor {entry.line})")
            return 0
    for error in errors:
        print(f"::error::{error}" if "GITHUB_ACTIONS" in os.environ else error)
    if errors:
        print(f"plan index: {len(errors)} problem(s)", file=sys.stderr)
        return 1
    print("plan index: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
