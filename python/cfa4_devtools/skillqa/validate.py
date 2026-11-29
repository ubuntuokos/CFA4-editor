# SPDX-License-Identifier: GPL-3.0-or-later
"""D2 validation engine (Tier 1): static, deterministic, no network, no model, never runs the skill.

Rule families (docs/plans D-layer plan §2): STR structure, META metadata, FM front matter, TECH
technical quality (heuristic, never above MEDIUM), COMPAT CFA4 compatibility, HAR harness loading.
"""
from __future__ import annotations

import posixpath
import re
from dataclasses import dataclass
from typing import Any

from . import frontmatter
from .errors import SKILLQA_BAD_ARGUMENTS, SkillQaError
from .intake import SKILL_FILE, SkillSource

RULES_VERSION = "1"
MODES = ("quick", "full", "security", "compat", "revalidate")
SEVERITIES = ("CRITICAL", "HIGH", "MEDIUM", "LOW", "INFO")

NAME_RE = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")
LINK_RE = re.compile(r"\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
SCRIPT_EXT = (".sh", ".bash", ".py", ".pl", ".rb", ".js", ".ts", ".ps1", ".bat", ".cmd")
NETWORK_TOOLS = ("webfetch", "websearch")
FORBIDDEN_TOOL_PATTERNS = (re.compile(r"\bsudo\b"), re.compile(r"\brm\s+-[a-z]*r[a-z]*f"), re.compile(r"curl[^|]*\|\s*(ba)?sh"))
PLATFORM_RE = re.compile(r"(\.exe\b|powershell|cmd\.exe|\bwinget\b|\bbrew install\b)", re.IGNORECASE)
TODO_RE = re.compile(r"\b(TODO|FIXME|TBD)\b")
HARNESSES = ("claude_code", "codex", "copilot_cli", "hermes", "openclaw", "opencode", "pi")
USED_HARNESS = "claude_code"

FAMILIES_BY_MODE = {
    "quick": ("STR", "META", "FM"),
    "full": ("STR", "META", "FM", "TECH", "COMPAT", "HAR"),
    "revalidate": ("STR", "META", "FM", "TECH", "COMPAT", "HAR"),
    "compat": ("COMPAT", "HAR"),
}


@dataclass(frozen=True)
class Finding:
    id: str
    severity: str
    file: str | None
    line: int | None
    rationale: str

    def to_dict(self) -> dict[str, Any]:
        return {
            "id": self.id,
            "category": self.id.split("_", 1)[0],
            "severity": self.severity,
            "file": self.file,
            "line": self.line,
            "rationale": self.rationale,
            "scanner": "cfa4-skillqa",
            "scanner_version": RULES_VERSION,
        }


def _skill_text(source: SkillSource) -> str:
    return source.contents[SKILL_FILE].decode("utf-8", errors="replace")


def _as_list(value: str | list[str] | None) -> list[str]:
    if value is None:
        return []
    if isinstance(value, list):
        return value
    return [part.strip() for part in re.split(r"[,\s]+", value) if part.strip()]


def _str_rules(source: SkillSource, out: list[Finding]) -> None:
    if "SKILL_MD_NOT_UTF8" in source.notes:
        out.append(Finding("STR_SKILL_MD_NOT_UTF8", "HIGH", SKILL_FILE, None, "SKILL.md is not valid UTF-8"))
    if source.contents[SKILL_FILE].strip() == b"":
        out.append(Finding("STR_SKILL_MD_EMPTY", "HIGH", SKILL_FILE, None, "SKILL.md is empty"))
    if len(source.contents[SKILL_FILE]) > 100_000:
        out.append(Finding("STR_SKILL_MD_TOO_LARGE", "MEDIUM", SKILL_FILE, None, "SKILL.md is larger than 100 kB"))
    seen: dict[str, str] = {}
    for f in source.files:
        if f.size == 0:
            out.append(Finding("STR_EMPTY_FILE", "LOW", f.path, None, "empty file"))
            continue
        first = seen.setdefault(f.sha256, f.path)
        if first != f.path:
            out.append(Finding("STR_DUPLICATE_FILE", "LOW", f.path, None, f"same content as {first}"))
    paths = {f.path for f in source.files}
    for number, line in enumerate(_skill_text(source).split("\n"), start=1):
        for target in LINK_RE.findall(line):
            if re.match(r"^([a-z][a-z0-9+.-]*:|#|/)", target, re.IGNORECASE):
                continue
            clean = posixpath.normpath(target.split("#", 1)[0].split("?", 1)[0])
            if clean.startswith("..") or clean == ".":
                if clean.startswith(".."):
                    out.append(Finding("STR_LINK_ESCAPES_ROOT", "HIGH", SKILL_FILE, number, f"link leaves the skill directory: {target}"))
                continue
            if clean not in paths and not any(p.startswith(clean + "/") for p in paths):
                out.append(Finding("STR_BROKEN_LINK", "MEDIUM", SKILL_FILE, number, f"link target is not in the skill: {target}"))
    executable = [f.path for f in source.files if f.executable]
    for path in executable:
        data = source.contents.get(path, b"")
        scripty = path.endswith(SCRIPT_EXT) or data.startswith(b"#!")
        out.append(
            Finding("STR_EXECUTABLE_FILE", "MEDIUM" if scripty else "INFO", path, None, "file has the execute bit" + (" and is a script" if scripty else ""))
        )
    if paths & {".claude-plugin/plugin.json", "plugin.json"}:
        out.append(Finding("STR_PLUGIN_MANIFEST", "MEDIUM", None, None, "plugin manifest present: not a plain skill structure"))


def _fm_and_meta(source: SkillSource, families: tuple[str, ...], out: list[Finding]) -> tuple[dict[str, str | list[str]], list[frontmatter.FmIssue], str]:
    values, issues, body = frontmatter.parse(_skill_text(source))
    if "FM" in families:
        severity = {
            "FM_MISSING": "HIGH",
            "FM_UNCLOSED": "HIGH",
            "FM_DUPLICATE_KEY": "HIGH",
            "FM_TAB": "HIGH",
            "FM_UNSUPPORTED": "MEDIUM",
            "FM_TOO_LONG": "MEDIUM",
        }
        for issue in issues:
            out.append(Finding(issue.rule, severity[issue.rule], SKILL_FILE, issue.line, issue.message))
    if "META" in families:
        name = values.get("name")
        description = values.get("description")
        if not isinstance(name, str) or not name:
            out.append(Finding("META_NAME_MISSING", "HIGH", SKILL_FILE, None, "no name in front matter"))
        else:
            if not NAME_RE.match(name) or len(name) > 64:
                out.append(Finding("META_NAME_INVALID", "MEDIUM", SKILL_FILE, None, "name must be lower-case words joined by hyphens, at most 64 characters"))
            dirname = source.root.name
            if dirname not in ("source", "") and dirname != name:
                out.append(Finding("META_NAME_DIR_MISMATCH", "LOW", SKILL_FILE, None, f"name {name} differs from directory {dirname}"))
        if not isinstance(description, str) or not description.strip():
            out.append(Finding("META_DESCRIPTION_MISSING", "HIGH", SKILL_FILE, None, "no description in front matter"))
        else:
            if len(description) > 1024:
                out.append(Finding("META_DESCRIPTION_TOO_LONG", "LOW", SKILL_FILE, None, "description longer than 1024 characters"))
            if len(description.strip()) < 20:
                out.append(Finding("META_DESCRIPTION_TOO_SHORT", "LOW", SKILL_FILE, None, "description shorter than 20 characters"))
        if not values.get("license") and not source.license_files:
            out.append(Finding("META_LICENSE_MISSING", "LOW", SKILL_FILE, None, "no license declared and no LICENSE file"))
        tools = _as_list(values.get("allowed-tools"))
        if tools:
            out.append(Finding("META_ALLOWED_TOOLS_DECLARED", "INFO", SKILL_FILE, None, "declared tools: " + ", ".join(tools[:20])))
        if {"requirements.txt", "package.json", "pyproject.toml"} & {f.path for f in source.files}:
            out.append(Finding("META_EXTERNAL_DEPENDENCIES", "INFO", None, None, "dependency manifest present"))
    return values, issues, body


def _tech_rules(values: dict[str, str | list[str]], body: str, out: list[Finding]) -> None:
    if len(body.strip()) < 20:
        out.append(Finding("TECH_BODY_EMPTY", "MEDIUM", SKILL_FILE, None, "no instructions after the front matter"))
    if body.count("\n") > 500:
        out.append(Finding("TECH_BODY_TOO_LONG", "LOW", SKILL_FILE, None, "more than 500 lines of instructions"))
    description = values.get("description")
    if isinstance(description, str) and description and not re.search(r"\b(use when|when|if the user|trigger)", description, re.IGNORECASE):
        out.append(Finding("TECH_NO_TRIGGER", "LOW", SKILL_FILE, None, "description does not say when to use the skill"))
    counts: dict[str, int] = {}
    for line in body.split("\n"):
        text = line.strip()
        if len(text) >= 40:
            counts[text] = counts.get(text, 0) + 1
    if any(n >= 3 for n in counts.values()):
        out.append(Finding("TECH_REDUNDANT_LINES", "LOW", SKILL_FILE, None, "the same long line appears three or more times"))
    for number, line in enumerate(body.split("\n"), start=1):
        if TODO_RE.search(line):
            out.append(Finding("TECH_TODO_MARKER", "LOW", SKILL_FILE, number, "unfinished marker (TODO/FIXME/TBD)"))
            break


def _compat_rules(values: dict[str, str | list[str]], body: str, out: list[Finding]) -> None:
    for tool in _as_list(values.get("allowed-tools")):
        lowered = tool.lower()
        if any(p.search(lowered) for p in FORBIDDEN_TOOL_PATTERNS):
            out.append(Finding("COMPAT_FORBIDDEN_TOOL", "HIGH", SKILL_FILE, None, f"tool grant not allowed in CFA4: {tool}"))
        elif lowered.split("(", 1)[0] in NETWORK_TOOLS:
            out.append(Finding("COMPAT_NETWORK_TOOL", "MEDIUM", SKILL_FILE, None, f"needs network access: {tool}"))
    for number, line in enumerate(body.split("\n"), start=1):
        if PLATFORM_RE.search(line):
            out.append(Finding("COMPAT_PLATFORM", "MEDIUM", SKILL_FILE, number, "mentions a non-Linux tool or installer"))
            break


def _harness(values: dict[str, str | list[str]], issues: list[frontmatter.FmIssue], out: list[Finding]) -> list[dict[str, str]]:
    blocking = {"FM_MISSING", "FM_UNCLOSED", "FM_DUPLICATE_KEY", "FM_TAB"}
    loadable = (
        isinstance(values.get("name"), str)
        and bool(values.get("name"))
        and isinstance(values.get("description"), str)
        and bool(values.get("description"))
        and not any(i.rule in blocking for i in issues)
    )
    status = "loadable" if loadable else "not_loaded"
    result = []
    for harness in HARNESSES:
        result.append({"harness": harness, "status": status})
        if not loadable:
            severity = "HIGH" if harness == USED_HARNESS else "INFO"
            out.append(Finding("HAR_NOT_LOADED", severity, SKILL_FILE, None, f"static check: {harness} would not load this skill"))
    return result


def validate(source: SkillSource, mode: str = "full") -> dict[str, Any]:
    if mode not in MODES:
        raise SkillQaError(SKILLQA_BAD_ARGUMENTS, f"unknown mode {mode}")
    if mode == "security":
        raise SkillQaError(SKILLQA_BAD_ARGUMENTS, "mode security is provided by the scanner adapter (D3)")
    families = FAMILIES_BY_MODE[mode]
    out: list[Finding] = []
    if "STR" in families:
        _str_rules(source, out)
    values, issues, body = _fm_and_meta(source, families, out)
    if "TECH" in families:
        _tech_rules(values, body, out)
    if "COMPAT" in families:
        _compat_rules(values, body, out)
    harness = _harness(values, issues, out) if "HAR" in families else []
    order = {s: i for i, s in enumerate(SEVERITIES)}
    out.sort(key=lambda f: (order[f.severity], f.id, f.file or "", f.line or 0))
    counts = {s: sum(1 for f in out if f.severity == s) for s in SEVERITIES}
    return {
        "mode": mode,
        "rules_version": RULES_VERSION,
        "input_sha256": source.input_sha256,
        "findings": [f.to_dict() for f in out],
        "counts": counts,
        "harness": harness,
        "compared_to": None,
    }
