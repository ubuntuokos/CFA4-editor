"""The two views of one score track: the Piano Roll (edits) and the sheet music (shows)."""

from __future__ import annotations

from collections.abc import Callable
from typing import Any

from PySide6.QtCore import QEvent, QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QColor, QKeyEvent, QMouseEvent, QPainter, QPaintEvent, QPen
from PySide6.QtWidgets import QWidget

from ..design import scale
from .score_time import bar_quarters, length_quarters, quarters, tempo_segments, ticks

MAX_WIDTH = 200_000  # a wider widget is squeezed instead
BLACK_KEYS = frozenset((1, 3, 6, 8, 10))
# pitch class -> diatonic step, black keys written as sharps
STEPS = (0, 0, 1, 1, 2, 3, 3, 4, 4, 5, 5, 6)


class _ScoreView(QWidget):
    def __init__(self, quarter_width: int, margin: int, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.base_width = quarter_width
        self.margin = margin
        self.quarter_width = float(quarter_width)
        self.score: dict[str, Any] | None = None
        self.track = 0
        self.segments = tempo_segments({})
        self.bars: list[float] = [0.0]

    def notes(self) -> list[dict[str, Any]]:
        tracks = (self.score or {}).get("tracks") or []
        return list(tracks[self.track].get("notes") or []) if 0 <= self.track < len(tracks) else []

    def set_score(self, score: dict[str, Any] | None, track: int) -> None:
        self.score, self.track = score, track
        data = score or {}
        self.segments = tempo_segments(data)
        end = length_quarters(data) + 16
        self.bars = bar_quarters(data, end)
        self.quarter_width = min(float(scale.px(self.base_width)), (MAX_WIDTH - self.margin) / end)
        self.setMinimumWidth(int(self.margin + end * self.quarter_width))
        self.update()

    def x_of(self, quarter: float) -> float:
        return self.margin + quarter * self.quarter_width

    def quarter_at(self, x: float) -> float:
        return max(0.0, (x - self.margin) / self.quarter_width)


class PianoRoll(_ScoreView):
    """Click an empty cell to add a note, drag a note to move it, drag its right end to change
    its length, Delete removes the selected note."""

    add_note = Signal(int, object, object)  # pitch, start, duration (ticks exceed a C int)
    edit_note = Signal(int, int, object, object)  # index, pitch, start, duration
    delete_note = Signal(int)  # index

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(24, 0, parent)
        self.setObjectName("score.pianoRoll")
        self.setFocusPolicy(Qt.FocusPolicy.StrongFocus)
        self.grid = 4  # the note value snapped to: 4 = quarter, 8 = eighth
        self.selected: int | None = None
        self.drag: tuple[int, bool, float, int] | None = None  # index, resizing, quarter offset, row
        self.ghost: tuple[int, int, int] | None = None  # pitch, start, duration while dragging
        self.setMinimumHeight(128 * self.row_height())

    def row_height(self) -> int:
        return scale.px(10)

    def set_score(self, score: dict[str, Any] | None, track: int) -> None:
        if track != self.track or self.selected is None:
            self.selected = None
        super().set_score(score, track)
        if self.selected is not None and self.selected >= len(self.notes()):
            self.selected = None
        self.drag = self.ghost = None

    def rect_of(self, pitch: int, start: int, duration: int) -> QRectF:
        x = self.x_of(quarters(self.segments, start))
        w = self.x_of(quarters(self.segments, start + duration)) - x
        h = self.row_height()
        return QRectF(x, (127 - pitch) * h, max(w, 2.0), h)

    def note_at(self, pos: QPointF) -> int | None:
        notes = self.notes()
        for i in range(len(notes) - 1, -1, -1):
            n = notes[i]
            if self.rect_of(int(n["pitch"]), int(n["start"]), int(n["duration"])).contains(pos):
                return i
        return None

    def pitch_at(self, y: float) -> int:
        return max(0, min(127, 127 - int(y // self.row_height())))

    def snap(self, quarter: float) -> float:
        step = 4 / self.grid
        return (quarter // step) * step

    def mousePressEvent(self, e: QMouseEvent) -> None:
        if e.button() != Qt.MouseButton.LeftButton or self.score is None or not self.notes_track():
            return
        self.setFocus(Qt.FocusReason.MouseFocusReason)
        pos = e.position()
        hit = self.note_at(pos)
        if hit is None:
            start = self.snap(self.quarter_at(pos.x()))
            at = ticks(self.segments, start)
            self.selected = None
            self.add_note.emit(self.pitch_at(pos.y()), at, ticks(self.segments, start + 4 / self.grid) - at)
            return
        n = self.notes()[hit]
        rect = self.rect_of(int(n["pitch"]), int(n["start"]), int(n["duration"]))
        resizing = pos.x() >= rect.right() - min(scale.px(6), rect.width() / 2)
        offset = self.quarter_at(pos.x()) - quarters(self.segments, int(n["start"]))
        self.selected = hit
        self.drag = (hit, resizing, offset, self.pitch_at(pos.y()))
        self.update()

    def notes_track(self) -> bool:
        return 0 <= self.track < len((self.score or {}).get("tracks") or [])

    def mouseMoveEvent(self, e: QMouseEvent) -> None:
        if self.drag is None:
            return
        index, resizing, offset, row = self.drag
        n = self.notes()[index]
        pitch, start, duration = int(n["pitch"]), int(n["start"]), int(n["duration"])
        step = 4 / self.grid
        if resizing:
            first = quarters(self.segments, start)
            end = max(self.snap(self.quarter_at(e.position().x())) + step, first + step)
            duration = max(1, ticks(self.segments, end) - start)
        else:
            moved = self.quarter_at(e.position().x()) - offset
            first = quarters(self.segments, start)
            # a note off the grid keeps its distance from it
            steps = round((moved - first) / step)
            if steps:
                start = ticks(self.segments, max(0.0, first + steps * step))
            pitch = max(0, min(127, pitch + self.pitch_at(e.position().y()) - row))
        self.ghost = (pitch, start, duration)
        self.update()

    def mouseReleaseEvent(self, e: QMouseEvent) -> None:
        drag, ghost = self.drag, self.ghost
        self.drag = self.ghost = None
        self.update()
        if drag is None or ghost is None:
            return
        n = self.notes()[drag[0]]
        if ghost != (int(n["pitch"]), int(n["start"]), int(n["duration"])):
            self.selected = None  # the engine orders the notes again
            self.edit_note.emit(drag[0], *ghost)

    def event(self, e: QEvent) -> bool:
        # Delete is also the timeline's shortcut: with a note selected it is this view's key
        if (
            e.type() == QEvent.Type.ShortcutOverride
            and isinstance(e, QKeyEvent)
            and self.selected is not None
            and e.key() in (Qt.Key.Key_Delete, Qt.Key.Key_Backspace)
        ):
            e.accept()
            return True
        return super().event(e)

    def keyPressEvent(self, e: QKeyEvent) -> None:
        if self.selected is not None and e.key() in (Qt.Key.Key_Delete, Qt.Key.Key_Backspace):
            index, self.selected = self.selected, None
            self.delete_note.emit(index)
            return
        super().keyPressEvent(e)

    def paintEvent(self, e: QPaintEvent) -> None:
        p = QPainter(self)
        area = QRectF(e.rect())
        palette = self.palette()
        p.fillRect(area, palette.base())
        h = self.row_height()
        top, bottom = self.pitch_at(area.top()), self.pitch_at(area.bottom())
        for pitch in range(bottom, top + 1):
            y = (127 - pitch) * h
            if pitch % 12 in BLACK_KEYS:
                p.fillRect(QRectF(area.left(), y, area.width(), h), palette.alternateBase())
            if pitch % 12 == 0:
                p.setPen(QPen(palette.mid().color(), 1))
                p.drawLine(QPointF(area.left(), y + h), QPointF(area.right(), y + h))
        step = 4 / self.grid
        first = int(self.quarter_at(area.left()) / step)
        last = int(self.quarter_at(area.right()) / step) + 1
        p.setPen(QPen(palette.midlight().color(), 1))
        for i in range(first, min(last, first + 4000) + 1):
            x = self.x_of(i * step)
            p.drawLine(QPointF(x, area.top()), QPointF(x, area.bottom()))
        p.setPen(QPen(palette.text().color(), 1))
        for q in self.bars:
            x = self.x_of(q)
            if area.left() <= x <= area.right():
                p.drawLine(QPointF(x, area.top()), QPointF(x, area.bottom()))
        for i, n in enumerate(self.notes()):
            rect = self.rect_of(int(n["pitch"]), int(n["start"]), int(n["duration"]))
            if self.drag is not None and self.ghost is not None and i == self.drag[0]:
                rect = self.rect_of(*self.ghost)
            if not rect.intersects(area):
                continue
            p.fillRect(rect.adjusted(0, 1, -1, -1), palette.highlight() if i == self.selected else palette.link())
        p.end()


class StaffView(_ScoreView):
    """The selected track on one staff: note heads, stems, flags, sharps, ledger and bar lines.
    Ties, rests, beams and tuplets are not drawn."""

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(40, scale.px(36), parent)
        self.setObjectName("score.staff")
        self.setMinimumHeight(scale.px(160))

    def paintEvent(self, e: QPaintEvent) -> None:
        p = QPainter(self)
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        area = QRectF(e.rect())
        palette = self.palette()
        p.fillRect(area, palette.base())
        half = scale.px(5)  # half the distance of two staff lines: one diatonic step
        draw_staff(
            p, self.notes(), self.segments, self.bars[1:], self.x_of, palette.text().color(),
            bass_clef(self.notes()), self.height() / 2 + 4 * half, half, area.left(), area.right(), self.margin,
        )
        p.end()


def bass_clef(notes: list[dict[str, Any]]) -> bool:
    return bool(notes) and sum(int(n["pitch"]) for n in notes) / len(notes) < 60


def draw_staff(
    p: QPainter,
    notes: list[dict[str, Any]],
    segments: list[tuple[int, float, int]],
    bar_lines: list[float],
    x_of: Callable[[float], float],
    ink: QColor,
    bass: bool,
    bottom: float,
    half: float,
    left: float,
    right: float,
    margin: float,
) -> None:
    """One staff with its clef at ``left``, lines up to ``right``; ``bottom`` is the lowest line.
    Draws the notes and bar lines that fall between the two."""
    bottom_step = 18 if bass else 30  # G2 or E4, the lowest line
    p.setPen(QPen(ink, max(1.0, half / 8)))
    for line in range(5):
        y = bottom - 2 * line * half
        p.drawLine(QPointF(left, y), QPointF(right, y))
    font = p.font()
    font.setPixelSize(int(6 * half))
    p.setFont(font)
    # the clef letter sits on its own line: F on the fourth, G on the second
    clef_y = bottom - (6 if bass else 2) * half
    p.drawText(QRectF(0, clef_y - 4 * half, margin, 8 * half), Qt.AlignmentFlag.AlignCenter, "F" if bass else "G")
    for q in bar_lines:
        x = x_of(q) - half
        if left <= x <= right:
            p.drawLine(QPointF(x, bottom - 8 * half), QPointF(x, bottom))
    font.setPixelSize(int(3 * half))
    p.setFont(font)
    for n in notes:
        pitch = int(n["pitch"])
        start = quarters(segments, int(n["start"]))
        length = quarters(segments, int(n["start"]) + int(n["duration"])) - start
        x = x_of(start) + half
        if x < left - 8 * half or x > right + 8 * half:
            continue
        step = (pitch // 12 - 1) * 7 + STEPS[pitch % 12]
        y = bottom - (step - bottom_step) * half
        for extra in range(bottom_step - 2, step - 1, -2):
            ly = bottom - (extra - bottom_step) * half
            p.drawLine(QPointF(x - 2 * half, ly), QPointF(x + 2 * half, ly))
        for extra in range(bottom_step + 10, step + 1, 2):
            ly = bottom - (extra - bottom_step) * half
            p.drawLine(QPointF(x - 2 * half, ly), QPointF(x + 2 * half, ly))
        if pitch % 12 in BLACK_KEYS:
            p.drawText(QPointF(x - 3.5 * half, y + half), "#")
        p.setBrush(ink if length < 1.99 else Qt.BrushStyle.NoBrush)
        p.drawEllipse(QPointF(x, y), 1.3 * half, half)
        if length >= 3.99:
            continue
        up = step < bottom_step + 4
        sx = x + 1.3 * half if up else x - 1.3 * half
        sy = y - 7 * half if up else y + 7 * half
        p.drawLine(QPointF(sx, y), QPointF(sx, sy))
        for flag in range((length < 0.99) + (length < 0.49)):
            fy = sy + (flag * 2 * half if up else -flag * 2 * half)
            p.drawLine(QPointF(sx, fy), QPointF(sx + 2 * half, fy + (2 * half if up else -2 * half)))
