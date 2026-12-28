"""Object View (CFA4-BINAURAL-MONITOR-001, B-08): where the objects of the clip being previewed
with headphones sound from, at the playhead.

Two views of the room, a plan (top) and a side view, with each object a point: beds are squares at
their loudspeaker's direction, dynamic objects are circles at their position. The positions come
from the headphone monitor's ``audio.render`` reply (``monitor.positions``). A click on an object
solos it, Ctrl+click mutes it, a click on empty space clears both; the choice is sent with the
next ``audio.render`` (``monitor.objects``) and changes only what the headphones play, never the
program or an export.

Automation ids: ``objectview.plan``, ``objectview.side``, ``objectview.clear``, ``objectview.info``.
"""

from __future__ import annotations

import math
from typing import Any

from PySide6.QtCore import QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QColor, QMouseEvent, QPainter, QPaintEvent, QPen
from PySide6.QtWidgets import QHBoxLayout, QLabel, QPushButton, QVBoxLayout, QWidget

from ..i18n import fmt, tr
from ..design import content_panels as CP
from ..design import scale

MAX_OBJECTS = 128
# Distance of the room's wall from the listener, in the engine's units (half room widths)
WALL = 1.0
RADIUS = 6.0


class ObjectPoint:
    """One object as the engine reports it (all numbers checked: the reply is untrusted)."""

    __slots__ = ("audible", "azimuth", "bed", "distance", "elevation", "gain", "index")

    def __init__(self, index: int, bed: bool, azimuth: float, elevation: float, distance: float, gain: float, audible: bool) -> None:
        self.index = index
        self.bed = bed
        self.azimuth = azimuth
        self.elevation = elevation
        self.distance = distance
        self.gain = gain
        self.audible = audible

    @property
    def x(self) -> float:
        """Right of the listener, -1 … 1 of the room (azimuth is counterclockwise: left positive)."""
        return -math.sin(math.radians(self.azimuth)) * math.cos(math.radians(self.elevation)) * self.distance

    @property
    def ahead(self) -> float:
        return math.cos(math.radians(self.azimuth)) * math.cos(math.radians(self.elevation)) * self.distance

    @property
    def up(self) -> float:
        return math.sin(math.radians(self.elevation)) * self.distance


def parse_positions(value: Any) -> list[ObjectPoint]:
    """The ``positions`` of a monitor reply as points; anything malformed is skipped."""
    out: list[ObjectPoint] = []
    if not isinstance(value, list):
        return out
    for p in value[:MAX_OBJECTS]:
        if not isinstance(p, dict):
            continue
        try:
            index = int(p["object"])
            nums = [float(p[k]) for k in ("azimuth", "elevation", "distance", "gain")]
        except (KeyError, TypeError, ValueError):
            continue
        if not all(math.isfinite(n) for n in nums) or not 0 <= index < MAX_OBJECTS:
            continue
        out.append(ObjectPoint(index, bool(p.get("bed")), nums[0], nums[1], max(0.0, nums[2]), nums[3], bool(p.get("audible", True))))
    return out


class ObjectMix:
    """Solo and mute of the objects (the ``monitor.objects`` of ``audio.render``)."""

    def __init__(self) -> None:
        self.solo: int | None = None
        self.mute: set[int] = set()

    def click(self, index: int, mute: bool) -> None:
        if mute:
            self.mute ^= {index}
        else:
            self.solo = None if self.solo == index else index

    def clear(self) -> None:
        self.solo, self.mute = None, set()

    def params(self) -> dict[str, Any] | None:
        """The ``monitor.objects`` field, or None when everything is heard."""
        if self.solo is None and not self.mute:
            return None
        out: dict[str, Any] = {}
        if self.solo is not None:
            out["solo"] = self.solo
        if self.mute:
            out["mute"] = sorted(self.mute)
        return out


class RoomView(QWidget):
    """One view of the room: ``plan`` (from above, ahead is up) or ``side`` (from the left)."""

    picked = Signal(object, bool)  # object index (-1: empty space), mute (64-bit safe)

    def __init__(self, kind: str, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.kind = kind
        self.points: list[ObjectPoint] = []
        self.setObjectName(f"objectview.{kind}")
        self.setMinimumSize(scale.px(140), scale.px(140))

    def _map(self, p: ObjectPoint) -> QPointF:
        side = min(self.width(), self.height()) - 16.0
        cx, cy = self.width() / 2.0, self.height() / 2.0
        k = side / 2.0 / (WALL * 1.45)
        if self.kind == "plan":
            return QPointF(cx + p.x * k, cy - p.ahead * k)
        return QPointF(cx - p.ahead * k, cy - p.up * k)

    def _at(self, pos: QPointF) -> int:
        best, best_d = -1, (RADIUS + 4.0) ** 2
        for p in self.points:
            q = self._map(p)
            d = (q.x() - pos.x()) ** 2 + (q.y() - pos.y()) ** 2
            if d <= best_d:
                best, best_d = p.index, d
        return best

    def mousePressEvent(self, event: QMouseEvent) -> None:
        mute = bool(event.modifiers() & Qt.KeyboardModifier.ControlModifier)
        self.picked.emit(self._at(event.position()), mute)

    def paintEvent(self, _event: QPaintEvent) -> None:
        painter = QPainter(self)
        painter.setRenderHint(QPainter.RenderHint.Antialiasing)
        side = min(self.width(), self.height()) - 16.0
        cx, cy = self.width() / 2.0, self.height() / 2.0
        painter.setPen(QPen(QColor(CP.OBJECT_VIEW_FRAME), 1))
        painter.drawRect(QRectF(cx - side / 2.0, cy - side / 2.0, side, side))
        painter.drawLine(QPointF(cx - 4, cy), QPointF(cx + 4, cy))
        painter.drawLine(QPointF(cx, cy - 4), QPointF(cx, cy + 4))
        for p in self.points:
            q = self._map(p)
            alpha = int(60 + 195 * min(1.0, max(0.0, p.gain)))
            colour = QColor(*CP.OBJECT_VIEW_POINT_RGB, alpha) if p.audible else QColor(*CP.OBJECT_VIEW_MUTED)
            painter.setPen(QPen(QColor(CP.OBJECT_VIEW_OUTLINE), 1))
            painter.setBrush(colour)
            if p.bed:
                painter.drawRect(QRectF(q.x() - RADIUS / 1.4, q.y() - RADIUS / 1.4, RADIUS * 1.4, RADIUS * 1.4))
            else:
                painter.drawEllipse(q, RADIUS, RADIUS)
        painter.end()


class ObjectViewPanel(QWidget):
    """Window ▸ Object View."""

    mix_changed = Signal()

    def __init__(self, parent: QWidget | None = None) -> None:
        super().__init__(parent)
        self.setObjectName("panel.ObjectView")
        self.mix = ObjectMix()
        self.points: list[ObjectPoint] = []
        self.plan = RoomView("plan", self)
        self.side = RoomView("side", self)
        self.info = QLabel(fmt("{objects} objects, {beds} bed channels", objects=0, beds=0), self)
        self.info.setObjectName("objectview.info")
        self.clear_button = QPushButton(tr("Reset"), self)
        self.clear_button.setObjectName("objectview.clear")
        views = QHBoxLayout()
        views.addWidget(self.plan)
        views.addWidget(self.side)
        layout = QVBoxLayout(self)
        layout.addLayout(views, 1)
        layout.addWidget(self.info)
        layout.addWidget(self.clear_button)
        for v in (self.plan, self.side):
            v.picked.connect(self._picked)
        self.clear_button.clicked.connect(self._clear)

    def set_positions(self, value: Any) -> None:
        """The ``positions`` of the newest monitor reply (None: no object audio)."""
        self.points = parse_positions(value)
        self.plan.points = self.side.points = self.points
        objects = sum(1 for p in self.points if not p.bed)
        if self.points:
            self.info.setText(fmt("{objects} objects, {beds} bed channels", objects=objects, beds=len(self.points) - objects))
        else:
            self.info.setText(fmt("{objects} objects, {beds} bed channels", objects=0, beds=0))
        self.plan.update()
        self.side.update()

    def _picked(self, index: int, mute: bool) -> None:
        if index < 0:
            self.mix.clear()
        else:
            self.mix.click(index, mute)
        self.mix_changed.emit()

    def _clear(self) -> None:
        self.mix.clear()
        self.mix_changed.emit()
