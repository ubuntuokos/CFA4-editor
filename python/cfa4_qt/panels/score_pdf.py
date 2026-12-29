"""The score as sheet music in a PDF file: every track, four bars to a line, A4 pages."""

from __future__ import annotations

import os
import tempfile
from pathlib import Path
from typing import Any

from PySide6.QtCore import QPointF
from PySide6.QtGui import QColor, QPageSize, QPainter, QPdfWriter

from ..design import content
from .score_time import bar_quarters, length_quarters, quarters, tempo_segments
from .score_views import bass_clef, draw_staff

DPI = 150
BARS_PER_LINE = 4
MAX_LINES = 4000  # about 500 pages


def write_pdf(path: str, score: dict[str, Any]) -> bool:
    """Write the file whole or not at all; False when it could not be written."""
    try:
        handle, temporary = tempfile.mkstemp(suffix=".pdf", dir=Path(path).parent)
        os.close(handle)
    except OSError:
        return False
    ok = False
    try:
        ok = _paint(temporary, score)
        if ok:
            os.replace(temporary, path)
    except OSError:
        ok = False
    finally:
        Path(temporary).unlink(missing_ok=True)
    return ok


def _paint(path: str, score: dict[str, Any]) -> bool:
    writer = QPdfWriter(path)
    writer.setResolution(DPI)
    writer.setPageSize(QPageSize(QPageSize.PageSizeId.A4))
    title = str(score.get("title") or "")
    writer.setTitle(title)
    p = QPainter()
    if not p.begin(writer):
        return False
    try:
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        width, height = float(writer.width()), float(writer.height())
        half = DPI / 24  # half a staff space
        margin = 8 * half
        ink = QColor(content.SCORE_PRINT_INK)
        line_height = 26 * half
        p.setPen(ink)
        p.drawText(QPointF(0, 4 * half), title)
        y = 8 * half
        segments = tempo_segments(score)
        bars = bar_quarters(score, max(length_quarters(score), 1))
        tracks = [t for t in score.get("tracks") or [] if isinstance(t, dict)]
        lines = 0
        for first in range(0, len(bars) - 1, BARS_PER_LINE):
            start = bars[first]
            end = bars[min(first + BARS_PER_LINE, len(bars) - 1)]
            span = max(end - start, 1.0)

            def x_of(q: float, start: float = start, span: float = span) -> float:
                return margin + (q - start) / span * (width - margin - half)

            for track in tracks:
                lines += 1
                if lines > MAX_LINES:
                    return False
                if y + line_height > height:
                    if not writer.newPage():
                        return False
                    y = 0.0
                notes = [n for n in track.get("notes") or []]
                inside = [n for n in notes if start <= _quarter(segments, n) < end]
                p.setPen(ink)
                p.drawText(QPointF(0, y + 3 * half), str(track.get("name") or ""))
                draw_staff(
                    p, inside, segments, [b for b in bars if start < b <= end], x_of, ink,
                    bass_clef(notes), y + 17 * half, half, 0.0, width, margin,
                )
                y += line_height
        return True
    finally:
        p.end()


def _quarter(segments: list[tuple[int, float, int]], note: dict[str, Any]) -> float:
    return quarters(segments, int(note["start"]))
