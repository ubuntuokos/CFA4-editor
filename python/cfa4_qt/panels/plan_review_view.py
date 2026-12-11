"""Plan Review document view (PLR-F1, variant A of the render spike): the plan's block model, as the engine
sends it (``plan.outline``), drawn into a ``QTextDocument`` with text formats. No HTML and no Markdown
parser runs in the GUI: raw HTML in a plan is a block of kind ``html_source`` and is shown as plain,
monospace source text, so a plan can not make the panel load anything or run anything.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtGui import QColor, QFont, QTextBlockFormat, QTextCharFormat, QTextCursor, QTextDocument

from ..i18n import N_, tr
from .plan_review_map import Seg

MAX_SECTIONS = 5000
MAX_BLOCKS_PER_SECTION = 5000
MAX_TEXT = 1_000_000
ALERT_TITLES = {
    "note": N_("Note"),
    "tip": N_("Tip"),
    "important": N_("Important"),
    "warning": N_("Warning"),
    "caution": N_("Caution"),
}
MONO = "monospace"


def _text(value: Any) -> str:
    return value[:MAX_TEXT] if isinstance(value, str) else ""


def _mono() -> QTextCharFormat:
    f = QTextCharFormat()
    f.setFontFamilies([MONO])
    f.setFontFixedPitch(True)
    f.setBackground(QColor(128, 128, 128, 40))
    return f


def _heading(level: int) -> QTextCharFormat:
    f = QTextCharFormat()
    f.setFontWeight(QFont.Weight.Bold)
    f.setFontPointSize(max(10.0, 20.0 - 2.0 * max(1, min(level, 6))))
    return f


def render(doc: QTextDocument, sections: Any, segs: list[Seg] | None = None) -> dict[str, int]:
    """Draw ``sections`` (a list of ``{key, level, title, blocks}``) into ``doc`` and return the
    cursor position of each section key (to scroll to it from the outline). If ``segs`` is a list,
    every verbatim piece of canonical text is recorded in it (see ``plan_review_map``)."""
    doc.clear()
    anchors: dict[str, int] = {}
    cur = QTextCursor(doc)
    first = True
    rows = sections[:MAX_SECTIONS] if isinstance(sections, list) else []
    for sec in rows:
        if not isinstance(sec, dict):
            continue
        key = str(sec.get("key", ""))
        level = sec.get("level", 0)
        level = level if isinstance(level, int) else 0
        title = _text(sec.get("title"))
        if not first:
            cur.insertBlock()
        first = False
        anchors[key] = cur.position()
        if level > 0:
            cur.setBlockFormat(QTextBlockFormat())
            cur.insertText(title, _heading(level))
            cur.insertBlock()
        blocks = sec.get("blocks")
        canon = 0  # scalar offset of the next block in the section's canonical text
        for block in blocks[:MAX_BLOCKS_PER_SECTION] if isinstance(blocks, list) else []:
            if isinstance(block, dict):
                rec = _Recorder(segs, key, canon) if segs is not None else None
                _block(cur, block, rec)
                canon += len(_text(block.get("text"))) + 1
            else:
                canon += 1
    return anchors


class _Recorder:
    """Notes where a block's verbatim text lands in the document."""

    def __init__(self, segs: list[Seg], key: str, base: int) -> None:
        self.segs, self.key, self.base = segs, key, base

    def put(self, cur: QTextCursor, text: str, inner: int, fmt: QTextCharFormat) -> None:
        """Insert ``text`` (which is ``inner`` scalars into the block's text) and record it."""
        if text:
            self.segs.append(Seg(self.key, cur.position(), self.base + inner, text))
        cur.insertText(text, fmt)


def _put(cur: QTextCursor, rec: _Recorder | None, text: str, inner: int, fmt: QTextCharFormat) -> None:
    if rec is None:
        cur.insertText(text, fmt)
    else:
        rec.put(cur, text, inner, fmt)


def _block(cur: QTextCursor, block: dict[str, Any], rec: _Recorder | None = None) -> None:
    kind = block.get("kind")
    text = _text(block.get("text"))
    plain = QTextCharFormat()
    if kind == "code":
        lang = block.get("lang")
        if isinstance(lang, str) and lang:
            cur.insertText(lang, _mono())
            cur.insertBlock()
        _put(cur, rec, text, 0, _mono())
    elif kind == "html_source":
        cur.insertText(tr("HTML (shown as text, not run):"), plain)
        cur.insertBlock()
        _put(cur, rec, text, 0, _mono())
    elif kind == "table":
        inner = 0
        for i, row in enumerate(text.split("\n")):
            if i:
                cur.insertText("\n", _mono())
                inner += 1
            for j, cell in enumerate(row.split("\t")):
                if j:
                    cur.insertText(" │ ", _mono())
                    inner += 1
                _put(cur, rec, cell, inner, _mono())
                inner += len(cell)
    elif kind == "list_item":
        depth = block.get("depth", 0)
        depth = depth if isinstance(depth, int) and 0 <= depth < 20 else 0
        checked = block.get("checked")
        mark = "•" if checked is None else ("☑" if checked else "☐")
        cur.insertText("    " * depth + mark + " ", plain)
        _put(cur, rec, text, 0, plain)
    elif kind == "alert":
        label = str(block.get("label", ""))
        cur.insertText(f"[{tr(ALERT_TITLES.get(label, label))}] ", plain)
        _put(cur, rec, text, 0, plain)
    elif kind == "quote":
        inner = 0
        for i, line in enumerate(text.split("\n")):
            cur.insertText(("\n" if i else "") + "│ ", plain)
            if i:
                inner += 1
            _put(cur, rec, line, inner, plain)
            inner += len(line)
    elif kind == "rule":
        cur.insertText("─" * 24, plain)
    elif kind == "metadata":
        _put(cur, rec, text, 0, _mono())
    else:
        _put(cur, rec, text, 0, plain)
    cur.insertBlock()
