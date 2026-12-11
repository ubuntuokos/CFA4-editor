"""Plan Review (PLR-F2): the map between the drawn document and the canonical section text.

The engine anchors a note in Unicode **scalar values** of a section's canonical text (blocks joined by
``\\n``). The document the panel draws has decorations (list marks, quote bars, table separators) and
counts UTF-16 units, so every verbatim piece of text is recorded as a segment and a selection is mapped
through the segments. Nothing here touches the engine or the database.
"""

from __future__ import annotations

from typing import NamedTuple


class Seg(NamedTuple):
    """One verbatim piece of canonical text in the document."""

    key: str  # section key
    doc_start: int  # QTextDocument position of its first character
    canon_start: int  # scalar offset in the section's canonical text
    text: str


def u16_len(text: str) -> int:
    """Length of ``text`` in UTF-16 code units (what ``QTextDocument`` counts)."""
    return sum(2 if ord(c) > 0xFFFF else 1 for c in text)


def _u16_to_scalar(text: str, units: int) -> int:
    """Scalar index in ``text`` for a UTF-16 offset (a position inside a surrogate pair rounds down)."""
    used = 0
    for i, c in enumerate(text):
        w = 2 if ord(c) > 0xFFFF else 1
        if used + w > units:
            return i
        used += w
    return len(text)


def _scalar_to_u16(text: str, scalars: int) -> int:
    return u16_len(text[:scalars])


def selection_to_range(segs: list[Seg], a: int, b: int) -> tuple[str, int, int] | None:
    """Map a document selection ``a..b`` to ``(section key, start, end)`` in scalar offsets, or ``None``
    when it is empty, outside the text, or spans two sections."""
    if a > b:
        a, b = b, a
    first: tuple[Seg, int] | None = None
    last: tuple[Seg, int] | None = None
    for seg in segs:
        seg_end = seg.doc_start + u16_len(seg.text)
        if seg_end <= a or seg.doc_start >= b:
            continue
        lo = max(a, seg.doc_start) - seg.doc_start
        hi = min(b, seg_end) - seg.doc_start
        if first is None:
            first = (seg, seg.canon_start + _u16_to_scalar(seg.text, lo))
        last = (seg, seg.canon_start + _u16_to_scalar(seg.text, hi))
    if first is None or last is None or first[0].key != last[0].key:
        return None
    start, end = first[1], last[1]
    return (first[0].key, start, end) if end > start else None


def range_to_doc(segs: list[Seg], key: str, start: int, end: int) -> list[tuple[int, int]]:
    """Document ranges (one per segment touched) that show the canonical range ``start..end``."""
    out: list[tuple[int, int]] = []
    for seg in segs:
        if seg.key != key:
            continue
        n = len(seg.text)
        lo, hi = max(start, seg.canon_start), min(end, seg.canon_start + n)
        if hi > lo:
            out.append(
                (
                    seg.doc_start + _scalar_to_u16(seg.text, lo - seg.canon_start),
                    seg.doc_start + _scalar_to_u16(seg.text, hi - seg.canon_start),
                )
            )
    return out
