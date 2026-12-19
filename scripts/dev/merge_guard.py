#!/usr/bin/env python3
"""CFA4-AI-ORCHESTRATION-001 F2 / WP4 (TC-01): stop a development session from merging into `main` or
getting round the CI gates.

Runs as a Claude Code `PreToolUse` hook on Bash (`.claude/settings.json`). It reads the hook JSON from stdin
and blocks, with the reason on stderr (exit 2):

* a merge into the repository: `gh pr merge`, a REST call that ends in `/merge` or `/auto_merge`
  (`gh api .../pulls/N/merge`, `.../ccr/auto_merge`);
* a `git push` whose target branch is `main` or `master` (AGENTS.md R1.7: only the merge host merges);
* getting round the gates (AGENTS.md R6.1, R6.2): `--no-verify` on `git commit` / `git push`,
  `gh workflow disable`, and writes to branch protection or rulesets.

The merge host (the `/gazda` session, which acts only on the owner's instruction, R1.17) is the one session
that may merge. It is recognised by the environment variable `CFA4_MERGE_HOST=1` in the session itself.
Setting it inside the command (`CFA4_MERGE_HOST=1 gh pr merge ...`) does not count: the command text is
checked, not only the environment. This is a guard against slips, not a security boundary; the repository
rules and the owner's approval remain the real control.

Exit 0 = allow, exit 2 = block. Any error of its own allows the command with a warning (the CI and the
repository permissions still apply).
"""

from __future__ import annotations

import json
import os
import re
import shlex
import sys

MAIN = {"main", "master"}
HOST_VAR = "CFA4_MERGE_HOST"


def _words(part: str) -> list[str]:
    try:
        return shlex.split(part)
    except ValueError:
        return part.split()


def _git_words(words: list[str]) -> list[str] | None:
    """The words after `git` (and its leading options), or None when the command is not git."""
    if "git" not in words:
        return None
    rest = words[words.index("git") + 1 :]
    while rest and rest[0].startswith("-"):
        opt = rest.pop(0)
        if opt in {"-C", "-c"} and rest:
            rest.pop(0)
    return rest


def _push_to_main(rest: list[str]) -> bool:
    args = [w for w in rest[1:] if not w.startswith("-")]
    if len(args) < 2:
        return False  # a bare push goes to the current branch's upstream; the branch guard covers it
    for spec in args[1:]:
        src, _, dst = spec.lstrip("+").partition(":")
        target = (dst or src).removeprefix("refs/heads/")
        if target in MAIN:
            return True
    return False


def violation(command: str, merge_host: bool) -> str | None:
    """The reason the command must be stopped, or None when it may run."""
    if HOST_VAR in command:
        return f"{HOST_VAR} is read from the session environment, not from the command (AGENTS.md R1.7)."
    for part in re.split(r"&&|\|\||;|\n", command):
        words = _words(part)
        text = " ".join(words)
        rest = _git_words(words)
        if rest and rest[0] in {"commit", "push"} and "--no-verify" in rest:
            return "--no-verify gets round the gates (AGENTS.md R6.1)."
        if "gh" in words and re.search(r"\bgh\s+workflow\s+disable\b", text):
            return "Disabling a workflow gets round the CI gates (AGENTS.md R6.2)."
        if "gh" in words and re.search(r"(branches/[^ ]+/protection|/rulesets?)\b", text):
            if re.search(r"(-X|--method)\s*(PUT|PATCH|POST|DELETE)|\s-f\s|\s-F\s|--input", text):
                return "Changing branch protection or rulesets gets round the CI gates (AGENTS.md R6.2)."
        if merge_host:
            continue
        if re.search(r"\bgh\s+pr\s+merge\b", text):
            return "Only the merge host merges into main (AGENTS.md R1.7); mark the PR Ready for review instead."
        if "gh" in words and re.search(r"/(pulls/\d+/(merge|ccr/auto_merge)|merges)\b", text):
            return "Only the merge host merges into main (AGENTS.md R1.7); mark the PR Ready for review instead."
        if rest and rest[0] == "push" and _push_to_main(rest):
            return "Only the merge host writes to main (AGENTS.md R1.7); push your own branch and open a PR."
    return None


def main() -> int:
    try:
        payload = json.load(sys.stdin)
        command = str((payload.get("tool_input") or {}).get("command", ""))
        reason = violation(command, os.environ.get(HOST_VAR) == "1")
    except Exception as error:  # noqa: BLE001 - a guard must never become the thing that breaks the session
        print(f"merge_guard: skipped ({error})", file=sys.stderr)
        return 0
    if reason:
        print(f"merge_guard: blocked. {reason}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
