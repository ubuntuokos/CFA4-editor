# SPDX-License-Identifier: GPL-3.0-or-later
"""Strict YAML front-matter subset (D-Q1): scalars, block scalars, simple lists. Never guesses.

Anything outside the subset (nested mappings, anchors, tags, merge keys, flow mappings, tabs in
indentation, duplicate keys) becomes a finding; the value is then not trusted and the key is left out.
"""
from __future__ import annotations

from dataclasses import dataclass

MAX_LINES = 200
MAX_BYTES = 16 * 1024
MAX_VALUE = 4096
MAX_LIST = 64


@dataclass(frozen=True)
class FmIssue:
    rule: str
    line: int
    message: str


def _scalar(raw: str) -> str | None:
    """Plain or quoted scalar; None if the text is outside the subset."""
    value = raw.strip()
    if not value:
        return ""
    if value[0] in "&*!|>@`%{":
        return None
    if value[0] in "\"'":
        if len(value) < 2 or value[-1] != value[0]:
            return None
        return value[1:-1]
    if " #" in value:
        value = value.split(" #", 1)[0].rstrip()
    return value


def parse(text: str) -> tuple[dict[str, str | list[str]], list[FmIssue], str]:
    """Return (values, issues, body). ``body`` is the text after the closing ``---`` (or all text)."""
    issues: list[FmIssue] = []
    lines = text.replace("\r\n", "\n").split("\n")
    if not lines or lines[0].strip() != "---":
        return {}, [FmIssue("FM_MISSING", 1, "no front matter block")], text
    values: dict[str, str | list[str]] = {}
    closed_at = -1
    size = 0
    i = 1
    while i < len(lines):
        raw = lines[i]
        size += len(raw) + 1
        if i > MAX_LINES or size > MAX_BYTES:
            issues.append(FmIssue("FM_TOO_LONG", i + 1, "front matter exceeds the size limit"))
            break
        if raw.strip() == "---":
            closed_at = i
            break
        if not raw.strip() or raw.lstrip().startswith("#"):
            i += 1
            continue
        if "\t" in raw[: len(raw) - len(raw.lstrip(" \t"))]:
            issues.append(FmIssue("FM_TAB", i + 1, "tab in indentation"))
            i += 1
            continue
        if raw[0] == " ":
            issues.append(FmIssue("FM_UNSUPPORTED", i + 1, "nested or misplaced indented line"))
            i += 1
            continue
        key, sep, rest = raw.partition(":")
        key = key.strip()
        if not sep or not key or not key.replace("-", "").replace("_", "").isalnum():
            issues.append(FmIssue("FM_UNSUPPORTED", i + 1, "line is not a simple key: value"))
            i += 1
            continue
        duplicate = key in values
        if duplicate:
            issues.append(FmIssue("FM_DUPLICATE_KEY", i + 1, f"duplicate key {key}"))
        rest = rest.strip()
        value: str | list[str] | None
        if rest in ("|", ">", "|-", ">-", "|+", ">+"):
            block: list[str] = []
            j = i + 1
            while j < len(lines) and (not lines[j].strip() or lines[j][0] == " "):
                block.append(lines[j].strip())
                j += 1
            joiner = "\n" if rest[0] == "|" else " "
            value = joiner.join(block).strip()
            i = j - 1
        elif rest == "":
            items: list[str] = []
            j = i + 1
            bad = False
            while j < len(lines) and lines[j].strip() != "---" and (
                not lines[j].strip() or lines[j].lstrip().startswith(("- ", "#")) or lines[j].strip() == "-"
            ):
                stripped = lines[j].strip()
                if stripped.startswith("- ") or stripped == "-":
                    item = _scalar(stripped[1:])
                    if item is None:
                        bad = True
                    else:
                        items.append(item)
                j += 1
            if j < len(lines) and lines[j][:1] == " ":
                bad = True  # an indented mapping under the key
            if bad:
                issues.append(FmIssue("FM_UNSUPPORTED", i + 1, f"unsupported structure under {key}"))
                value = None
            elif items:
                value = items[:MAX_LIST]
            else:
                value = ""
            i = j - 1
        elif rest.startswith("["):
            if not rest.endswith("]"):
                value = None
                issues.append(FmIssue("FM_UNSUPPORTED", i + 1, "multi-line flow sequence"))
            else:
                parts = [p for p in rest[1:-1].split(",") if p.strip()]
                parsed = [_scalar(p) for p in parts]
                if any(p is None or "[" in p or "{" in p for p in parsed):
                    value = None
                    issues.append(FmIssue("FM_UNSUPPORTED", i + 1, "complex flow sequence"))
                else:
                    value = [p for p in parsed if p is not None][:MAX_LIST]
        else:
            value = _scalar(rest)
            if value is None:
                issues.append(FmIssue("FM_UNSUPPORTED", i + 1, f"anchor, tag, alias or flow mapping in {key}"))
        if value is not None and not duplicate:
            values[key] = value[:MAX_VALUE] if isinstance(value, str) else value
        i += 1
    if closed_at < 0 and not any(x.rule == "FM_TOO_LONG" for x in issues):
        issues.append(FmIssue("FM_UNCLOSED", len(lines), "front matter is not closed"))
    body = "\n".join(lines[closed_at + 1 :]) if closed_at >= 0 else ""
    return values, issues, body
