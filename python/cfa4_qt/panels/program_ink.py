"""Drawing with the Ink tool on the Program monitor (CFA4-DIGITAL-DRAWING-001 D4/D5, Qt side).

A separate tool with its own brush (owner decision, 2026-01-02): it does not share the Paint effect's
tool (`program_paint.py`). One pen stroke (press, move, release) is sent on release as one
``graphics.addInkStroke`` command, so it is one undo step. The points are in the graphic canvas
(image pixels), mapped back through the selected graphic clip's Motion like the shape tools do. A pen's
pressure and tilt go with the points as reported (a capability the device does not report is left out,
not made up); a mouse draws without measured pressure; the eraser end of a pen erases. The tablet
events themselves are read by :mod:`cfa4_qt.tablet_input`.

``InkBrush`` is the tool state; it is not part of the project.
"""

from __future__ import annotations

import math
from dataclasses import dataclass, field
from typing import TYPE_CHECKING, Any

from PySide6.QtCore import QEvent, QPointF, Qt
from PySide6.QtGui import QColor, QMouseEvent, QPainter, QPainterPath, QPen, QTabletEvent, QTransform

from .. import theme
from ..design import content_panels as CP
from ..i18n import tr
from ..tablet_input import (
    PenTracker,
    TabletSample,
    is_synthetic_mouse,
    sample_from_mouse,
    sample_from_qt_tablet_event,
)
from ..timecode import TICKS_PER_SECOND

if TYPE_CHECKING:
    from collections.abc import Callable

    from .program_overlay import ProgramOverlay

MAX_POINTS = 20_000  # the engine's limit per stroke (crates/project/src/graphic_ink.rs)
MAX_WIDTH = 10_000.0


@dataclass
class InkBrush:
    """The Ink tool's brush, in graphic canvas pixels."""

    width: float = 8.0
    color: str = field(default_factory=lambda: QColor(CP.WHITE).name())
    opacity: float = 1.0
    # the pressure curve: effective pressure = pressure ** gamma (1 = as reported)
    gamma: float = 1.0


def stroke_params(brush: InkBrush, clip: Any, samples: list[TabletSample], to_canvas: QTransform, eraser: bool) -> dict[str, Any]:
    """The ``graphics.addInkStroke`` parameters of one finished stroke."""
    t0 = samples[0].t_ms
    points: list[dict[str, Any]] = []
    for s in samples[:MAX_POINTS]:
        p = to_canvas.map(QPointF(s.x, s.y))
        pt: dict[str, Any] = {"x": p.x(), "y": p.y()}
        if s.pressure is not None:
            pt["pressure"] = min(1.0, max(0.0, s.pressure)) ** max(0.05, brush.gamma)
        if s.tilt_x is not None and s.tilt_y is not None:
            pt["tilt"] = [s.tilt_x, s.tilt_y]
        points.append(pt)
    stroke = {
        "color": brush.color,
        "width": min(MAX_WIDTH, max(0.1, brush.width)),
        "opacity": min(1.0, max(0.0, brush.opacity)),
        "brush": "eraser" if eraser else "pen",
        "start": max(0, t0) * TICKS_PER_SECOND // 1000,
        "points": points,
    }
    out: dict[str, Any] = {"stroke": stroke}
    if clip is not None:
        out["clip"] = clip
    return out


# the brush preferences (Hardware & Devices > Drawing Tablets > Settings) and the engine's ranges
BRUSH_PREFS = ("tablets.pressureCurve", "tablets.defaultWidth", "tablets.defaultColor")
CURVE_RANGE = (0.25, 4.0)
WIDTH_RANGE = (0.5, 500.0)


def brush_from_prefs(values: dict[str, Any], base: InkBrush | None = None) -> InkBrush:
    """The brush the preferences describe; a missing, odd or out-of-range value keeps the default
    (the engine repairs a file it loads, this guards an older engine or a hand-made reply)."""
    out = InkBrush(**vars(base)) if base is not None else InkBrush()

    def number(key: str, lo_hi: tuple[float, float], fallback: float) -> float:
        v = values.get(key)
        if isinstance(v, bool) or not isinstance(v, (int, float)) or not math.isfinite(v):
            return fallback
        return min(lo_hi[1], max(lo_hi[0], float(v)))

    out.gamma = number("tablets.pressureCurve", CURVE_RANGE, out.gamma)
    out.width = number("tablets.defaultWidth", WIDTH_RANGE, out.width)
    c = QColor(str(values.get("tablets.defaultColor") or ""))
    if c.isValid():
        out.color = c.name()
    return out


class InkTool:
    """The ink mode of one :class:`ProgramOverlay`."""

    def __init__(self, overlay: ProgramOverlay) -> None:
        self.overlay = overlay
        self.brush = InkBrush()
        self.active = False
        self.hover: QPointF | None = None  # view coordinates
        self.tracker = PenTracker(MAX_POINTS)
        self._target: tuple[Any, QTransform] | None = None  # (clip, view -> canvas), fixed at the press
        self._eraser = False

    def load_prefs(self) -> None:
        """Reads the brush preferences; the next stroke uses them (CFA4-DIGITAL-DRAWING-001 D4b)."""
        engine = getattr(self.overlay, "engine", None)
        if engine is None or not getattr(engine, "running", False):
            return
        got: dict[str, Any] = {}

        def reply(key: str) -> Callable[[Any, Any], None]:
            def on(r: Any, _b: Any = None) -> None:
                got[key] = r
                if len(got) == len(BRUSH_PREFS):
                    self.brush = brush_from_prefs(got, self.brush)

            return on

        for key in BRUSH_PREFS:
            engine.execute("prefs.get", {"key": key}, on_reply=reply(key), on_error=lambda _m: None)

    def start(self) -> None:
        self.load_prefs()
        self.active = True
        self.tracker.cancel()
        self.overlay.view.setCursor(Qt.CursorShape.CrossCursor)

    def stop(self) -> None:
        if not self.active:
            return
        self.active = False
        self.hover = None
        self._target = None
        self.tracker.cancel()
        self.overlay.view.unsetCursor()
        self.overlay.view.update()

    # ----- input -----
    def _begin(self, sample: TabletSample | None, eraser: bool) -> None:
        target = self.overlay.graphics.canvas_target()
        if target is None or target[0] is None:
            self.overlay.paint_message.emit(tr("Select a graphic clip to draw on."))
            return
        inv, ok = target[1].inverted()
        if not ok:
            return
        if self.tracker.press(sample):
            self._target = (target[0], inv)
            self._eraser = eraser

    def press(self, e: QMouseEvent) -> bool:
        if e.button() != Qt.MouseButton.LeftButton:
            return False
        if is_synthetic_mouse(e.source()):
            return True  # the pen's own events draw
        if getattr(self.overlay.monitor, "playing", False):
            self.overlay.monitor.stop()
            return True
        self._begin(sample_from_mouse(e.position().x(), e.position().y(), e.timestamp()), False)
        return True

    def move(self, e: QMouseEvent) -> bool:
        self.hover = e.position()
        if self.tracker.active and not is_synthetic_mouse(e.source()):
            self.tracker.move(sample_from_mouse(e.position().x(), e.position().y(), e.timestamp()))
        self.overlay.view.update()
        return True

    def release(self, e: QMouseEvent) -> bool:
        if self.tracker.active and not is_synthetic_mouse(e.source()):
            self._finish(self.tracker.release(sample_from_mouse(e.position().x(), e.position().y(), e.timestamp())))
        return True

    def tablet(self, e: QTabletEvent) -> bool:
        """A pen event; True when the ink mode took it (so Qt makes no mouse event from it)."""
        if not self.active:
            return False
        sample = sample_from_qt_tablet_event(e)
        if sample is None:
            return False
        kind = e.type()
        self.hover = e.position()
        if kind == QEvent.Type.TabletPress:
            if getattr(self.overlay.monitor, "playing", False):
                self.overlay.monitor.stop()
                return True
            self._begin(sample, sample.eraser)
        elif kind == QEvent.Type.TabletMove:
            self.tracker.move(sample)
        elif kind == QEvent.Type.TabletRelease and self.tracker.active:
            self._finish(self.tracker.release(sample))
        self.overlay.view.update()
        return True

    def _finish(self, stroke: Any) -> None:
        target, self._target = self._target, None
        if stroke is None or target is None:
            return
        clip, to_canvas = target
        self.overlay.send("graphics.addInkStroke", stroke_params(self.brush, clip, stroke.points, to_canvas, self._eraser))

    def leave(self) -> None:
        if self.hover is not None:
            self.hover = None
            self.overlay.view.update()

    # ----- drawing -----
    def paint(self, p: QPainter) -> None:
        pts = self.tracker.points()
        color = QColor(self.brush.color)
        if not color.isValid():
            color = QColor(CP.WHITE)
        if pts:
            path = QPainterPath(QPointF(pts[0].x, pts[0].y))
            for s in pts[1:]:
                path.lineTo(s.x, s.y)
            shown = QColor(theme.current().c("accent")) if self._eraser else QColor(color)
            shown.setAlphaF(0.55 if self._eraser else max(0.2, self.brush.opacity))
            scale = self.overlay.graphics.canvas_target()
            k = 1.0 if scale is None else max(0.1, (abs(scale[1].m11()) + abs(scale[1].m22())) / 2)
            pen = QPen(shown, max(1.0, self.brush.width * k))
            pen.setCapStyle(Qt.PenCapStyle.RoundCap)
            pen.setJoinStyle(Qt.PenJoinStyle.RoundJoin)
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.setPen(pen)
            p.drawPath(path)
        if self.hover is not None and not pts:
            p.setBrush(Qt.BrushStyle.NoBrush)
            for c, w in ((QColor(CP.BLACK), 3.0), (QColor(CP.WHITE), 1.0)):
                p.setPen(QPen(c, w))
                p.drawEllipse(self.hover, 5.0, 5.0)
