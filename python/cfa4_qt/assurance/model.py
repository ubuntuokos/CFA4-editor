"""The rows the views show, from the engine's answers (pure functions, no Qt)."""

from __future__ import annotations

from collections.abc import Sequence
from dataclasses import dataclass
from typing import Any

STATUSES = ("PASS", "FAIL", "BLOCKED", "NOT_TESTED", "NOT_APPLICABLE")
PROFILES = ("full", "static", "repo", "arch", "ai-gpu", "security", "release")


@dataclass(frozen=True)
class Result:
    rule_id: str
    scope: str
    status: str
    severity: str
    detail: str
    evidence: tuple[str, ...]
    expired: bool
    judged: str


def text(value: Any, key: str) -> str:
    """``value[key]`` as a string; empty for anything else."""
    found = value.get(key) if isinstance(value, dict) else None
    return found if isinstance(found, str) else ""


def items(value: Any, key: str) -> list[dict[str, Any]]:
    found = value.get(key) if isinstance(value, dict) else None
    return [x for x in found if isinstance(x, dict)] if isinstance(found, list) else []


def results(answer: Any) -> list[Result]:
    """The results of an ``assurance.report`` answer. The last judgement of a rule and scope counts."""
    if not isinstance(answer, dict):
        return []
    report = answer.get("report")
    expired = answer.get("expired")
    old = {x for x in expired if isinstance(x, str)} if isinstance(expired, list) else set()
    judged = {(text(v, "ruleId"), text(v, "scope")): v for v in items(answer, "verdicts")}
    out = []
    for r in items(report.get("run") if isinstance(report, dict) else None, "results"):
        rule_id, scope = text(r, "rule_id"), text(r, "scope")
        detail = text(r, "message") or text(r, "detail") or text(r, "justification")
        place = text(r, "location")
        reason = text(r, "reason")
        verdict = judged.get((rule_id, scope))
        out.append(
            Result(
                rule_id,
                scope,
                text(r, "status"),
                text(r, "severity"),
                "\n".join(x for x in (reason, place, detail) if x),
                tuple(text(e, "sha256") for e in items(r, "evidence")),
                f"{rule_id} {scope}" in old,
                f"{text(verdict, 'status')} ({text(verdict, 'actor')}): {text(verdict, 'note')}" if verdict else "",
            )
        )
    return out


def summary(answer: Any) -> str:
    """``FAIL · PASS 3, FAIL 1 · HOLD``; codes, the same in every language."""
    report = answer.get("report") if isinstance(answer, dict) else None
    if not isinstance(report, dict):
        return ""
    counts = report.get("summary")
    parts = [f"{s} {counts[s]}" for s in STATUSES if isinstance(counts, dict) and isinstance(counts.get(s), int)]
    return " · ".join(x for x in (text(report, "status"), ", ".join(parts), text(report, "release_readiness")) if x)


def manual_rules(answer: Any) -> set[str]:
    return {text(r, "id") for r in items(answer, "rules") if r.get("manual") is True}


def legacy_row(record: dict[str, Any]) -> tuple[str, ...]:
    """An earlier audit: its own status next to what it counts as today (plan ch. 7)."""
    return tuple(text(record, k) for k in ("label", "originalStatus", "mapped", "validity", "path"))


def run_arguments(root: str, profile: str, offline: bool, out: str) -> list[str]:
    """The arguments of a new run; a profile that is not one of ours is refused."""
    if profile not in PROFILES:
        raise ValueError(profile)
    argv = ["assurance", "run", "--root", root, "--profile", profile, "--save", "--out", out]
    return [*argv, "--offline"] if offline else argv


def filled(values: Sequence[str]) -> bool:
    return all(v.strip() for v in values)
