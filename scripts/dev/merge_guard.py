#!/usr/bin/env python3
"""CFA4-AI-ORCHESTRATION-001 F2 / WP4 (TC-01): stop a development session from merging into `main` or
getting round the CI gates.

Runs as a Claude Code `PreToolUse` hook on Bash (`.claude/settings.json`). It reads the hook JSON from stdin,
splits the command line into commands (quotes respected; `&&`, `||`, `;`, `|`, `&`, newline), looks at every
word as a possible program (wrappers, `then`, `do` cannot hide it) and into `sh -c '...'` and `eval` and blocks, with the reason on stderr (exit 2):

* a merge into the repository: `gh pr merge`, a write to a `/pulls/N/merge`, `/merges` or `/auto_merge`
  endpoint (`gh api`, `curl`, `wget`);
* a `git push` whose target is `main` or `master`, also an implicit one (a bare `git push`, `HEAD`) and
  `--all` / `--mirror` (AGENTS.md R1.7: only the merge host merges);
* getting round the gates (AGENTS.md R6.1, R6.2): `--no-verify` / `-n` on `git commit`, `--no-verify` on
  `git push`, `gh workflow disable`, and writes to branch protection or rulesets.

Reading is allowed: `gh api` with an explicit or implied GET is not a write, and a command that only mentions
a phrase (a commit message, `grep`) is not that command.

The merge host (the `/gazda` session, which acts only on the owner's instruction, R1.17) is the one session
that may merge. It is recognised by the environment variable `CFA4_MERGE_HOST=1` in the session itself.
Assigning it inside a command (`CFA4_MERGE_HOST=1 gh pr merge ...`) is blocked: the role comes from the
session, not from the command. This is a guard against slips, not a security boundary; the repository
permissions and the owner's approval remain the real control.

Exit 0 = allow, exit 2 = block. Any error of its own allows the command with a warning (the CI and the
repository permissions still apply).
"""

from __future__ import annotations

import json
import os
import re
import shlex
import subprocess
import sys

MAIN = {"main", "master"}
HOST_VAR = "CFA4_MERGE_HOST"
SHELLS = {"sh", "bash", "zsh", "dash", "ksh"}
SEPARATORS = {";", "&", "&&", "|", "||", "\n", "(", ")"}
MAX_DEPTH = 4

GIT_VALUE_OPTS = {"-C", "-c", "--git-dir", "--work-tree", "--namespace"}
PUSH_VALUE_OPTS = {"-o", "--push-option", "--receive-pack", "--exec", "--repo", "--force-with-lease-x"}
GH_API_VALUE_OPTS = {
    "-X", "--method", "-f", "--raw-field", "-F", "--field", "-H", "--header", "-q", "--jq",
    "-t", "--template", "--input", "--hostname", "--cache", "-p", "--preview",
}  # fmt: skip
GH_API_FIELD_OPTS = {"-f", "--raw-field", "-F", "--field", "--input"}
CURL_DATA = re.compile(r"^(-d|--data(-\w+)?|--json|-F|--form|-T|--upload-file)$")
MERGE_ENDPOINT = re.compile(r"/(pulls/\d+/(merge|ccr/auto_merge)|merges)(\?.*)?$")
GATE_ENDPOINT = re.compile(r"(branches/[^/\s]+/protection|/rulesets?)(/|\?|$)")


def _tokens(command: str) -> list[str]:
    lex = shlex.shlex(command, posix=True, punctuation_chars=";&|()\n")
    lex.whitespace = " \t\r"
    lex.whitespace_split = True
    lex.commenters = ""  # a comment must not swallow the newline: its text is scanned too (blocks more, never less)
    return list(lex)


def _segments(command: str) -> list[list[str]]:
    """The commands of a command line, each as its words. Unbalanced quotes fall back to a plain split."""
    try:
        words = _tokens(command)
    except ValueError:
        words = command.split()
    out: list[list[str]] = [[]]
    for word in words:
        if word in SEPARATORS:
            out.append([])
        else:
            out[-1].append(word)
    return [seg for seg in out if seg]


def _current_branch(repo: str | None, cwd: str | None) -> str | None:
    """The checked-out branch of the repository the command runs in, or None when it cannot be told."""
    cmd = ["git"] + (["-C", repo] if repo else []) + ["symbolic-ref", "--short", "-q", "HEAD"]
    try:
        out = subprocess.run(cmd, capture_output=True, text=True, cwd=cwd, timeout=5, check=False)
    except (OSError, subprocess.SubprocessError):
        return None
    return out.stdout.strip() or None


def _git(after: list[str]) -> tuple[str | None, list[str]]:
    """(repo from -C, the words after git's own options, starting with the subcommand)."""
    rest = list(after)
    repo: str | None = None
    while rest and rest[0].startswith("-"):
        opt = rest.pop(0)
        if opt in GIT_VALUE_OPTS and rest:
            value = rest.pop(0)
            if opt == "-C":
                repo = value
    return repo, rest


def _push_problem(args: list[str], repo: str | None, cwd: str | None, merge_host: bool) -> str | None:
    if "--no-verify" in args:
        return "--no-verify gets round the gates (AGENTS.md R6.1)."
    if merge_host:
        return None
    if "--all" in args or "--mirror" in args:
        return "A push of all branches can write to main (AGENTS.md R1.7); push your own branch by name."
    positional: list[str] = []
    skip = False
    for arg in args:
        if skip:
            skip = False
        elif arg in PUSH_VALUE_OPTS:
            skip = True
        elif not arg.startswith("-"):
            positional.append(arg)
    specs = positional[1:]  # the first positional is the remote
    current = _current_branch(repo, cwd)
    if not specs:
        specs = ["HEAD"] if current is None else [current]
    for spec in specs:
        src, _, dst = spec.lstrip("+").partition(":")
        target = (dst or src).removeprefix("refs/heads/")
        if target == "HEAD" or (not dst and src == "HEAD"):
            target = current or ""
        if target in MAIN:
            return "Only the merge host writes to main (AGENTS.md R1.7); push your own branch and open a PR."
    return None


def _gh_api(args: list[str]) -> tuple[str, str]:
    """(effective HTTP method, endpoint) of a `gh api` call."""
    method = ""
    fields = False
    endpoint = ""
    skip = False
    for index, arg in enumerate(args):
        if skip:
            skip = False
            continue
        if arg.startswith("--method="):
            method = arg.split("=", 1)[1]
        elif arg.startswith("-X") and len(arg) > 2 and not arg.startswith("--"):
            method = arg[2:]
        elif arg in {"-X", "--method"}:
            method = args[index + 1] if index + 1 < len(args) else ""
            skip = True
        elif arg in GH_API_VALUE_OPTS:
            fields = fields or arg in GH_API_FIELD_OPTS
            skip = True
        elif arg.split("=", 1)[0] in GH_API_FIELD_OPTS and "=" in arg and arg.startswith("--"):
            fields = True
        elif re.match(r"^-[fF].+", arg):
            fields = True  # compact -fname=value / -Fname=value
        elif not arg.startswith("-") and not endpoint:
            endpoint = arg
    return (method.upper() or ("POST" if fields else "GET")), endpoint


def _http(args: list[str]) -> tuple[str, list[str]]:
    """(method, every URL) of a curl/wget call."""
    method = ""
    data = False
    urls: list[str] = []
    for index, arg in enumerate(args):
        if arg in {"-X", "--request"} and index + 1 < len(args):
            method = args[index + 1]
        elif arg.startswith("--request="):
            method = arg.split("=", 1)[1]
        elif arg.startswith("-X") and len(arg) > 2 and not arg.startswith("--"):
            method = arg[2:]
        elif CURL_DATA.match(arg) or arg.startswith("--data") or arg.startswith("--post"):
            data = True
        elif arg.startswith(("http://", "https://")):
            urls.append(arg)
    return (method.upper() or ("POST" if data else "GET")), urls


def _endpoint_problem(method: str, endpoint: str, merge_host: bool) -> str | None:
    if method == "GET":
        return None
    if GATE_ENDPOINT.search(endpoint):
        return "Changing branch protection or rulesets gets round the CI gates (AGENTS.md R6.2)."
    if not merge_host and MERGE_ENDPOINT.search(endpoint):
        return "Only the merge host merges into main (AGENTS.md R1.7); mark the PR Ready for review instead."
    return None


def _gh_flags_dropped(args: list[str]) -> list[str]:
    out: list[str] = []
    skip = False
    for arg in args:
        if skip:
            skip = False
        elif arg in {"-R", "--repo", "--hostname"}:
            skip = True
        elif not arg.startswith(("--repo=", "--hostname=")):
            out.append(arg)
    return out


COMMIT_VALUE_OPTS = {
    "-m", "-F", "-C", "-c", "-t", "--message", "--file", "--reuse-message", "--reedit-message",
    "--template", "--author", "--date", "--cleanup", "--fixup", "--squash",
}  # fmt: skip
SHELL_C = re.compile(r"^-[A-Za-z]*c[A-Za-z]*$")


def _commit_problem(args: list[str]) -> str | None:
    skip = False
    for arg in args:
        if skip:
            skip = False
        elif arg == "--":
            break
        elif arg in COMMIT_VALUE_OPTS:
            skip = True
        elif arg == "--no-verify" or re.match(r"^-[A-Za-z]*n[A-Za-z]*$", arg):
            return "--no-verify gets round the gates (AGENTS.md R6.1)."
    return None


def _gh_problem(args: list[str], merge_host: bool) -> str | None:
    gargs = _gh_flags_dropped(args)
    if gargs[:2] == ["workflow", "disable"]:
        return "Disabling a workflow gets round the CI gates (AGENTS.md R6.2)."
    if gargs[:2] == ["pr", "merge"] and not merge_host:
        return "Only the merge host merges into main (AGENTS.md R1.7); mark the PR Ready for review instead."
    if gargs[:1] == ["api"]:
        method, endpoint = _gh_api(gargs[1:])
        return _endpoint_problem(method, endpoint, merge_host)
    return None


def _check(words: list[str], merge_host: bool, cwd: str | None, depth: int) -> str | None:
    """Look at every word of a command as a possible program: a wrapper (`sudo -u root git ...`), a shell
    control word (`then gh pr merge`) or a nested shell cannot hide the command. A quoted argument is one
    word, so a commit message that mentions `gh pr merge` is not that command."""
    for index, word in enumerate(words):
        prog = os.path.basename(word)
        rest = words[index + 1 :]
        if prog in SHELLS or prog == "eval":
            command = " ".join(rest) if prog == "eval" else None
            if prog in SHELLS:
                for at, arg in enumerate(rest):
                    if SHELL_C.match(arg):
                        command = rest[at + 1] if at + 1 < len(rest) else None
                        break
            if command is not None:
                if depth >= MAX_DEPTH:
                    return "A shell nested too deeply to check; the guard blocks what it cannot read."
                problem = _scan(command, merge_host, cwd, depth + 1)
                if problem:
                    return problem
        elif prog == "git":
            repo, after = _git(rest)
            if not after:
                continue
            if after[0] == "commit":
                problem = _commit_problem(after[1:])
            elif after[0] == "push":
                problem = _push_problem(after[1:], repo, cwd, merge_host)
            else:
                problem = None
            if problem:
                return problem
        elif prog == "gh":
            problem = _gh_problem(rest, merge_host)
            if problem:
                return problem
        elif prog in {"curl", "wget", "http", "https"}:
            method, urls = _http(rest)
            for url in urls:
                problem = _endpoint_problem(method, url, merge_host)
                if problem:
                    return problem
    return None


def _scan(command: str, merge_host: bool, cwd: str | None, depth: int) -> str | None:
    for words in _segments(command):
        if any(w.startswith(f"{HOST_VAR}=") for w in words):
            return f"{HOST_VAR} is read from the session environment, not set in a command (AGENTS.md R1.7)."
        problem = _check(words, merge_host, cwd, depth)
        if problem:
            return problem
    return None


def violation(command: str, merge_host: bool, cwd: str | None = None) -> str | None:
    """The reason the command must be stopped, or None when it may run."""
    return _scan(command, merge_host, cwd, 0)


def main() -> int:
    try:
        payload = json.load(sys.stdin)
        command = str((payload.get("tool_input") or {}).get("command", ""))
        cwd = payload.get("cwd") if isinstance(payload.get("cwd"), str) else None
        reason = violation(command, os.environ.get(HOST_VAR) == "1", cwd)
    except Exception as error:  # noqa: BLE001 - a guard must never become the thing that breaks the session
        print(f"merge_guard: skipped ({error})", file=sys.stderr)
        return 0
    if reason:
        print(f"merge_guard: blocked. {reason}", file=sys.stderr)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
