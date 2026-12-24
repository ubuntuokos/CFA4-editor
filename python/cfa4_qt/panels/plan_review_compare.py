"""Plan Review, Compare Versions (PLR-F2, WP6): the engine's ``plan.diff`` result drawn into a
``QTextDocument`` with text formats (no HTML). Added text is green, removed text is red and struck
through; a field that went from ``Not Provided`` to a value (or back) is named as such, never as empty.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtGui import QColor, QFont, QTextCharFormat, QTextCursor, QTextDocument

from ..design import content_panels as CP
from ..i18n import N_, fmt, tr

MAX_SECTIONS = 5000
MAX_BLOCKS = 5000
MAX_TEXT = 200_000
MAX_WORDS = 20_000
NOT_PROVIDED = "Not Provided"

SECTION_TAGS = {
    "added": N_("added"),
    "removed": N_("removed"),
    "modified": N_("changed"),
}
FIELD_TAGS = {
    "changed": N_("changed"),
    "added": N_("now provided"),
    "removed": N_("no longer provided"),
}


def _text(value: Any) -> str:
    return value[:MAX_TEXT] if isinstance(value, str) else ""


def _fmt(kind: str) -> QTextCharFormat:
    f = QTextCharFormat()
    if kind == "added":
        f.setForeground(QColor(*CP.DIFF_ADDED_TEXT))
        f.setBackground(QColor(*CP.DIFF_ADDED_BG))
    elif kind == "removed":
        f.setForeground(QColor(*CP.DIFF_REMOVED_TEXT))
        f.setBackground(QColor(*CP.DIFF_REMOVED_BG))
        f.setFontStrikeOut(True)
    elif kind == "head":
        f.setFontWeight(QFont.Weight.Bold)
    elif kind == "dim":
        f.setForeground(QColor(*CP.DIFF_DIM_TEXT))
    return f


def _line(cur: QTextCursor, text: str, kind: str = "") -> None:
    cur.insertText(text, _fmt(kind))
    cur.insertBlock()


def _dict(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _field_value(value: Any) -> str:
    return value if isinstance(value, str) else NOT_PROVIDED


def render_diff(doc: QTextDocument, diff: Any) -> dict[str, int]:
    """Draw a ``plan.diff`` result into ``doc``; returns counts ``{sections, fields, blocks}`` of what changed."""
    doc.clear()
    counts = {"sections": 0, "fields": 0, "blocks": 0}
    if not isinstance(diff, dict):
        return counts
    cur = QTextCursor(doc)
    scope = _dict(diff.get("scope"))
    if not diff.get("content_changed"):
        _line(cur, tr("The two versions have the same content."), "dim")
    if scope.get("scope_changed"):
        changed = scope.get("changed_fields")
        names = ", ".join(n for n in (changed[:50] if isinstance(changed, list) else []) if isinstance(n, str))
        _line(cur, fmt("The scope changed: {fields}", fields=names), "head")
        _line(cur, f"{_text(scope.get('old_scope_sha256'))[:16]} → {_text(scope.get('new_scope_sha256'))[:16]}", "dim")
    for row in diff.get("fields", [])[:100] if isinstance(diff.get("fields"), list) else []:
        if not isinstance(row, dict) or row.get("change") == "unchanged":
            continue
        counts["fields"] += 1
        tag = FIELD_TAGS.get(str(row.get("change")), str(row.get("change")))
        _line(cur, f"{_text(row.get('name'))} ({tr(tag)})", "head")
        _line(cur, _field_value(row.get("old")), "removed")
        _line(cur, _field_value(row.get("new")), "added")
    sections = diff.get("sections")
    for sec in sections[:MAX_SECTIONS] if isinstance(sections, list) else []:
        if isinstance(sec, dict):
            _section(cur, sec, counts)
    return counts


def _section(cur: QTextCursor, sec: dict[str, Any], counts: dict[str, int]) -> None:
    change = str(sec.get("change", "unchanged"))
    moved = bool(sec.get("moved"))
    if change == "unchanged" and not moved:
        return
    counts["sections"] += 1
    tags = [tr(SECTION_TAGS[change])] if change in SECTION_TAGS else []
    if moved:
        tags.append(tr("moved"))
    if sec.get("limited"):
        tags.append(tr("too large for a word comparison"))
    _line(cur, f"{_text(sec.get('title')) or tr('(start of the plan)')}  [{', '.join(tags)}]", "head")
    blocks = sec.get("blocks")
    for block in blocks[:MAX_BLOCKS] if isinstance(blocks, list) else []:
        if isinstance(block, dict):
            _block(cur, block, counts)


def _block(cur: QTextCursor, block: dict[str, Any], counts: dict[str, int]) -> None:
    op = block.get("op")
    if op == "equal":
        return
    counts["blocks"] += 1
    if op == "added":
        _line(cur, _text(block.get("new")), "added")
    elif op == "removed":
        _line(cur, _text(block.get("old")), "removed")
    elif op == "changed":
        words = block.get("words")
        if isinstance(words, list):
            for piece in words[:MAX_WORDS]:
                if isinstance(piece, dict):
                    kind = str(piece.get("op", "equal"))
                    cur.insertText(_text(piece.get("text")), _fmt(kind if kind in ("added", "removed") else ""))
            cur.insertBlock()
        else:
            _line(cur, _text(block.get("old")), "removed")
            _line(cur, _text(block.get("new")), "added")
