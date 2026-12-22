#!/usr/bin/env python3
"""CFA4-AI-ORCHESTRATION-001 F2 / WP4 (TC-01): stop a development session from merging into `main` or
getting round the CI gates.

Runs as a Claude Code `PreToolUse` hook on Bash (`.claude/settings.json`). It reads the hook JSON from stdin,
splits the command line into commands (quotes respected; `&&`, `||`, `;`, `|`, `&`, newline), looks at the
program of each command (wrappers, `then`, `do` cannot hide it), into `sh -c '...'`, `eval` and `$(...)` and blocks, with the reason on stderr (exit 2):

* a merge into the repository: `gh pr merge`, a write to a `/pulls/N/merge`, `/pulls/N/merge-async`, `/pulls/N/ccr/auto_merge` or `/merges`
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
PUNCTUATION = set(";&|()\n")
MAX_DEPTH = 4

GIT_VALUE_OPTS = {"-C", "-c", "--git-dir", "--work-tree", "--namespace"}
PUSH_VALUE_OPTS = {"-o", "--push-option", "--receive-pack", "--exec", "--repo", "--force-with-lease-x"}
GH_API_VALUE_OPTS = {
    "-X", "--method", "-f", "--raw-field", "-F", "--field", "-H", "--header", "-q", "--jq",
    "-t", "--template", "--input", "--hostname", "--cache", "-p", "--preview",
}  # fmt: skip
GH_API_FIELD_OPTS = {"-f", "--raw-field", "-F", "--field", "--input"}
CURL_DATA = re.compile(r"^(-d|--data(-\w+)?|--json|-F|--form|-T|--upload-file)$")
MERGE_ENDPOINT = re.compile(r"/(pulls/\d+/(merge(-async)?|ccr/auto_merge)|merges)(\?.*)?$")
GATE_ENDPOINT = re.compile(r"(branches/[^/\s]+/protection|/rulesets?)(/|\?|$)")


def _tokens(command: str) -> list[str]:
    # A file-descriptor redirection (`2>&1`, `>&2`, `&>log`) is not a command separator: hide its `&`.
    protected = re.sub(r"(?<!\\)([<>])&", "\\1\x00", command)
    protected = re.sub(r"(?<![&\\])&>", "\x00>", protected)
    lex = shlex.shlex(protected, posix=True, punctuation_chars=";&|()\n")
    lex.whitespace = " \t\r"
    lex.whitespace_split = True
    lex.commenters = ""  # a comment must not swallow the newline: its text is scanned too (blocks more, never less)
    return [word.replace("\x00", "&") for word in lex]


def _segments(command: str) -> list[list[str]]:
    """The commands of a command line, each as its words. Unbalanced quotes fall back to a plain split."""
    try:
        words = _tokens(command)
    except ValueError:
        words = command.split()
    out: list[list[str]] = [[]]
    for word in words:
        if word and set(word) <= PUNCTUATION:  # also runs such as `);` or `&&`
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
        if current is None:
            return "The branch this push goes to cannot be told (detached HEAD, unknown directory); name it explicitly."
        specs = [current]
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
        if arg in {"-X", "--request", "--method"} and index + 1 < len(args):
            method = args[index + 1]
        elif arg.startswith(("--request=", "--method=")):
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
        if endpoint.strip("/").endswith("graphql"):
            return _graphql_problem(" ".join(gargs[2:]), merge_host)
        return _endpoint_problem(method, endpoint, merge_host)
    return None


GRAPHQL_GATE = re.compile(r"(create|update|delete)(BranchProtectionRule|RepositoryRuleset)", re.IGNORECASE)
GRAPHQL_MERGE = re.compile(r"mergePullRequest|enablePullRequestAutoMerge|enqueuePullRequest|mergeBranch", re.IGNORECASE)
GRAPHQL_HIDDEN = re.compile(r"--input|=@|\bquery=\$|(^|\s)@")


def _graphql_problem(text: str, merge_host: bool) -> str | None:
    """A GraphQL request: the mutation is in the query text. A query that cannot be read (`--input`, `@file`)
    is blocked for a development session, because it could hold any mutation."""
    if GRAPHQL_GATE.search(text):
        return "Changing branch protection or rulesets gets round the CI gates (AGENTS.md R6.2)."
    if merge_host:
        return None
    if GRAPHQL_MERGE.search(text):
        return "Only the merge host merges into main (AGENTS.md R1.7); mark the PR Ready for review instead."
    if GRAPHQL_HIDDEN.search(text):
        return "A GraphQL query read from a file or stdin cannot be checked; write it inline (AGENTS.md R1.7)."
    return None


CONTROL = {"then", "do", "else", "elif", "!", "{", "}", "if", "while", "until"}
# Words that run the next command and may take options of their own (`time -p`, `exec -a name`, `command --`).
PREFIX_OPTS: dict[str, set[str]] = {
    "time": {"-f", "--format", "-o", "--output"},
    "exec": {"-a"},
    "command": set(),
    "builtin": set(),
}
# Wrappers that run the next command, with the options that take an operand (the operand is not the program).
WRAPPERS: dict[str, set[str]] = {
    "sudo": {"-u", "-g", "-C", "-h", "-p", "-U", "-D", "-R", "-T", "-r", "-t"},
    "doas": {"-u", "-C"},
    "env": {"-u", "-C", "-S", "--unset", "--chdir"},
    "nice": {"-n", "--adjustment"},
    "ionice": {"-c", "-n", "-p", "-P", "-u"},
    "nohup": set(),
    "setsid": set(),
    "stdbuf": {"-i", "-o", "-e"},
    "timeout": {"-s", "-k", "--signal", "--kill-after"},
    "xargs": {"-n", "-I", "-P", "-L", "-d", "-E", "-s", "-a", "--max-args", "--max-procs"},
    **PREFIX_OPTS,
}  # fmt: skip
ASSIGNMENT = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*=")
REDIRECT_ALONE = re.compile(r"^\d*(>>?|<<?<?|>\||<>|[<>]&|&>>?)$")
REDIRECT_WITH_TARGET = re.compile(r"^\d*(>>?|<<?<?|>\||<>|&>>?)\S")


def _program_index(words: list[str]) -> int | None:
    """Where the program of a command is: past shell control words (`then`, `do`), variable assignments,
    leading redirections (`2>log gh ...`) and wrappers with their options (`sudo -u root`, `timeout 5`,
    `command --`). The words after the program are its arguments, so `printf '%s' gh pr merge` is not a
    merge, while `then sudo -u root gh pr merge` is. `command -v gh` only looks the program up: None."""
    i = 0
    while i < len(words):
        word = words[i]
        base = os.path.basename(word)
        if word in CONTROL or ASSIGNMENT.match(word):
            i += 1
        elif REDIRECT_ALONE.match(word):
            i += 2
        elif REDIRECT_WITH_TARGET.match(word):
            i += 1
        elif base in WRAPPERS:
            value_opts = WRAPPERS[base]
            i += 1
            while i < len(words) and words[i].startswith("-"):
                opt = words[i]
                if opt == "--":
                    i += 1
                    break
                if base == "command" and opt in {"-v", "-V"}:
                    return None
                i += 2 if opt in value_opts else 1
            if base == "timeout":
                i += 1  # the duration
        else:
            return i
    return None


def _shell_command(prog: str, rest: list[str]) -> str | None:
    """The command text a shell (`sh -c '...'`) or `eval` is going to run."""
    if prog == "eval":
        return " ".join(rest)
    for at, arg in enumerate(rest):
        if SHELL_C.match(arg):
            return rest[at + 1] if at + 1 < len(rest) else None
    return None


def _check(words: list[str], merge_host: bool, cwd: str | None, depth: int) -> str | None:
    """Look at the program of a command (see `_program_index`) and what it runs. A quoted argument is one
    word, so a commit message that mentions `gh pr merge` is not that command."""
    index = _program_index(words)
    if index is None:
        return None
    prog = os.path.basename(words[index])
    if prog in SHELLS or prog == "eval":
        command = _shell_command(prog, words[index + 1 :])
        if command is None:
            return None
        if depth >= MAX_DEPTH:
            return TOO_DEEP
        return _scan(command, merge_host, cwd, depth + 1)
    if prog == "git":
        repo, after = _git(words[index + 1 :])
        if after and after[0] == "commit":
            return _commit_problem(after[1:])
        if after and after[0] == "push":
            return _push_problem(after[1:], repo, cwd, merge_host)
    elif prog == "gh":
        return _gh_problem(words[index + 1 :], merge_host)
    elif prog in {"curl", "wget", "http", "https"}:
        method, urls = _http(words[index + 1 :])
        for url in urls:
            if method != "GET" and url.rstrip("/").endswith("/graphql"):
                problem = _graphql_problem(" ".join(words[index + 1 :]), merge_host)
            else:
                problem = _endpoint_problem(method, url, merge_host)
            if problem:
                return problem
    return None


def _backtick_end(command: str, i: int) -> int:
    """Index of the backtick that closes the one opened just before `i` (len(command) when none)."""
    n = len(command)
    while i < n:
        if command[i] == "\\":
            i += 2
        elif command[i] == "`":
            return i
        else:
            i += 1
    return n


def _sub_end(command: str, i: int) -> int:
    """Index of the `)` that closes the `$(` opened just before `i` (len(command) when none). Quotes,
    escapes and nested substitutions are followed, so a `)` in a quoted argument does not end it."""
    n = len(command)
    groups = 0  # open plain grouping parentheses `( ... )` inside the substitution
    while i < n:
        char = command[i]
        if char == "\\":
            i += 2
        elif char == "'":
            end = command.find("'", i + 1)
            i = n if end < 0 else end + 1
        elif char == '"':
            i = _dq_end(command, i + 1) + 1
        elif char == "$" and command.startswith("$(", i):
            i = _sub_end(command, i + 2) + 1
        elif char == "`":
            i = _backtick_end(command, i + 1) + 1
        elif char == "(":
            groups += 1
            i += 1
        elif char == ")" and groups:
            groups -= 1
            i += 1
        elif char == ")":
            return i
        else:
            i += 1
    return n


def _dq_end(command: str, i: int) -> int:
    """Index of the `"` that closes the double quote opened just before `i` (len(command) when none)."""
    n = len(command)
    while i < n:
        char = command[i]
        if char == "\\":
            i += 2
        elif char == '"':
            return i
        elif char == "$" and command.startswith("$(", i):
            i = _sub_end(command, i + 2) + 1
        elif char == "`":
            i = _backtick_end(command, i + 1) + 1
        else:
            i += 1
    return n


def _substitution_bodies(command: str) -> list[str]:
    """The text of the outermost `$(...)` and backtick substitutions of the raw command line, also inside
    double quotes (where the shell still runs them). Single-quoted text is literal. The substitutions
    inside a body are found when the body is scanned itself."""
    bodies: list[str] = []
    i, n = 0, len(command)
    in_dq = False
    while i < n:
        char = command[i]
        if char == "\\":
            i += 2
        elif char == '"':
            in_dq = not in_dq
            i += 1
        elif char == "'" and not in_dq:
            end = command.find("'", i + 1)
            i = n if end < 0 else end + 1
        elif char == "$" and command.startswith("$(", i):
            end = _sub_end(command, i + 2)
            bodies.append(command[i + 2 : end])
            i = end + 1
        elif char == "`":
            end = _backtick_end(command, i + 1)
            bodies.append(command[i + 1 : end])
            i = end + 1
        else:
            i += 1
    return bodies


TOO_DEEP = "A command nested too deeply to check; the guard blocks what it cannot read."


def _scan(command: str, merge_host: bool, cwd: str | None, depth: int) -> str | None:
    bodies = _substitution_bodies(command)
    if bodies and depth >= MAX_DEPTH:
        return TOO_DEEP
    for body in bodies:
        problem = _scan(body, merge_host, cwd, depth + 1)
        if problem:
            return problem
    for words in _segments(command):
        if any(w.startswith(f"{HOST_VAR}=") for w in words):
            return f"{HOST_VAR} is read from the session environment, not set in a command (AGENTS.md R1.7)."
        problem = _check(words, merge_host, cwd, depth)
        if problem:
            return problem
        cwd = _after_cd(words, cwd)
    return None


UNKNOWN_DIR = "/nonexistent/cfa4-merge-guard-unknown-directory"


def _after_cd(words: list[str], cwd: str | None) -> str | None:
    """The directory the following commands of the line run in: a `cd` / `pushd` changes it. When the target
    cannot be worked out (`cd -`, `cd ~`, `cd $X`) the directory is unknown, so an implicit push is blocked."""
    index = _program_index(words)
    if index is None or os.path.basename(words[index]) not in {"cd", "pushd"}:
        return cwd
    targets = [w for w in words[index + 1 :] if not w.startswith("-")]
    if not targets:
        return UNKNOWN_DIR
    target = targets[0]
    if target.startswith(("~", "$", "`")) or target == "-":
        return UNKNOWN_DIR
    return os.path.normpath(os.path.join(cwd or os.getcwd(), target))


def violation(command: str, merge_host: bool, cwd: str | None = None) -> str | None:
    """The reason the command must be stopped, or None when it may run."""
    try:
        return _scan(command, merge_host, cwd, 0)
    except RecursionError:
        return TOO_DEEP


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
