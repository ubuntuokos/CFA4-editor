#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-3.0-or-later
"""Machine checks for the AGENTS.md rules that can be checked mechanically.

CFA4-DEV-RULES-BEFEJEZES-001, 3rd stage: these rules carry the tag `[CI: rules_guard]`.

    R5.11  a prebuilt FFmpeg is downloaded only from ubuntuokos/CFA--ffmpeg Releases
           (or through $CFA4_FFMPEG_PREBUILT_REPO), never from "latest"
    R4.5   no new font file (.ttf, .otf, .ttc, .woff, .woff2)
    R5.6   no conda, mamba or micromamba: no environment file, no install command, no setup action
    R5.1   GitHub workflows run only on Ubuntu x86_64 runners and name no other target
    R6.4   no tracked file larger than 5 MiB

Only files tracked by git are checked. Exceptions are listed in
scripts/ci/rules_guard_allow.txt, one per line: `RULE GLOB  # reason` (fnmatch glob on the
repository-relative path). Runs without network or compilation (fits the fast, non-compiling
cfa4-gate). Exit code 0: clean; 1: a rule is broken (each finding on its own line); 2: usage error.

    rules_guard.py [REPO_ROOT]
"""

from __future__ import annotations

import fnmatch
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

ALLOW_FILE = Path("scripts/ci/rules_guard_allow.txt")
RULES = ("R5.11", "R4.5", "R5.6", "R5.1", "R6.4")
MAX_BYTES = 5 * 1024 * 1024
# A file larger than this is not read as text (the size rule still applies to it).
MAX_TEXT_BYTES = 2 * 1024 * 1024

FFMPEG_HOME = "ubuntuokos/CFA--ffmpeg"
FFMPEG_REPO_VARS = ("${CFA4_FFMPEG_PREBUILT_REPO}", "$CFA4_FFMPEG_PREBUILT_REPO")
FONT_SUFFIXES = (".ttf", ".otf", ".ttc", ".woff", ".woff2")
TEXT_SUFFIXES = (".sh", ".bash", ".py", ".yml", ".yaml", ".toml", ".md", ".txt", ".env", ".cfg", ".ini", ".json")
SCRIPT_SUFFIXES = (".sh", ".bash", ".py", ".yml", ".yaml", ".toml", ".cfg", ".ini")
CONDA_FILES = ("environment.yml", "environment.yaml", ".condarc", "conda-lock.yml", "conda-lock.yaml")

RELEASE_URL = re.compile(r"github\.com/([^/\s\"'`]+/[^/\s\"'`]+)/releases/(download|latest)\b([^\s\"'`)]*)")
GH_DOWNLOAD = re.compile(r"\bgh\s+release\s+download\b(.*)")
GH_REPO_FLAG = re.compile(r"(?:-R|--repo)[\s=]+[\"']?([^\s\"'\\]+)")
CONDA_CMD = re.compile(r"\b(?:conda|mamba|micromamba)\s+(?:install|create|env|activate|run|update)\b")
CONDA_ACTION = re.compile(r"uses:\s*[\"']?(?:conda-incubator/setup-miniconda|mamba-org/)")
RUNS_ON = re.compile(r"^\s*runs-on:\s*(.+)$")
MATRIX_OS = re.compile(r"^\s*(?:-\s*)?os:\s*(.+)$")
FOREIGN_TARGET = re.compile(
    r"\b(?:windows-(?:latest|\d{4})|macos-(?:latest|\d+)|ubuntu-[\d.]+-arm|ubuntu-latest-arm"
    r"|aarch64-[a-z]|armv7-[a-z]|riscv64[a-z]*-[a-z]|[a-z0-9_]+-apple-darwin|[a-z0-9_]+-pc-windows"
    r"|wasm32-[a-z]|[a-z0-9_]+-unknown-freebsd|[a-z0-9_]+-linux-android)"
)


@dataclass(frozen=True)
class Finding:
    rule: str
    path: str
    message: str

    def __str__(self) -> str:
        return f"{self.rule} {self.path}: {self.message}"


def tracked_files(root: Path) -> list[str]:
    out = subprocess.run(["git", "-C", str(root), "ls-files", "-z"], capture_output=True, check=True).stdout.decode(
        "utf-8", "surrogateescape"
    )
    return [p for p in out.split("\0") if p]


def load_allow(root: Path) -> list[tuple[str, str]]:
    path = root / ALLOW_FILE
    if not path.is_file():
        return []
    allow: list[tuple[str, str]] = []
    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), start=1):
        line = raw.split("#", 1)[0].strip()
        if not line:
            continue
        parts = line.split()
        if len(parts) != 2 or parts[0] not in RULES:
            raise ValueError(f"{ALLOW_FILE}:{lineno}: expected `RULE GLOB` with RULE one of {', '.join(RULES)}")
        allow.append((parts[0], parts[1]))
    return allow


def allowed(allow: list[tuple[str, str]], rule: str, path: str) -> bool:
    return any(r == rule and fnmatch.fnmatchcase(path, glob) for r, glob in allow)


def read_text(root: Path, path: str) -> str | None:
    file = root / path
    try:
        if not file.is_file() or file.is_symlink() or file.stat().st_size > MAX_TEXT_BYTES:
            return None
        return file.read_text(encoding="utf-8")
    except (OSError, UnicodeDecodeError):
        return None


def ffmpeg_repo_ok(repo: str) -> bool:
    return repo == FFMPEG_HOME or repo in FFMPEG_REPO_VARS


def check_ffmpeg_source(path: str, text: str) -> list[Finding]:
    findings: list[Finding] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        for m in RELEASE_URL.finditer(line):
            repo, kind, rest = m.group(1), m.group(2), m.group(3)
            # An FFmpeg download: the URL, the line or the file (e.g. fetch-ffmpeg.sh) names FFmpeg.
            if "ffmpeg" not in (repo + rest + line + path).lower():
                continue
            if kind == "latest" or "/latest/" in rest:
                findings.append(Finding("R5.11", f"{path}:{lineno}", "FFmpeg release pinned to `latest`"))
            elif not ffmpeg_repo_ok(repo):
                findings.append(
                    Finding("R5.11", f"{path}:{lineno}", f"FFmpeg downloaded from {repo}, not {FFMPEG_HOME}")
                )
        dl = GH_DOWNLOAD.search(line)
        if dl and "ffmpeg" in (line + path).lower():
            flag = GH_REPO_FLAG.search(dl.group(1))
            repo = flag.group(1) if flag else ""
            if not ffmpeg_repo_ok(repo):
                where = repo or "the current repository (no -R)"
                findings.append(
                    Finding("R5.11", f"{path}:{lineno}", f"FFmpeg downloaded from {where}, not {FFMPEG_HOME}")
                )
    return findings


def check_conda(path: str, text: str) -> list[Finding]:
    findings: list[Finding] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        if CONDA_CMD.search(line) or CONDA_ACTION.search(line):
            findings.append(Finding("R5.6", f"{path}:{lineno}", "conda/mamba is never used"))
    return findings


def self_hosted_x64(value: str) -> bool:
    """A self-hosted runner label list such as `[self-hosted, Linux, X64, cfa4-ubuntu-26-04]`."""
    if not (value.startswith("[") and value.endswith("]")):
        return False
    labels = {label.strip().strip("\"'").lower() for label in value[1:-1].split(",")}
    return {"self-hosted", "linux", "x64"} <= labels and not labels & {"arm", "arm64", "windows", "macos"}


def check_workflow(path: str, text: str) -> list[Finding]:
    findings: list[Finding] = []
    for lineno, line in enumerate(text.splitlines(), start=1):
        code = line.split("#", 1)[0]
        runs_on = RUNS_ON.match(code)
        if runs_on:
            value = runs_on.group(1).strip().strip("\"'")
            if not (value.startswith("ubuntu-") or value.startswith("${{") or self_hosted_x64(value)):
                findings.append(Finding("R5.1", f"{path}:{lineno}", f"runner `{value}` is not an Ubuntu x86_64 runner"))
        matrix_os = MATRIX_OS.match(code)
        if matrix_os:
            values = [v.strip().strip("\"'") for v in matrix_os.group(1).strip().strip("[]").split(",")]
            for value in values:
                if value and not value.startswith("ubuntu-"):
                    findings.append(
                        Finding("R5.1", f"{path}:{lineno}", f"matrix os `{value}` is not an Ubuntu x86_64 runner")
                    )
        foreign = FOREIGN_TARGET.search(code)
        if foreign:
            findings.append(Finding("R5.1", f"{path}:{lineno}", f"`{foreign.group(0)}` is not the Linux x86_64 target"))
    return findings


def run(root: Path) -> list[Finding]:
    allow = load_allow(root)
    findings: list[Finding] = []
    for path in tracked_files(root):
        file = root / path
        name = path.rsplit("/", 1)[-1]
        lower = name.lower()
        try:
            size = file.stat().st_size if file.is_file() and not file.is_symlink() else 0
        except OSError:
            size = 0
        if size > MAX_BYTES:
            findings.append(Finding("R6.4", path, f"{size} bytes, more than {MAX_BYTES} (5 MiB)"))
        if lower.endswith(FONT_SUFFIXES):
            findings.append(Finding("R4.5", path, "font files live in the external font directory (CFA4_FONTS_DIR)"))
        if lower in CONDA_FILES:
            findings.append(Finding("R5.6", path, "conda environment file"))
        if not (lower.endswith(TEXT_SUFFIXES) or lower in ("dockerfile", "makefile")):
            continue
        text = read_text(root, path)
        if text is None:
            continue
        findings.extend(check_ffmpeg_source(path, text))
        if lower.endswith(SCRIPT_SUFFIXES) or lower in ("dockerfile", "makefile"):
            findings.extend(check_conda(path, text))
        if path.startswith(".github/workflows/") and lower.endswith((".yml", ".yaml")):
            findings.extend(check_workflow(path, text))
    return [f for f in findings if not allowed(allow, f.rule, f.path.split(":", 1)[0])]


def main(argv: list[str]) -> int:
    if len(argv) > 2:
        print(__doc__, file=sys.stderr)
        return 2
    root = Path(argv[1]) if len(argv) == 2 else Path(".")
    try:
        findings = run(root)
    except (ValueError, OSError, subprocess.CalledProcessError) as err:
        print(f"rules_guard: {err}", file=sys.stderr)
        return 2
    for finding in findings:
        print(finding)
    if findings:
        print(
            f"rules_guard: {len(findings)} finding(s); exceptions go to {ALLOW_FILE} (AGENTS.md R4.5, R5.1, R5.6, R5.11, R6.4)",
            file=sys.stderr,
        )
        return 1
    print("rules_guard: OK (R5.11, R4.5, R5.6, R5.1, R6.4)")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
