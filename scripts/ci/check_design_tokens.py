#!/usr/bin/env python3
"""CFA4 design-token guard (CFA4-DESIGN-SYSTEM-001, DS4): the Qt6 GUI names no colour outside ``design/`` and ``theme.py``.

Flags, in ``python/cfa4_qt/**/*.py`` (except ``design/`` and ``theme.py``), in code (not in comments and docstrings):
a ``#rgb`` / ``#rrggbb`` / ``#rrggbbaa`` colour in a string, ``rgb(`` / ``rgba(`` / ``grey(`` with numbers in a
style sheet, ``QColor(r, g, b[, a])`` with number literals, ``QColor("name")``, ``Qt.GlobalColor.<name>`` (except
``transparent``) and the ``Qt.white``-style names, and a named colour in a style sheet (``color: white``).

The allowlist ``scripts/ci/design_tokens_allow.txt`` (one repo-relative path per line) is shrink-only: a listed file
that no longer has a finding is an error. No network, no compilation. Exit 1 with one line per finding.
"""

from __future__ import annotations

import ast
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PKG = ROOT / "python" / "cfa4_qt"
ALLOW = ROOT / "scripts" / "ci" / "design_tokens_allow.txt"
EXEMPT = ("design/", "theme.py")

NAMED = r"white|black|red|green|blue|yellow|gray|grey|darkGray|lightGray|cyan|magenta"
STR_COLOUR = re.compile(
    r"^\s*#[0-9a-fA-F]{3,8}\s*;?\s*$"  # the whole string is a colour
    r"|(?<![\w(&])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6})(?![0-9a-fA-F])"  # #rrggbb[aa] (an issue number is shorter or in "(#123)")
    r"|(?:color|background(?:-color)?|border(?:-[a-z]+)*)\s*:[^;\"']*?#[0-9a-fA-F]{3}(?![0-9a-fA-F])"  # a #rgb in a style rule
    r"|\brgba?\(\s*\d"
    r"|\bgr[ae]y\(\s*\d"
    rf"|\b(?:color|background(?:-color)?)\s*:\s*(?:{NAMED})\b"
)
QT_NAMED = re.compile(rf"^(?:{NAMED}|darkRed|darkGreen|darkBlue|darkYellow|darkCyan|darkMagenta)$")


def _docstring_nodes(tree: ast.AST) -> set[int]:
    ids: set[int] = set()
    for node in ast.walk(tree):
        if isinstance(node, (ast.Module, ast.ClassDef, ast.FunctionDef, ast.AsyncFunctionDef)):
            body = node.body
            if body and isinstance(body[0], ast.Expr) and isinstance(body[0].value, ast.Constant) and isinstance(body[0].value.value, str):
                ids.add(id(body[0].value))
    return ids


def findings_in(source: str) -> list[tuple[int, str]]:
    """``(line, what)`` of every colour literal in ``source``."""
    tree = ast.parse(source)
    skip = _docstring_nodes(tree)
    out: list[tuple[int, str]] = []
    for node in ast.walk(tree):
        if isinstance(node, ast.Constant) and isinstance(node.value, str) and id(node) not in skip:
            if STR_COLOUR.search(node.value):
                out.append((node.lineno, f"colour in a string: {node.value.strip()[:60]!r}"))
        elif isinstance(node, ast.Call) and isinstance(node.func, ast.Name) and node.func.id == "QColor" and node.args:
            first = node.args[0]
            if isinstance(first, ast.Constant) and isinstance(first.value, (int, str)) and not isinstance(first.value, bool):
                out.append((node.lineno, "QColor with a literal"))
        elif isinstance(node, ast.Attribute):
            base = node.value
            if node.attr != "transparent" and isinstance(base, ast.Attribute) and base.attr == "GlobalColor":
                out.append((node.lineno, f"Qt.GlobalColor.{node.attr}"))
            elif isinstance(base, ast.Name) and base.id == "Qt" and QT_NAMED.match(node.attr):
                out.append((node.lineno, f"Qt.{node.attr}"))
    return sorted(set(out))


def scan(pkg: Path = PKG) -> dict[str, list[tuple[int, str]]]:
    result: dict[str, list[tuple[int, str]]] = {}
    for path in sorted(pkg.rglob("*.py")):
        rel = path.relative_to(pkg).as_posix()
        if rel.startswith(EXEMPT[0]) or rel == EXEMPT[1]:
            continue
        hits = findings_in(path.read_text(encoding="utf-8"))
        if hits:
            result[path.relative_to(ROOT).as_posix() if pkg == PKG else rel] = hits
    return result


def allowed(allow: Path = ALLOW) -> set[str]:
    if not allow.is_file():
        return set()
    lines = (line.strip() for line in allow.read_text(encoding="utf-8").splitlines())
    return {line for line in lines if line and not line.startswith("#")}


def main() -> int:
    found = scan()
    allow = allowed()
    bad = 0
    for path, hits in found.items():
        if path in allow:
            continue
        for line, what in hits:
            print(f"design-tokens: {path}:{line}: {what} (move it to cfa4_qt/design/)", file=sys.stderr)
            bad += 1
    for path in sorted(allow - set(found)):
        print(f"design-tokens: {path} is on the allowlist but has no finding (the list only shrinks: remove it)", file=sys.stderr)
        bad += 1
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
