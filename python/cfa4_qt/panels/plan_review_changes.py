"""Plan Review (PLR-F2): the Compare Versions view. Draws the engine's ``plan.diff`` result as text with
formats (no HTML): changed words are marked, added/removed blocks are prefixed. The block text comes
from the two ``plan.outline`` replies, because the diff itself only holds indices."""

from __future__ import annotations

from typing import Any

from PySide6.QtGui import QColor, QFont, QTextCharFormat, QTextCursor, QTextDocument

from ..i18n import N_, fmt, tr

MAX_SECTIONS = 5000
MAX_BLOCKS = 20000
MAX_TEXT = 100_000
STATUS = {
    "unchanged": N_("unchanged"),
    "changed": N_("changed"),
    "added": N_("added"),
    "removed": N_("removed"),
}
FIELD_NAMES = {
    "goal": N_("Goal"),
    "scope": N_("Plan scope"),
    "exclusions": N_("Exclusions"),
    "dependencies": N_("Dependencies"),
    "risks": N_("Risks"),
    "acceptance_criteria": N_("Acceptance criteria"),
    "expected_output": N_("Expected output"),
}
NOT_PROVIDED = "Not Provided"


def _fmt(bg: QColor | None = None, strike: bool = False, bold: bool = False) -> QTextCharFormat:
    f = QTextCharFormat()
    if bg is not None:
        f.setBackground(bg)
    if strike:
        f.setFontStrikeOut(True)
    if bold:
        f.setFontWeight(QFont.Weight.Bold)
    return f


ADDED = QColor(60, 180, 75, 70)
REMOVED = QColor(220, 60, 60, 70)


def _str(v: Any) -> str:
    return v[:MAX_TEXT] if isinstance(v, str) else ""


def _blocks(sections: Any) -> dict[str, list[str]]:
    out: dict[str, list[str]] = {}
    for sec in sections if isinstance(sections, list) else []:
        if isinstance(sec, dict):
            blocks = sec.get("blocks")
            out[str(sec.get("key", ""))] = [
                _str(b.get("text")) for b in (blocks if isinstance(blocks, list) else []) if isinstance(b, dict)
            ]
    return out


def summary_lines(diff: dict[str, Any]) -> list[str]:
    """Counts for the status line: sections by status, changed fields, scope."""
    secs = [s for s in diff.get("sections", []) if isinstance(s, dict)]
    n = {k: sum(1 for s in secs if s.get("status") == k) for k in ("added", "removed", "changed")}
    moved = sum(1 for s in secs if s.get("moved"))
    raw_scope = diff.get("scope")
    scope: dict[str, Any] = raw_scope if isinstance(raw_scope, dict) else {}
    lines = [
        fmt(
            "Sections: {added} added, {removed} removed, {changed} changed, {moved} moved",
            added=n["added"],
            removed=n["removed"],
            changed=n["changed"],
            moved=moved,
        )
    ]
    if scope.get("changed"):
        changed = scope.get("changed_fields", scope.get("changedFields", []))
        names = ", ".join(tr(FIELD_NAMES.get(str(f), str(f))) for f in (changed if isinstance(changed, list) else []))
        lines.append(fmt("The scope changed ({fields}): an earlier approval does not cover this version.", fields=names))
    else:
        lines.append(tr("The scope did not change."))
    return lines


def render_diff(doc: QTextDocument, diff: Any, old_outline: Any, new_outline: Any) -> None:
    """Draw ``diff`` (the ``diff`` object of ``plan.diff``) into ``doc``."""
    doc.clear()
    cur = QTextCursor(doc)
    if not isinstance(diff, dict):
        return
    old, new = _blocks(old_outline), _blocks(new_outline)
    for line in summary_lines(diff):
        cur.insertText(line, _fmt(bold=True))
        cur.insertBlock()
    for f in diff.get("fields", []) if isinstance(diff.get("fields"), list) else []:
        if not isinstance(f, dict) or f.get("kind") == "unchanged":
            continue
        name = tr(FIELD_NAMES.get(str(f.get("name")), str(f.get("name"))))
        o = f.get("old") if isinstance(f.get("old"), str) else NOT_PROVIDED
        n = f.get("new") if isinstance(f.get("new"), str) else NOT_PROVIDED
        cur.insertText(f"{name}: ", _fmt(bold=True))
        cur.insertText(_str(o), _fmt(REMOVED, strike=True))
        cur.insertText(" → ", QTextCharFormat())
        cur.insertText(_str(n), _fmt(ADDED))
        cur.insertBlock()
    shown = 0
    for sec in (diff.get("sections") or [])[:MAX_SECTIONS]:
        if not isinstance(sec, dict):
            continue
        status = str(sec.get("status", ""))
        if status == "unchanged" and not sec.get("moved"):
            continue
        tags = [tr(STATUS.get(status, status))]
        if sec.get("moved"):
            tags.append(tr("moved"))
        if sec.get("renamed"):
            tags.append(tr("renamed"))
        cur.insertBlock()
        cur.insertText(f"{_str(sec.get('title')) or tr('(start of the plan)')}  [{', '.join(tags)}]", _fmt(bold=True))
        cur.insertBlock()
        if sec.get("wordDiffSkipped") or sec.get("word_diff_skipped"):
            cur.insertText(tr("Too many blocks: word level skipped."), QTextCharFormat())
            cur.insertBlock()
        ob, nb = old.get(str(sec.get("oldKey", sec.get("old_key")) or ""), []), new.get(str(sec.get("key", "")), [])
        for b in (sec.get("blocks") or [])[:MAX_BLOCKS]:
            if not isinstance(b, dict) or b.get("kind") == "unchanged":
                continue
            shown += 1
            kind = b.get("kind")
            oi, ni = b.get("oldIndex", b.get("old_index")), b.get("newIndex", b.get("new_index"))
            if kind == "added" and isinstance(ni, int) and 0 <= ni < len(nb):
                cur.insertText("+ " + nb[ni], _fmt(ADDED))
            elif kind == "removed" and isinstance(oi, int) and 0 <= oi < len(ob):
                cur.insertText("- " + ob[oi], _fmt(REMOVED, strike=True))
            elif kind == "changed":
                words = b.get("words")
                if isinstance(words, list):
                    cur.insertText("~ ", QTextCharFormat())
                    for w in words:
                        if isinstance(w, dict):
                            op, t = w.get("op"), _str(w.get("text"))
                            cur.insertText(
                                t,
                                _fmt(ADDED) if op == "insert" else _fmt(REMOVED, strike=True) if op == "delete" else QTextCharFormat(),
                            )
                elif isinstance(oi, int) and isinstance(ni, int) and 0 <= oi < len(ob) and 0 <= ni < len(nb):
                    cur.insertText("- " + ob[oi], _fmt(REMOVED, strike=True))
                    cur.insertBlock()
                    cur.insertText("+ " + nb[ni], _fmt(ADDED))
            cur.insertBlock()
    if shown == 0 and not any(
        isinstance(s, dict) and s.get("status") != "unchanged" for s in diff.get("sections") or []
    ):
        cur.insertText(tr("No differences in the text."), QTextCharFormat())
