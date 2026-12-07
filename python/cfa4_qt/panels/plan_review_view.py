"""Plan Review document view (PLR-F1, variant A of the render spike): the plan's block model, as the engine
sends it (``plan.outline``), drawn into a ``QTextDocument`` with text formats. No HTML and no Markdown
parser runs in the GUI: raw HTML in a plan is a block of kind ``html_source`` and is shown as plain,
monospace source text, so a plan can not make the panel load anything or run anything.
"""

from __future__ import annotations

from typing import Any

from PySide6.QtGui import QColor, QFont, QTextBlockFormat, QTextCharFormat, QTextCursor, QTextDocument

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
    f.setBackground(QColor(128, 128, 128, 40))
    return f


def _heading(level: int) -> QTextCharFormat:
    f = QTextCharFormat()
    f.setFontWeight(QFont.Weight.Bold)
    f.setFontPointSize(max(10.0, 20.0 - 2.0 * max(1, min(level, 6))))
    return f


def render(doc: QTextDocument, sections: Any) -> dict[str, int]:
    """Draw ``sections`` (a list of ``{key, level, title, blocks}``) into ``doc`` and return the
    cursor position of each section key (to scroll to it from the outline)."""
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
        for block in blocks[:MAX_BLOCKS_PER_SECTION] if isinstance(blocks, list) else []:
            if isinstance(block, dict):
                _block(cur, block)
    return anchors


def _block(cur: QTextCursor, block: dict[str, Any]) -> None:
    kind = block.get("kind")
    text = _text(block.get("text"))
    plain = QTextCharFormat()
    if kind == "code":
        lang = block.get("lang")
        if isinstance(lang, str) and lang:
            cur.insertText(lang, _mono())
            cur.insertBlock()
        cur.insertText(text, _mono())
    elif kind == "html_source":
        cur.insertText(tr("HTML (shown as text, not run):"), plain)
        cur.insertBlock()
        cur.insertText(text, _mono())
    elif kind == "table":
        cur.insertText("\n".join(" │ ".join(row.split("\t")) for row in text.split("\n")), _mono())
    elif kind == "list_item":
        depth = block.get("depth", 0)
        depth = depth if isinstance(depth, int) and 0 <= depth < 20 else 0
        checked = block.get("checked")
        mark = "•" if checked is None else ("☑" if checked else "☐")
        cur.insertText("    " * depth + mark + " " + text, plain)
    elif kind == "alert":
        label = str(block.get("label", ""))
        cur.insertText(f"[{tr(ALERT_TITLES.get(label, label))}] {text}", plain)
    elif kind == "quote":
        cur.insertText("│ " + text.replace("\n", "\n│ "), plain)
    elif kind == "rule":
        cur.insertText("─" * 24, plain)
    elif kind == "metadata":
        cur.insertText(text, _mono())
    else:
        cur.insertText(text, plain)
    cur.insertBlock()
