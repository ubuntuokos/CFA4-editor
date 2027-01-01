"""Painting with the Paint effect on the Program monitor (CFA4-IMAGE-INTELLIGENCE-001 K2.4/2).

Effect Controls arms it for one clip's Paint effect. A drag draws one stroke, sent on release as
``paint.addStroke`` (one command, one undo step); the points are in the clip's source pixels, mapped
back through the clip's Motion (``clipToFrame`` of ``program.overlay``). Ctrl+click picks the clone
source. A pen's pressure goes with the points and its eraser end erases; a mouse draws with full
pressure. The brush outline follows the pointer and, for a clone on the current frame, a half
transparent copy of the source shows under it, so textures can be lined up.

``BrushSettings`` is the tool state the Effect Controls edit; it is not part of the project.
"""

from __future__ import annotations

import json
import math
from dataclasses import dataclass
from typing import TYPE_CHECKING, Any

from PySide6.QtCore import QEvent, QPointF, QRectF, Qt
from PySide6.QtGui import QColor, QKeyEvent, QMouseEvent, QPainter, QPainterPath, QPen, QTabletEvent, QTransform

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
    from .program_overlay import ProgramOverlay

# the engine's limits (crates/project/src/paint.rs)
MAX_SIZE = 2000.0
MAX_POINTS = 20_000
MAX_TAPER = 100_000.0
MAX_COPIES = 32
SYMMETRIES = ("none", "horizontal", "vertical", "radial")
# the engine's built-in brushes (crates/brush/src/presets.rs) with the settings each starts from
BRUSHES: dict[str, dict[str, float]] = {
    "pen": {"size": 10.0, "hardness": 0.95, "spacing": 0.1},
    "pencil": {"size": 6.0, "hardness": 0.45, "spacing": 0.17},
    "airbrush": {"size": 40.0, "hardness": 0.05, "spacing": 0.13},
    "wet": {"size": 30.0, "hardness": 0.25, "spacing": 0.17},
}
MAX_MYB_BYTES = 64 * 1024  # the engine's limit (crates/brush/src/lib.rs)


def load_myb(path: str) -> tuple[str, dict[str, float]]:
    """The text of a ``.myb`` brush file and the settings it starts from. Raises ``ValueError``
    for a file that is not one; the engine checks it again."""
    with open(path, "rb") as f:
        raw = f.read(MAX_MYB_BYTES + 1)
    if len(raw) > MAX_MYB_BYTES:
        raise ValueError("too large")
    text = raw.decode("utf-8")
    try:
        settings = json.loads(text)["settings"]

        def base(name: str, default: float) -> float:
            value = float(settings[name]["base_value"]) if name in settings else default
            if not math.isfinite(value):
                raise ValueError(name)
            return value

        start = {
            "size": min(max(2.0 * math.exp(min(base("radius_logarithmic", 2.0), 20.0)), 1.0), MAX_SIZE),
            "hardness": min(max(base("hardness", 0.8), 0.0), 1.0),
            "spacing": min(max(0.5 / max(base("dabs_per_actual_radius", 2.0), 0.05), 0.01), 10.0),
        }
    except (KeyError, TypeError, RecursionError) as error:
        raise ValueError(str(error)) from error
    return text, start


@dataclass
class BrushSettings:
    tool: str = "clone"  # "clone" | "erase" | "brush"
    brush: str = "pen"  # one of BRUSHES, or "file"
    myb: str = ""  # the loaded .myb text, for "file"
    myb_name: str = ""
    color: tuple[float, float, float] = (0.0, 0.0, 0.0)  # sRGB
    size: float = 40.0  # source pixels
    hardness: float = 0.5
    opacity: float = 1.0
    flow: float = 1.0
    spacing: float = 0.15
    pressure_size: bool = False
    pressure_opacity: bool = False
    aligned: bool = True
    include_strokes: bool = False
    scale: float = 1.0
    rotation: float = 0.0
    mirror: bool = False
    frame_offset: int = 0
    this_frame: bool = False  # the stroke shows on the current frame only
    preview: bool = True  # the source under the pointer
    pressure_curve: float = 1.0
    smoothing: float = 0.0
    taper_in: float = 0.0  # source pixels
    taper_out: float = 0.0
    symmetry: str = "none"  # one of SYMMETRIES
    copies: int = 6  # radial symmetry
    center_x: float = 50.0  # symmetry centre, percent of the picture
    center_y: float = 50.0


def clone_map(anchor: QPointF, source: QPointF, scale: float, rotation: float, mirror: bool) -> QTransform:
    """Destination → source in clip pixels, as the renderer's clone map (``cfa4-render`` ``paint.rs``):
    ``q = source + M (p − anchor)``, where ``M`` undoes the scale and the clockwise rotation and
    mirrors left to right."""
    k = 1.0 / min(max(scale, 0.01), 100.0)
    a = math.radians(rotation)
    cos, sin = math.cos(a), math.sin(a)
    flip = -1.0 if mirror else 1.0
    m11, m21, m12, m22 = k * flip * cos, k * flip * sin, -k * sin, k * cos
    dx = source.x() - (m11 * anchor.x() + m21 * anchor.y())
    dy = source.y() - (m12 * anchor.x() + m22 * anchor.y())
    return QTransform(m11, m12, m21, m22, dx, dy)


def symmetry_copies(symmetry: str, copies: int, center: QPointF) -> list[QTransform]:
    """The transforms of a symmetric stroke in clip pixels, the drawn one first, as the renderer's
    (``cfa4-render`` ``paint.rs``)."""
    out = [QTransform()]
    if symmetry in ("horizontal", "vertical"):
        turns = [QTransform().scale(-1.0, 1.0) if symmetry == "horizontal" else QTransform().scale(1.0, -1.0)]
    elif symmetry == "radial":
        n = min(max(copies, 2), MAX_COPIES)
        turns = [QTransform().rotate(360.0 * i / n) for i in range(1, n)]
    else:
        return out
    to_origin = QTransform.fromTranslate(-center.x(), -center.y())
    back = QTransform.fromTranslate(center.x(), center.y())
    return out + [to_origin * turn * back for turn in turns]


def stroke_params(brush: BrushSettings, clip: int, effect: int, points: list[list[float]], source: QPointF | None,
                  anchor: QPointF | None, tool: str | None = None, center: QPointF | None = None) -> dict[str, Any]:
    """``paint.addStroke``'s parameters. ``source`` and ``anchor`` are for a clone stroke only;
    without an ``anchor`` the engine takes the first point (the fixed, not aligned, source)."""
    tool = tool or brush.tool
    out: dict[str, Any] = {
        "clip": clip, "effect": effect, "tool": tool, "points": points, "size": brush.size,
        "hardness": brush.hardness, "opacity": brush.opacity, "flow": brush.flow, "spacing": brush.spacing,
        "pressureSize": brush.pressure_size, "pressureOpacity": brush.pressure_opacity,
        "range": "frame" if brush.this_frame else "clip",
        "pressureCurve": brush.pressure_curve, "smoothing": brush.smoothing,
        "taperIn": brush.taper_in, "taperOut": brush.taper_out,
    }
    if brush.symmetry != "none" and center is not None:
        out.update(symmetry=brush.symmetry, center=[center.x(), center.y()])
        if brush.symmetry == "radial":
            out["copies"] = brush.copies
    if tool == "brush":
        out["color"] = list(brush.color)
        if brush.brush == "file" and brush.myb:
            out["myb"] = brush.myb
        else:
            out["brush"] = brush.brush if brush.brush in BRUSHES else "pen"
    if tool == "clone" and source is not None:
        out["source"] = [source.x(), source.y()]
        if anchor is not None:
            out["anchor"] = [anchor.x(), anchor.y()]
        out.update(scale=brush.scale, rotation=brush.rotation, mirror=brush.mirror, includeStrokes=brush.include_strokes)
        if brush.frame_offset:
            out["frameOffset"] = brush.frame_offset
    return out


class PaintTool:
    """The paint mode of one :class:`ProgramOverlay`."""

    def __init__(self, overlay: ProgramOverlay) -> None:
        self.overlay = overlay
        self.settings = BrushSettings()
        self.target: tuple[int, int] | None = None  # (clip, effect index)
        self.source: QPointF | None = None  # clip pixels
        self.anchor: QPointF | None = None  # aligned: the destination that reads `source`
        self.hover: QPointF | None = None  # view coordinates
        self.tracker = PenTracker(MAX_POINTS)
        self._to_clip: QTransform | None = None  # view → clip, fixed at the press of a stroke
        self._stroke_tool = "clone"
        self._straight = False  # Shift at the press: the stroke is a straight line

    # ----- state -----
    @property
    def active(self) -> bool:
        return self.target is not None

    def start(self, clip: int, effect: int) -> None:
        if self.target != (clip, effect):
            self.source = self.anchor = None
        self.target = (clip, effect)
        self.tracker.cancel()
        self.overlay.view.setCursor(Qt.CursorShape.CrossCursor)

    def stop(self) -> None:
        if self.target is None:
            return
        self.target = None
        self.hover = None
        self.tracker.cancel()
        self.overlay.view.unsetCursor()
        self.overlay.view.update()
        self.overlay.paint_finished.emit()

    def set_source(self, at: QPointF) -> None:
        self.source, self.anchor = QPointF(at), None
        self.overlay.paint_source_changed.emit()
        self.overlay.view.update()

    # ----- geometry -----
    def _visible(self) -> bool:
        """The armed clip is under the playhead, so what is on screen is its picture."""
        if self.target is None:
            return False
        clips = (self.overlay.data or {}).get("clips") or []
        return any(isinstance(c, dict) and c.get("clip") == self.target[0] for c in clips)

    def clip_to_view(self) -> QTransform | None:
        if not self._visible():
            return None
        t = self.overlay.to_view((self.overlay.data or {}).get("clipToFrame"))
        return t if t is not None and t.isInvertible() else None

    def view_to_clip(self) -> QTransform | None:
        t = self.clip_to_view()
        if t is None:
            return None
        inv, ok = t.inverted()
        return inv if ok else None

    def picture_size(self) -> tuple[float, float] | None:
        """The clip's source size: its picture's bottom right corner back in clip pixels."""
        if self.target is None:
            return None
        data = self.overlay.data or {}
        for c in data.get("clips") or []:
            if not (isinstance(c, dict) and c.get("clip") == self.target[0]):
                continue
            quad = c.get("quad")
            to_view, frame = self.view_to_clip(), self.overlay.frame_to_view()
            if isinstance(quad, list) and len(quad) == 4 and to_view is not None and frame is not None:
                try:
                    far = to_view.map(frame.map(QPointF(float(quad[2][0]), float(quad[2][1]))))
                except (TypeError, ValueError, IndexError):
                    return None
                return far.x(), far.y()
        return None

    def symmetry_center(self) -> QPointF | None:
        """The symmetry centre in clip pixels (None without symmetry or a picture)."""
        s = self.settings
        size = self.picture_size()
        if s.symmetry == "none" or size is None:
            return None
        return QPointF(size[0] * s.center_x / 100.0, size[1] * s.center_y / 100.0)

    def _map_at(self, dest: QPointF) -> QTransform | None:
        """The clone map as it stands for a stroke starting at ``dest`` (clip pixels)."""
        if self.source is None:
            return None
        s = self.settings
        anchor = self.anchor if s.aligned and self.anchor is not None else dest
        return clone_map(anchor, self.source, s.scale, s.rotation, s.mirror)

    def source_outside(self) -> bool:
        """The source under the pointer falls outside the picture, so nothing would be painted."""
        to_clip, size = self.view_to_clip(), self.picture_size()
        if to_clip is None or size is None or self.hover is None or self.settings.tool != "clone":
            return False
        at = to_clip.map(self.hover)
        m = self._map_at(at)
        if m is None:
            return False
        q = m.map(at)
        return not (0.0 <= q.x() <= size[0] and 0.0 <= q.y() <= size[1])

    def radius_on_screen(self) -> float:
        """Half the brush size on the view (the mean of the two axes of the clip's Motion)."""
        t = self.clip_to_view()
        if t is None:
            return 0.0
        sx = math.hypot(t.m11(), t.m12())
        sy = math.hypot(t.m21(), t.m22())
        return self.settings.size / 2 * (sx + sy) / 2

    # ----- input -----
    def press(self, e: QMouseEvent) -> bool:
        if e.button() != Qt.MouseButton.LeftButton:
            return False
        synthetic = is_synthetic_mouse(e.source())
        if synthetic:
            return True  # the pen's own events draw
        if getattr(self.overlay.monitor, "playing", False):
            self.overlay.monitor.stop()
            return True
        at = e.position()
        to_clip = self.view_to_clip()
        if to_clip is None:
            return True
        if e.modifiers() & Qt.KeyboardModifier.ControlModifier:
            self.set_source(to_clip.map(at))
            return True
        self._begin(sample_from_mouse(at.x(), at.y(), e.timestamp()), self.settings.tool, to_clip,
                    bool(e.modifiers() & Qt.KeyboardModifier.ShiftModifier))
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
        """A pen event; True when the paint mode took it (so Qt makes no mouse event from it)."""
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
            to_clip = self.view_to_clip()
            if to_clip is not None:
                if e.modifiers() & Qt.KeyboardModifier.ControlModifier:
                    self.set_source(to_clip.map(e.position()))
                else:
                    self._begin(sample, "erase" if sample.eraser else self.settings.tool, to_clip,
                                bool(e.modifiers() & Qt.KeyboardModifier.ShiftModifier))
        elif kind == QEvent.Type.TabletMove:
            self.tracker.move(sample)
        elif kind == QEvent.Type.TabletRelease and self.tracker.active:
            self._finish(self.tracker.release(sample))
        self.overlay.view.update()
        return True

    def _begin(self, sample: TabletSample | None, tool: str, to_clip: QTransform, straight: bool = False) -> None:
        if tool == "clone" and self.source is None:
            self.overlay.paint_message.emit(tr("Ctrl+click on the picture to set the clone source."))
            return
        if self.tracker.press(sample):
            self._stroke_tool = tool
            self._to_clip = to_clip
            self._straight = straight

    def _finish(self, stroke: Any) -> None:
        to_clip, self._to_clip = self._to_clip, None
        if stroke is None or to_clip is None or self.target is None:
            return
        t0 = stroke.points[0].t_ms
        pts: list[list[float]] = []
        samples = stroke.points
        if self._straight and len(samples) > 2:
            samples = [samples[0], samples[-1]]
        for s in samples:
            p = to_clip.map(QPointF(s.x, s.y))
            ticks = max(0, s.t_ms - t0) * TICKS_PER_SECOND // 1000
            pts.append([p.x(), p.y(), 1.0 if s.pressure is None else s.pressure, ticks])
        anchor = None
        if self._stroke_tool == "clone" and self.settings.aligned:
            if self.anchor is None:
                self.anchor = QPointF(pts[0][0], pts[0][1])
            anchor = self.anchor
        clip, effect = self.target
        self.overlay.send("paint.addStroke",
                          stroke_params(self.settings, clip, effect, pts, self.source, anchor, self._stroke_tool,
                                        self.symmetry_center()))

    def leave(self) -> None:
        if self.hover is not None:
            self.hover = None
            self.overlay.view.update()

    def claims_key(self, e: QKeyEvent) -> bool:
        return self.active and e.key() == Qt.Key.Key_Escape

    def key(self, e: QKeyEvent) -> bool:
        if not self.active or e.key() != Qt.Key.Key_Escape:
            return False
        if self.tracker.active:
            self.tracker.cancel()
            self._to_clip = None
            self.overlay.view.update()
        else:
            self.stop()
        return True

    # ----- drawing -----
    def paint(self, p: QPainter) -> None:
        t = self.clip_to_view()
        if t is None:
            return
        accent = theme.current().c("accent")
        r = self.radius_on_screen()
        self._paint_axes(p, t, accent)
        if self.tracker.active:
            self._paint_stroke(p, accent, r)
        hover = self.hover
        if self.source is not None:
            at = t.map(self.source)
            p.setPen(QPen(accent, 1.0))
            p.drawLine(at + QPointF(-6, 0), at + QPointF(6, 0))
            p.drawLine(at + QPointF(0, -6), at + QPointF(0, 6))
        if hover is None or r <= 0:
            return
        if not self.tracker.active:
            self._paint_preview(p, t, hover, r)
        p.setBrush(Qt.BrushStyle.NoBrush)
        for color, width in ((QColor(CP.BLACK), 3.0), (QColor(CP.WHITE), 1.0)):
            p.setPen(QPen(color, width))
            p.drawEllipse(hover, r, r)
        if self.source_outside():
            p.setPen(theme.current().c("hot_text"))
            p.drawText(hover + QPointF(r + 6, 0), tr("The source is outside the picture: nothing is painted here."))

    def _paint_stroke(self, p: QPainter, accent: QColor, r: float) -> None:
        pts = self.tracker.points()
        if not pts:
            return
        if self._straight and len(pts) > 2:
            pts = [pts[0], pts[-1]]
        path = QPainterPath(QPointF(pts[0].x, pts[0].y))
        for s in pts[1:]:
            path.lineTo(s.x, s.y)
        dim = QColor.fromRgbF(*self.settings.color) if self._stroke_tool == "brush" else QColor(accent)
        dim.setAlphaF(0.45)
        pen = QPen(dim, max(1.0, 2 * r))
        pen.setCapStyle(Qt.PenCapStyle.RoundCap)
        pen.setJoinStyle(Qt.PenJoinStyle.RoundJoin)
        p.setPen(pen)
        p.setBrush(Qt.BrushStyle.NoBrush)
        for view in self._views_of_copies():
            if len(pts) == 1:
                p.drawPoint(view.map(QPointF(pts[0].x, pts[0].y)))
            else:
                p.drawPath(view.map(path))

    def _views_of_copies(self) -> list[QTransform]:
        """View → view transforms of the stroke and its symmetric copies."""
        center, t = self.symmetry_center(), self.clip_to_view()
        if center is None or t is None:
            return [QTransform()]
        inv, ok = t.inverted()
        if not ok:
            return [QTransform()]
        return [inv * copy * t for copy in symmetry_copies(self.settings.symmetry, self.settings.copies, center)]

    def _paint_axes(self, p: QPainter, t: QTransform, accent: QColor) -> None:
        """The mirror axis, or the spokes of a radial symmetry, over the picture."""
        center, size = self.symmetry_center(), self.picture_size()
        if center is None or size is None:
            return
        s, reach = self.settings, math.hypot(*size)
        if s.symmetry == "horizontal":
            ends = [(QPointF(center.x(), 0.0), QPointF(center.x(), size[1]))]
        elif s.symmetry == "vertical":
            ends = [(QPointF(0.0, center.y()), QPointF(size[0], center.y()))]
        else:
            spoke = QPointF(center.x(), center.y() - reach / 4)
            ends = [(center, copy.map(spoke)) for copy in symmetry_copies("radial", s.copies, center)]
        p.setPen(QPen(accent, 1.0, Qt.PenStyle.DashLine))
        for a, b in ends:
            p.drawLine(t.map(a), t.map(b))

    def _paint_preview(self, p: QPainter, t: QTransform, hover: QPointF, r: float) -> None:
        """The source under the pointer: the picture on screen moved by the inverse clone map.
        A source on another frame is not shown (that frame is not on screen)."""
        s = self.settings
        if not s.preview or s.tool != "clone" or s.frame_offset or self.source is None:
            return
        image = getattr(self.overlay.view, "shown", None)
        if image is None or image.isNull():
            return
        inv, ok = t.inverted()
        if not ok:
            return
        m = self._map_at(inv.map(hover))
        if m is None:
            return
        back, ok = m.inverted()
        if not ok:
            return
        p.save()
        clip = QPainterPath()
        clip.addEllipse(hover, r, r)
        p.setClipPath(clip)
        p.setTransform(inv * back * t, True)  # view → clip, source → destination, clip → view
        p.setOpacity(0.5)
        p.drawImage(self.overlay._picture_rect(), image, QRectF(image.rect()))
        p.restore()
