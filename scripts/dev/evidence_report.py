#!/usr/bin/env python3
"""CFA4-DEV-AI-ORCHESTRATION-001 F7 / TC-04: the evidence record of one pull request (read-only).

Collects what FINAL 1.0 TC-04 asks for from GitHub (REST only, `gh api --jq`): task, agent, model, base and head SHA,
diff size, the checks on the head commit, the CI run, the approval, and one status. Statuses are kept apart:
  VERIFIED  every check on the head succeeded and the owner's approval is recorded in the description
  PENDING   something has not run or is skipped (NOT_RUN), or the approval line is missing: this is NOT success
  BLOCKED   a check failed, timed out or was cancelled
The full validation without the `cfa4-full-validation` label is NOT_RUN (AGENTS.md R6.2), not BLOCKED.
It reports; it changes nothing and always exits 0, except 2 when GitHub could not be read.

Usage:  scripts/dev/evidence_report.py --pr N [--repo owner/repo] [--json]
"""

from __future__ import annotations

import argparse
import json
import re
import subprocess
import sys
from typing import Any

FULL_GATE = "full-validation-gate"
FULL_LABEL = "cfa4-full-validation"
FAILED = {"failure", "timed_out", "cancelled", "action_required", "startup_failure"}
PASSED = {"success"}


def classify_check(name: str, status: str, conclusion: str | None, labels: set[str]) -> str:
    """VERIFIED, PENDING or BLOCKED for one check run."""
    if name == FULL_GATE and FULL_LABEL not in labels and conclusion != "success":
        return "PENDING"
    if status != "completed":
        return "PENDING"
    if conclusion in PASSED:
        return "VERIFIED"
    if conclusion in FAILED:
        return "BLOCKED"
    return "PENDING"


def overall(states: list[str], approval: str | None) -> str:
    if "BLOCKED" in states:
        return "BLOCKED"
    if "PENDING" in states or not states or approval is None:
        return "PENDING"
    return "VERIFIED"


def trailers(messages: list[str]) -> tuple[list[str], list[str]]:
    """(models from `Co-Authored-By:`, sessions from `Claude-Session:`), each without duplicates, in order."""
    models: list[str] = []
    sessions: list[str] = []
    for message in messages:
        for line in message.splitlines():
            co = re.match(r"^Co-Authored-By:\s*(.+?)\s*<", line)
            if co and co.group(1) not in models:
                models.append(co.group(1))
            ses = re.match(r"^Claude-Session:\s*(\S+)", line)
            if ses and ses.group(1) not in sessions:
                sessions.append(ses.group(1))
    return models, sessions


def approval_line(body: str) -> str | None:
    """The owner's approval as the description records it (`Jóváhagyás: …`), or None."""
    match = re.search(r"Jóváhagyás:\s*([^\n]+)", body)
    return match.group(1).strip() if match else None


def task_line(body: str) -> str | None:
    match = re.search(r"^Projekt:\s*(.+)$", body, re.MULTILINE)
    return match.group(1).strip() if match else None


def _gh(args: list[str]) -> str:
    done = subprocess.run(["gh", "api", *args], capture_output=True, text=True, check=False, timeout=60)
    if done.returncode != 0:
        raise RuntimeError(done.stderr.strip() or "gh api failed")
    return done.stdout


def collect(repo: str, number: int) -> dict[str, Any]:
    info = json.loads(
        _gh(
            [
                f"repos/{repo}/pulls/{number}",
                "--jq",
                '{head: .head.sha, base: .base.sha, branch: .head.ref, title: .title, body: (.body // ""),'
                " additions, deletions, files: .changed_files, merged, labels: [.labels[].name]}",
            ]
        )
    )
    commits = json.loads(_gh([f"repos/{repo}/pulls/{number}/commits?per_page=100", "--jq", "[.[].commit.message]"]))
    runs = json.loads(
        _gh(
            [
                f"repos/{repo}/commits/{info['head']}/check-runs?per_page=100",
                "--jq",
                "[.check_runs[] | {name, status, conclusion, url: .details_url}]",
            ]
        )
    )
    reviews = _gh(
        [f"repos/{repo}/pulls/{number}/reviews?per_page=100", "--jq", '[.[] | select(.state=="APPROVED")] | length']
    )
    labels = set(info["labels"])
    models, sessions = trailers(commits)
    checks = [{**run, "state": classify_check(run["name"], run["status"], run["conclusion"], labels)} for run in runs]
    approval = approval_line(info["body"])
    if approval is None and int(reviews.strip() or 0) > 0:
        approval = "GitHub-approve"
    return {
        "pr": number,
        "task": task_line(info["body"]) or info["title"],
        "agent": ", ".join(sessions) or "ismeretlen",
        "model": ", ".join(models) or "ismeretlen",
        "base_sha": info["base"],
        "head_sha": info["head"],
        "diff": f"+{info['additions']} −{info['deletions']}, {info['files']} fájl",
        "checks": checks,
        "approval": approval,
        "status": overall([c["state"] for c in checks], approval),
    }


def render(record: dict[str, Any]) -> str:
    lines = [
        f"# Bizonyíték – PR #{record['pr']}: {record['status']}",
        "",
        f"- Feladat: {record['task']}",
        f"- Ügynök (munkamenet): {record['agent']}",
        f"- Modell: {record['model']}",
        f"- Alap SHA: {record['base_sha']}",
        f"- Fej SHA: {record['head_sha']}",
        f"- Diff: {record['diff']}",
        f"- Jóváhagyás: {record['approval'] or 'HIÁNYZIK'}",
        "",
        "| Kapu | Állapot | Eredmény | CI-futás |",
        "|---|---|---|---|",
    ]
    for check in record["checks"]:
        lines.append(
            f"| {check['name']} | {check['state']} | {check['conclusion'] or check['status']} | {check['url'] or ''} |"
        )
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--repo", default="ubuntuokos/CFA4-editor")
    parser.add_argument("--pr", type=int, required=True)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)
    try:
        record = collect(args.repo, args.pr)
    except (RuntimeError, OSError, subprocess.TimeoutExpired, ValueError, KeyError) as exc:
        print(f"evidence_report: nem sikerült lekérdezni a GitHubot ({exc}).", file=sys.stderr)
        return 2
    print(
        json.dumps(record, ensure_ascii=False, indent=2) if args.json else render(record),
        end="" if not args.json else "\n",
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
