"""Drawing with a pen or the mouse on the Program monitor (CFA4-DIGITAL-DRAWING-001 D4).

Essential Graphics arms it. A drag draws one stroke, shown as a temporary line and sent on release
as ``graphics.ink.addStroke`` (one command, one undo step) in graphic canvas pixels
(``canvasTarget.toFrame`` of ``program.overlay``); the engine's renderer draws the finished stroke,
the same for the preview and the export. A mouse has no pressure and draws at full width.

``InkSettings`` is the tool state; the pressure curve and the width at no pressure come from the
Drawing Tablets preferences (``tablets.*``).
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any

from PySide6.QtCore import QEvent, QObject, QPointF, Qt, Signal
from PySide6.QtGui import QColor, QKeyEvent, QMouseEvent, QPainter, QPainterPath, QPen, QTabletEvent, QTransform

from ..design.content_panels import INK_DEFAULT
from ..tablet_input import (
    PenTracker,
    TabletSample,
    is_synthetic_mouse,
    sample_from_mouse,
    sample_from_qt_tablet_event,
)

if TYPE_CHECKING:
    from .program_overlay import ProgramOverlay

# the engine's limits (crates/project/src/ink.rs)
MAX_WIDTH = 2000.0
MAX_POINTS = 20_000


@dataclass
class InkSettings:
    color: str = INK_DEFAULT
    width: float = 8.0  # canvas pixels at full pressure
    opacity: float = 1.0
    pressure_width: bool = True
    pressure_opacity: bool = False
    # Drawing Tablets preferences
    pressure_curve: float = 1.0
    min_width: float = 0.2


def curved(pressure: float, curve: float) -> float:
    """The brush's pressure for the pen's ``pressure`` (both 0 … 1)."""
    if not math.isfinite(pressure):
        return 1.0
    if not (math.isfinite(curve) and curve > 0.0):
        curve = 1.0
    return float(min(max(pressure, 0.0), 1.0) ** min(max(curve, 0.25), 4.0))


def stroke_params(s: InkSettings, clip: int | None, points: list[list[float]]) -> dict[str, Any]:
    """``graphics.ink.addStroke``'s parameters."""
    out: dict[str, Any] = {
        "points": points, "color": s.color, "width": min(max(s.width, 0.5), MAX_WIDTH), "opacity": s.opacity,
        "pressureWidth": s.pressure_width, "pressureOpacity": s.pressure_opacity, "minWidth": s.min_width,
    }
    if clip is not None:
        out["clip"] = clip
    return out


class InkTool(QObject):
    """The drawing mode of one :class:`ProgramOverlay`."""

    armed = Signal(bool)

    def __init__(self, overlay: ProgramOverlay) -> None:
        super().__init__()
        self.overlay = overlay
        self.settings = InkSettings()
        self.active = False
        self.tracker = PenTracker(MAX_POINTS)
        # fixed at the press of a stroke: view -> canvas, the clip, the line width on screen
        self._press: tuple[QTransform, int | None, float] | None = None

    # ----- state -----
    def start(self) -> None:
        if self.active:
            return
        self.overlay.stop_pen()
        self.overlay.brush.stop()
        self.overlay.drag = None
        self.active = True
        self.tracker.cancel()
        self.overlay.view.setCursor(Qt.CursorShape.CrossCursor)
        self._load_preferences()
        self.armed.emit(True)
        self.overlay.view.update()

    def stop(self) -> None:
        if not self.active:
            return
        self.active = False
        self.tracker.cancel()
        self._press = None
        self.overlay.view.unsetCursor()
        self.overlay.view.update()
        self.armed.emit(False)

    def _load_preferences(self) -> None:
        engine = self.overlay.engine
        if engine is None:
            return

        def number(key: str, apply: Any) -> None:
            def got(r: Any, _b: Any = None) -> None:
                if isinstance(r, int | float) and not isinstance(r, bool) and math.isfinite(r):
                    apply(float(r))

            engine.execute("prefs.get", {"key": key}, on_reply=got, on_error=lambda _m: None)

        number("tablets.pressureCurve", lambda v: setattr(self.settings, "pressure_curve", v))
        number("tablets.minWidth", lambda v: setattr(self.settings, "min_width", min(max(v, 0.0), 100.0) / 100.0))

    # ----- geometry -----
    def canvas_to_view(self) -> tuple[QTransform, int | None] | None:
        target = ((self.overlay.data or {}).get("graphics") or {}).get("canvasTarget")
        if not isinstance(target, dict):
            return None
        t = self.overlay.to_view(target.get("toFrame"))
        if t is None or not t.isInvertible():
            return None
        clip = target.get("clip")
        return t, clip if isinstance(clip, int) else None

    # ----- input -----
    def press(self, e: QMouseEvent) -> bool:
        if e.button() != Qt.MouseButton.LeftButton:
            return False
        if not is_synthetic_mouse(e.source()):  # else the pen's own events draw
            self._begin(sample_from_mouse(e.position().x(), e.position().y(), e.timestamp()))
        return True

    def move(self, e: QMouseEvent) -> bool:
        if self.tracker.active and not is_synthetic_mouse(e.source()):
            self.tracker.move(sample_from_mouse(e.position().x(), e.position().y(), e.timestamp()))
            self.overlay.view.update()
        return True

    def release(self, e: QMouseEvent) -> bool:
        if self.tracker.active and not is_synthetic_mouse(e.source()):
            self._finish(self.tracker.release(sample_from_mouse(e.position().x(), e.position().y(), e.timestamp())))
        return True

    def tablet(self, e: QTabletEvent) -> bool:
        """A pen event; True when the drawing mode took it (so Qt makes no mouse event from it)."""
        if not self.active:
            return False
        sample = sample_from_qt_tablet_event(e)
        if sample is None:
            return False
        kind = e.type()
        if kind == QEvent.Type.TabletPress:
            if not sample.eraser:  # there is no eraser yet: the eraser end draws nothing
                self._begin(sample)
        elif kind == QEvent.Type.TabletMove:
            self.tracker.move(sample)
        elif kind == QEvent.Type.TabletRelease and self.tracker.active:
            self._finish(self.tracker.release(sample))
        self.overlay.view.update()
        return True

    def _begin(self, sample: TabletSample | None) -> None:
        if getattr(self.overlay.monitor, "playing", False):
            self.overlay.monitor.stop()
            return
        at = self.canvas_to_view()
        if at is None:
            return
        t, clip = at
        inv, ok = t.inverted()
        if ok and self.tracker.press(sample):
            scale = math.sqrt(abs(t.determinant()))
            self._press = inv, clip, self.settings.width * scale

    def _finish(self, stroke: Any) -> None:
        press, self._press = self._press, None
        if stroke is None or press is None:
            return
        to_canvas, clip, _width = press
        points: list[list[float]] = []
        for s in stroke.points:
            p = to_canvas.map(QPointF(s.x, s.y))
            point = [p.x(), p.y()]
            if s.pressure is not None:
                point.append(curved(s.pressure, self.settings.pressure_curve))
            points.append(point)
        self.overlay.send("graphics.ink.addStroke", stroke_params(self.settings, clip, points))

    def claims_key(self, e: QKeyEvent) -> bool:
        return self.active and e.key() == Qt.Key.Key_Escape

    def key(self, e: QKeyEvent) -> bool:
        if not self.claims_key(e):
            return False
        if self.tracker.active:
            self.tracker.cancel()
            self._press = None
            self.overlay.view.update()
        else:
            self.stop()
        return True

    # ----- drawing -----
    def paint(self, p: QPainter) -> None:
        """The stroke under the pen until the engine draws it."""
        pts = self.tracker.points() if self.tracker.active else []
        if not pts or self._press is None:
            return
        color = QColor(self.settings.color)
        color.setAlphaF(min(max(self.settings.opacity, 0.0), 1.0) * 0.7)
        pen = QPen(color, max(1.0, self._press[2]))
        pen.setCapStyle(Qt.PenCapStyle.RoundCap)
        pen.setJoinStyle(Qt.PenJoinStyle.RoundJoin)
        p.setPen(pen)
        p.setBrush(Qt.BrushStyle.NoBrush)
        if len(pts) == 1:
            p.drawPoint(QPointF(pts[0].x, pts[0].y))
            return
        path = QPainterPath(QPointF(pts[0].x, pts[0].y))
        for s in pts[1:]:
            path.lineTo(s.x, s.y)
        p.drawPath(path)
