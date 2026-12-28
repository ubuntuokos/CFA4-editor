"""Painting on the Program monitor (CFA4-IMAGE-INTELLIGENCE-001 K2.4 step 2): with the Paint effect
selected in Effect Controls, a drag on the picture is one clone or eraser stroke.

The engine's ``program.overlay`` answers ``paint`` (the clip, the effect, the source size and the
matrix from source pixels to the frame); a finished drag sends one ``paint.addStroke``, so one
stroke is one undo step. Ctrl-click picks the clone source. ``[`` and ``]`` change the brush size,
Esc drops the stroke being drawn.

Automation: ``overlay.hit("paint.box")`` is the middle of the painted picture.
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Any

from PySide6.QtCore import QPointF, Qt
from PySide6.QtGui import QColor, QKeyEvent, QMouseEvent, QPainter, QPainterPath, QPen, QTransform

from .. import theme

MAX_POINTS = 20_000  # as the engine's limit
MIN_SIZE, MAX_SIZE = 1.0, 2000.0
MIN_STEP = 1.0  # view pixels between two recorded points


@dataclass
class PaintSettings:
    """The brush the next stroke is made with; Effect Controls edits it, the monitor reads it."""

    tool: str = "clone"
    size: float = 80.0  # source pixels
    hardness: float = 0.8
    opacity: float = 1.0
    flow: float = 1.0
    aligned: bool = True
    scale: float = 1.0
    rotation: float = 0.0
    mirror: bool = False
    frame_offset: int = 0
    include_strokes: bool = False
    this_frame: bool = False
    source: tuple[float, float] | None = None  # source pixels
    anchor: tuple[float, float] | None = None  # where the aligned source was first used

    def pick_source(self, at: tuple[float, float]) -> None:
        self.source, self.anchor = at, None

    def resize(self, up: bool) -> None:
        self.size = min(MAX_SIZE, max(MIN_SIZE, self.size * (1.15 if up else 1 / 1.15)))

    def source_under(self, at: tuple[float, float]) -> tuple[float, float] | None:
        """What a stroke starting now would read at ``at`` (the renderer's mapping)."""
        if self.source is None:
            return None
        anchor = self.anchor if self.aligned and self.anchor is not None else at
        a = math.radians(-self.rotation)
        k, flip = 1.0 / max(self.scale, 1e-6), -1.0 if self.mirror else 1.0
        dx, dy = at[0] - anchor[0], at[1] - anchor[1]
        return (self.source[0] + k * flip * (math.cos(a) * dx - math.sin(a) * dy),
                self.source[1] + k * (math.sin(a) * dx + math.cos(a) * dy))

    def stroke_params(self, points: list[list[float]]) -> dict[str, Any] | None:
        """``paint.addStroke`` parameters; None for a clone stroke without a source."""
        out: dict[str, Any] = {"tool": self.tool, "points": points, "size": round(self.size, 3),
                               "hardness": self.hardness, "opacity": self.opacity, "flow": self.flow,
                               "range": "frame" if self.this_frame else "clip"}
        if self.tool != "clone":
            return out
        if self.source is None or not points:
            return None
        first = (points[0][0], points[0][1])
        if not self.aligned or self.anchor is None:
            self.anchor = first
        out.update({"source": list(self.source), "anchor": list(self.anchor), "scale": self.scale,
                    "rotation": self.rotation, "mirror": self.mirror, "frameOffset": self.frame_offset,
                    "includeStrokes": self.include_strokes})
        return out


class PaintTools:
    """The Paint effect's part of the Program monitor overlay."""

    def __init__(self, overlay: Any) -> None:
        self.overlay = overlay
        self.settings = PaintSettings()
        self.points: list[list[float]] = []
        self.path: list[QPointF] = []  # the same points on the view
        self.cursor: QPointF | None = None
        self.target: tuple[int, int] | None = None

    def geometry(self) -> dict[str, Any] | None:
        data = (self.overlay.data or {}).get("paint")
        if not isinstance(data, dict) or not self.overlay.enabled or self.overlay.pen is not None:
            return None
        to_screen: QTransform | None = self.overlay.to_view(data.get("toFrame"))
        clip, effect, size = data.get("clip"), data.get("effect"), data.get("size")
        if to_screen is None or not isinstance(clip, int) or not isinstance(effect, int):
            return None
        back, ok = to_screen.inverted()
        if not ok or not (isinstance(size, list) and len(size) == 2):
            return None
        target = (clip, effect)
        if target != self.target:  # a source point belongs to the picture it was picked on
            self.target = target
            self.settings.source = self.settings.anchor = None
        return {"clip": clip, "effect": effect, "size": size, "toScreen": to_screen, "toSource": back}

    @staticmethod
    def _source_point(g: dict[str, Any], at: QPointF) -> tuple[float, float]:
        p = g["toSource"].map(at)
        return (round(p.x(), 3), round(p.y(), 3))

    def _add_point(self, g: dict[str, Any], at: QPointF) -> None:
        if len(self.points) >= MAX_POINTS:
            return
        x, y = self._source_point(g, at)
        pressure = getattr(self.overlay.view, "pen_pressure", None)
        value = 1.0 if pressure is None else round(min(1.0, max(0.0, float(pressure))), 4)
        self.points.append([x, y, value])
        self.path.append(at)

    def press(self, e: QMouseEvent) -> bool:
        g = self.geometry()
        if g is None or e.button() != Qt.MouseButton.LeftButton:
            return False
        self.points, self.path = [], []
        self.cursor = e.position()
        if e.modifiers() & Qt.KeyboardModifier.ControlModifier and self.settings.tool == "clone":
            self.settings.pick_source(self._source_point(g, e.position()))
        elif self.settings.tool != "clone" or self.settings.source is not None:
            self._add_point(g, e.position())
        self.overlay.view.update()
        return True

    def move(self, e: QMouseEvent) -> bool:
        g = self.geometry()
        if g is None:
            return False
        self.cursor = e.position()
        self.overlay.view.setCursor(Qt.CursorShape.CrossCursor)
        if self.path and e.buttons() & Qt.MouseButton.LeftButton:
            d = e.position() - self.path[-1]
            if math.hypot(d.x(), d.y()) >= MIN_STEP:
                self._add_point(g, e.position())
        self.overlay.view.update()
        return True

    def release(self, _e: QMouseEvent) -> bool:
        g = self.geometry()
        points, self.points, self.path = self.points, [], []
        if g is None:
            return False
        if points:
            params = self.settings.stroke_params(points)
            if params is not None:
                self.overlay.send("paint.addStroke", {"clip": g["clip"], "effect": g["effect"], **params})
        self.overlay.view.update()
        return True

    def claims_key(self, e: QKeyEvent) -> bool:
        if self.geometry() is None:
            return False
        return e.key() in (Qt.Key.Key_BracketLeft, Qt.Key.Key_BracketRight) or (e.key() == Qt.Key.Key_Escape and bool(self.points))

    def key(self, e: QKeyEvent) -> bool:
        if not self.claims_key(e):
            return False
        if e.key() == Qt.Key.Key_Escape:
            self.points, self.path = [], []
        else:
            self.settings.resize(e.key() == Qt.Key.Key_BracketRight)
        self.overlay.view.update()
        return True

    def paint(self, p: QPainter) -> None:
        g = self.geometry()
        if g is None:
            return
        to_screen: QTransform = g["toScreen"]
        s = self.settings
        radius = s.size / 2
        unit = to_screen.map(QPointF(1, 0)) - to_screen.map(QPointF(0, 0))
        width = max(1.0, s.size * math.hypot(unit.x(), unit.y()))
        accent: QColor = theme.current().c("accent")
        if self.path:
            trail = QColor(accent)
            trail.setAlphaF(0.35)
            p.setPen(QPen(trail, width, Qt.PenStyle.SolidLine, Qt.PenCapStyle.RoundCap, Qt.PenJoinStyle.RoundJoin))
            line = QPainterPath(self.path[0])
            for q in self.path[1:] or self.path:
                line.lineTo(q)
            p.drawPath(line)
        source = None
        if s.tool == "clone" and s.source is not None:
            source = s.source
            if self.cursor is not None:
                at = self._source_point(g, self.cursor)
                source = s.source_under(at) or s.source
                self._paint_source(p, to_screen, source, at, radius)
            mark = to_screen.map(QPointF(*source))
            p.setPen(QPen(accent, 1.5))
            p.drawLine(mark - QPointF(8, 0), mark + QPointF(8, 0))
            p.drawLine(mark - QPointF(0, 8), mark + QPointF(0, 8))
        if self.cursor is not None:
            ring = QPainterPath()
            ring.addEllipse(g["toSource"].map(self.cursor), radius, radius)
            shape = to_screen.map(ring)
            p.setBrush(Qt.BrushStyle.NoBrush)
            for color, pen_width in ((QColor(0, 0, 0, 160), 3.0), (accent, 1.0)):
                p.setPen(QPen(color, pen_width))
                p.drawPath(shape)

    def _paint_source(self, p: QPainter, to_screen: QTransform, source: tuple[float, float],
                      at: tuple[float, float], radius: float) -> None:
        """The source's picture, half transparent, inside the brush ring (from the shown frame)."""
        image = getattr(self.overlay.view, "shown", None) or getattr(self.overlay.view, "image", None)
        if image is None or image.isNull() or self.path or self.settings.frame_offset:
            return
        s = self.settings
        here, there = to_screen.map(QPointF(*at)), to_screen.map(QPointF(*source))
        clip = QPainterPath()
        clip.addEllipse(QPointF(*at), radius, radius)
        p.save()
        p.setClipPath(to_screen.map(clip))
        p.setOpacity(0.5)
        p.translate(here)
        p.scale(s.scale, s.scale)
        p.rotate(s.rotation)
        p.scale(-1.0 if s.mirror else 1.0, 1.0)
        p.translate(-there)
        p.drawImage(self.overlay._picture_rect(), image)
        p.restore()
