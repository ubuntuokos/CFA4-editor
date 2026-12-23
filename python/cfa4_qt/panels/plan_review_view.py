"""Plan Review document view (PLR-F1, variant A of the render spike): the plan's block model, as the engine
sends it (``plan.outline``), drawn into a ``QTextDocument`` with text formats. No HTML and no Markdown
parser runs in the GUI: raw HTML in a plan is a block of kind ``html_source`` and is shown as plain,
monospace source text, so a plan can not make the panel load anything or run anything.
"""

from __future__ import annotations

from dataclasses import dataclass
from typing import Any

from PySide6.QtGui import QColor, QFont, QTextBlockFormat, QTextCharFormat, QTextCursor, QTextDocument

from ..design import content_panels as CP
from ..i18n import N_, tr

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
    f.setBackground(QColor(*CP.PLAN_MONO_BG))
    return f


def _heading(level: int) -> QTextCharFormat:
    f = QTextCharFormat()
    f.setFontWeight(QFont.Weight.Bold)
    f.setFontPointSize(max(10.0, 20.0 - 2.0 * max(1, min(level, 6))))
    return f


@dataclass
class Segment:
    """One block text that sits in the document exactly as the engine's canonical text has it.

    ``doc_start``/``doc_end`` are document positions (UTF-16 units); ``canon_start`` is the scalar offset of
    the block text in the section's canonical text (the blocks' texts joined by ``\\n``, as the engine
    makes it). ``ok`` is false when the drawn text differs from the block text (it was shortened, or the
    document changed a character): such a block can not carry an annotation.
    """

    section_key: str
    doc_start: int
    doc_end: int
    text: str
    canon_start: int
    ok: bool


def render(doc: QTextDocument, sections: Any, segments: list[Segment] | None = None) -> dict[str, int]:
    """Draw ``sections`` (a list of ``{key, level, title, blocks}``) into ``doc`` and return the
    cursor position of each section key (to scroll to it from the outline). When ``segments`` is a list,
    the verbatim block texts are appended to it, for the anchors of annotations."""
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
        canon = 0
        for block in blocks[:MAX_BLOCKS_PER_SECTION] if isinstance(blocks, list) else []:
            if not isinstance(block, dict):
                continue
            raw = block.get("text")
            raw_len = len(raw) if isinstance(raw, str) else 0
            at = _block(cur, block)
            if segments is not None and at is not None and isinstance(raw, str):
                segments.append(_segment(doc, key, at, raw, canon))
            canon += raw_len + 1
    return anchors


def _utf16_len(text: str) -> int:
    return len(text.encode("utf-16-le", "surrogatepass")) // 2


def _segment(doc: QTextDocument, key: str, start: int, raw: str, canon: int) -> Segment:
    """The segment of a block text drawn at ``start``, checked against what the document really holds."""
    text = _text(raw)
    end = start + _utf16_len(text)
    check = QTextCursor(doc)
    check.setPosition(min(start, max(0, doc.characterCount() - 1)))
    check.setPosition(min(end, max(0, doc.characterCount() - 1)), QTextCursor.MoveMode.KeepAnchor)
    drawn = check.selectedText().replace("\u2029", "\n")
    return Segment(key, start, end, text, canon, ok=text == raw and drawn == raw)


def _block(cur: QTextCursor, block: dict[str, Any]) -> int | None:
    """Draw one block; returns the document position of its text when it is drawn verbatim, else ``None``."""
    kind = block.get("kind")
    text = _text(block.get("text"))
    plain = QTextCharFormat()
    at: int | None = None
    if kind == "code":
        lang = block.get("lang")
        if isinstance(lang, str) and lang:
            cur.insertText(lang, _mono())
            cur.insertBlock()
        at = cur.position()
        cur.insertText(text, _mono())
    elif kind == "html_source":
        cur.insertText(tr("HTML (shown as text, not run):"), plain)
        cur.insertBlock()
        at = cur.position()
        cur.insertText(text, _mono())
    elif kind == "table":
        cur.insertText("\n".join(" │ ".join(row.split("\t")) for row in text.split("\n")), _mono())
    elif kind == "list_item":
        depth = block.get("depth", 0)
        depth = depth if isinstance(depth, int) and 0 <= depth < 20 else 0
        checked = block.get("checked")
        mark = "•" if checked is None else ("☑" if checked else "☐")
        cur.insertText("    " * depth + mark + " ", plain)
        at = cur.position()
        cur.insertText(text, plain)
    elif kind == "alert":
        label = str(block.get("label", ""))
        cur.insertText(f"[{tr(ALERT_TITLES.get(label, label))}] ", plain)
        at = cur.position()
        cur.insertText(text, plain)
    elif kind == "quote":
        cur.insertText("│ " + text.replace("\n", "\n│ "), plain)
    elif kind == "rule":
        cur.insertText("─" * 24, plain)
    elif kind == "metadata":
        at = cur.position()
        cur.insertText(text, _mono())
    else:
        at = cur.position()
        cur.insertText(text, plain)
    cur.insertBlock()
    return at
