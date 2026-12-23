"""Plan Review annotations (PLR-F2, WP6): turning a text selection in the document into the anchor offsets
the engine wants, and an annotation's place back into a document range.

The offsets are Unicode **scalar** offsets in the section's canonical text (the blocks' texts joined by
``\\n``), the same as ``cfa4_plan_review::anchor`` in Rust; the document counts UTF-16 units, so every
conversion goes through the block text of a :class:`Segment`. A selection is moved out to grapheme
boundaries first (F2 plan 3.1), so an annotation never cuts a letter and its accent, or an emoji, apart.
"""

from __future__ import annotations

from dataclasses import dataclass

from PySide6.QtCore import QTextBoundaryFinder

from .plan_review_view import Segment

MAX_SELECTION_SCALARS = 4000  # the engine's limit (limits.rs); the engine checks again


@dataclass(frozen=True)
class Selected:
    """A usable selection: a section and scalar offsets (the engine reads the quote from the stored text)."""

    section_key: str
    start: int
    end: int


class SelectionError(Exception):
    """A selection that can not be annotated; ``code`` is one of ``empty``, ``outside``, ``sections``, ``too_long``."""

    def __init__(self, code: str) -> None:
        super().__init__(code)
        self.code = code


def _u16_units(ch: str) -> int:
    return 2 if ord(ch) > 0xFFFF else 1


def _boundaries(text: str) -> list[int]:
    """The grapheme boundaries of ``text`` in UTF-16 units, ascending, including 0 and the end."""
    finder = QTextBoundaryFinder(QTextBoundaryFinder.BoundaryType.Grapheme, text)
    out = [0]
    while True:
        pos = finder.toNextBoundary()
        if pos < 0:
            break
        out.append(pos)
    end = sum(_u16_units(c) for c in text)
    if out[-1] != end:
        out.append(end)
    return out


def snap(text: str, unit: int, down: bool) -> int:
    """``unit`` (UTF-16 units into ``text``) moved to the previous (``down``) or next grapheme boundary."""
    bounds = _boundaries(text)
    if down:
        return max((b for b in bounds if b <= unit), default=0)
    return min((b for b in bounds if b >= unit), default=bounds[-1])


def _scalars_before(text: str, unit: int) -> int:
    """How many scalars of ``text`` lie before UTF-16 offset ``unit`` (``unit`` is on a scalar boundary)."""
    seen = 0
    for count, ch in enumerate(text):
        if seen >= unit:
            return count
        seen += _u16_units(ch)
    return len(text)


def _unit_of_scalar(text: str, scalar: int) -> int:
    return sum(_u16_units(c) for c in text[:scalar])


def _find(segments: list[Segment], pos: int, prefer_end: bool) -> Segment | None:
    for seg in segments:
        if seg.doc_start <= pos <= seg.doc_end and (prefer_end or pos < seg.doc_end or seg.doc_start == seg.doc_end):
            return seg
    return None


def selection_to_range(segments: list[Segment], start: int, end: int) -> Selected:
    """The annotation range of the document selection ``start``..``end`` (document positions)."""
    if start > end:
        start, end = end, start
    if start == end:
        raise SelectionError("empty")
    first = _find(segments, start, prefer_end=False)
    last = _find(segments, end, prefer_end=True)
    if first is None or last is None or not first.ok or not last.ok:
        raise SelectionError("outside")
    if first.section_key != last.section_key:
        raise SelectionError("sections")
    a = snap(first.text, start - first.doc_start, down=True)
    b = snap(last.text, end - last.doc_start, down=False)
    from_scalar = first.canon_start + _scalars_before(first.text, a)
    to_scalar = last.canon_start + _scalars_before(last.text, b)
    if to_scalar <= from_scalar:
        raise SelectionError("empty")
    if to_scalar - from_scalar > MAX_SELECTION_SCALARS:
        raise SelectionError("too_long")
    return Selected(first.section_key, from_scalar, to_scalar)


def range_to_doc(segments: list[Segment], section_key: str, start: int, end: int) -> tuple[int, int] | None:
    """The document range of a section range, or ``None`` if either end is not in a drawn block text."""
    if end <= start:
        return None

    def locate(scalar: int, closing: bool) -> int | None:
        for seg in segments:
            if seg.section_key != section_key or not seg.ok:
                continue
            length = len(seg.text)
            inside = (
                seg.canon_start < scalar <= seg.canon_start + length
                if closing
                else seg.canon_start <= scalar < seg.canon_start + length
            )
            if inside:
                return seg.doc_start + _unit_of_scalar(seg.text, scalar - seg.canon_start)
        return None

    a, b = locate(start, closing=False), locate(end, closing=True)
    if a is None or b is None or b <= a:
        return None
    return a, b
