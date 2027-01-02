"""On-monitor editing on the Program monitor, as egui's: the transform box of the selected Motion
or Transform effect, the selected mask's handles, and the mask pen.

What is drawn comes from the engine's ``program.overlay`` query (sequence frame pixels, clip pixels
and the matrices between them); this module only maps the frame onto the shown picture and sends
the edits back as ordinary commands:

* Transform box (Motion or Transform selected in Effect Controls, on a selected clip under the
  playhead): drag inside it for Position, a handle for Scale about the anchor point (with Uniform
  Scale off a side handle changes only the width, a top or bottom one only the height), just
  outside it for Rotation, the anchor point for Anchor Point (the picture stays where it is). One
  drag is one undo step (``effects.setParam`` with a ``merge`` key). A click beside the box lets go
  of it; double-clicking a clip's picture selects its Motion.
* Crop (selected in Effect Controls, its clip selected and under the playhead): the kept part of
  the picture is framed with eight handles and the cropped part is dimmed; drag a handle to move
  an edge or two (Shift keeps the shape of the rectangle, Alt works from its centre) or drag
  inside it to move the rectangle. One drag is one undo step (``effects.setParam`` on Left, Top,
  Right and Bottom with a ``merge`` key).
* Mask (selected in Effect Controls, its clip, or its transition, selected and under the playhead): drag inside it to
  move it, a vertex or a Bezier handle to reshape it (Alt breaks the handles), the top handle for
  Feather, the bottom one for Expansion, the corner handle to round its sharp corners; Alt-click a
  vertex: smooth / corner, Ctrl-click a vertex: delete it, Ctrl-click an edge: add one there; Shift
  keeps a drag to 45°; Esc lets go of the mask.
* Pen (Effect Controls' "Free draw bezier"): click to place points, drag for curves (Shift: 45°),
  click the first point or press Enter to close the mask; Backspace / Delete / Ctrl+Z take back the
  last point, Esc cancels.

Automation: ``overlay.hit(name)`` locates ``transform.box|anchor|handle.<n>|rotate.<n>``,
``crop.box|handle.<n>``, ``mask.body|vertex.<i>|in.<i>|out.<i>|feather|expansion|roundness`` in the
view's coordinates.
"""

from __future__ import annotations

import math
from collections.abc import Callable
from typing import Any, Protocol, cast

from PySide6.QtCore import QObject, QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QColor, QKeyEvent, QMouseEvent, QPainter, QPainterPath, QPen, QPolygonF, QTransform
from PySide6.QtWidgets import QWidget

from .. import theme
from ..i18n import N_, tr
from .guides import SNAP_COLOR, snap_move
from .program_graphics import DRAW_TOOLS, GraphicsTools
from .program_ink import InkTool
from .program_paint import PaintTool
from ..design import content_panels as CP

MASK_COLOR = QColor(CP.MASK_BLUE)
# how close (points) the pointer must be to a handle or the anchor point to grab it
GRAB = 8.0
ANCHOR_GRAB = 11.0
ANCHOR_RADIUS = 7.0
CORNER = 5.0
EDGE = 4.0
ROTATE_REACH = 24.0
REACH_INSET = 12.0 + CORNER
TRANSFORM_MERGE = "programTransform"
CROP_MERGE = "programCrop"
# the smallest part of the picture a crop keeps, per axis (percent of its size)
MIN_CROP = 1.0
# a review note's text beside its spot: at most this wide (points), one line
SPOT_LABEL_WIDTH = 280.0
SPOT_ARMED_HINT = N_("Click or drag on the picture. Esc cancels.")
SPOT_OUTSIDE = N_("Click inside the picture.")
SPOT_NOT_READY = N_("The monitor is not ready yet. Try again.")
SPOT_STOPPED = N_("Playback stopped. Click the spot again.")


def finite(v: Any, fallback: float = 0.0) -> float:
    try:
        f = float(v)
    except (TypeError, ValueError):
        return fallback
    return f if math.isfinite(f) else fallback


class _PictureView(Protocol):
    """The monitor view the overlay draws on (``FrameView``, the trim and multicam monitors)."""

    def picture_rect(self) -> QRectF: ...


def point(v: Any) -> QPointF | None:
    if isinstance(v, list) and len(v) == 2 and all(isinstance(x, int | float) and not isinstance(x, bool) for x in v):
        x, y = float(v[0]), float(v[1])
        if math.isfinite(x) and math.isfinite(y):
            return QPointF(x, y)
    return None


def _as_point(v: QPointF | None) -> QPointF | None:
    """``v`` itself, typed: the geometry dicts hold their points as ``Any``."""
    return v


def points(v: Any) -> list[QPointF]:
    return [p for p in (point(x) for x in v) if p is not None] if isinstance(v, list) else []


def transform(v: Any) -> QTransform | None:
    """An engine ``[a, b, c, d, e, f]`` affine (x' = a x + c y + e, y' = b x + d y + f)."""
    if not (isinstance(v, list) and len(v) == 6):
        return None
    vals = [finite(x, math.nan) for x in v]
    if not all(math.isfinite(x) for x in vals):
        return None
    t = QTransform(vals[0], vals[1], vals[2], vals[3], vals[4], vals[5])
    return t if t.isInvertible() else None


def linear(t: QTransform) -> QTransform:
    return QTransform(t.m11(), t.m12(), t.m21(), t.m22(), 0.0, 0.0)


def unscale(t: QTransform, d: QPointF) -> QPointF:
    """A screen delta in the space ``t`` maps to the screen (its linear part only)."""
    inv, ok = linear(t).inverted()
    return inv.map(d) if ok else QPointF()


def length(p: QPointF) -> float:
    return math.hypot(p.x(), p.y())


def normalized(p: QPointF) -> QPointF:
    n = length(p)
    return QPointF(p.x() / n, p.y() / n) if n > 1e-9 else QPointF()


def dot(a: QPointF, b: QPointF) -> float:
    return a.x() * b.x() + a.y() * b.y()


def seg_dist(p: QPointF, a: QPointF, b: QPointF) -> float:
    ab = b - a
    l2 = dot(ab, ab)
    t = max(0.0, min(1.0, dot(p - a, ab) / l2)) if l2 > 0 else 0.0
    return length(p - (a + ab * t))


def inside(poly: list[QPointF], p: QPointF) -> bool:
    return len(poly) >= 3 and QPolygonF(poly).containsPoint(p, Qt.FillRule.WindingFill)


def constrain_45(origin: QPointF, to: QPointF) -> QPointF:
    """``to`` moved onto the nearest 45° ray from ``origin``, keeping its distance along it."""
    v = to - origin
    if length(v) == 0:
        return to
    step = math.pi / 4
    a = round(math.atan2(v.y(), v.x()) / step) * step
    d = QPointF(math.cos(a), math.sin(a))
    return origin + d * dot(v, d)


def handle_points(quad: list[QPointF]) -> list[QPointF]:
    """The eight handles of a box: corners TL, TR, BR, BL, then the middles of the top, right,
    bottom and left edges."""
    tl, tr, br, bl = quad
    return [tl, tr, br, bl, (tl + tr) / 2, (tr + br) / 2, (br + bl) / 2, (bl + tl) / 2]


def _crop_axis(lo: float, hi: float, size: float, move_lo: bool, move_hi: bool, d: float, centered: bool,
               min_len: float) -> tuple[float, float]:
    """One axis of a crop drag: the edges after the pointer moved ``d`` (clip pixels), kept inside
    ``0..size`` and at least ``min_len`` apart. ``centered``: the opposite edge mirrors the move."""
    if not (move_lo or move_hi):
        return lo, hi
    if centered:
        grow = d if move_hi else -d
        grow = max(-(hi - lo - min_len) / 2, min(grow, min(lo, size - hi)))
        return lo - grow, hi + grow
    if move_lo:
        return max(0.0, min(lo + d, hi - min_len)), hi
    return lo, min(size, max(hi + d, lo + min_len))


def crop_edges(grab: Any, start: tuple[float, float, float, float], size: tuple[float, float],
               cur: tuple[float, float], press: tuple[float, float], lock: bool = False,
               centered: bool = False) -> tuple[float, float, float, float]:
    """The crop rectangle ``(x0, y0, x1, y1)`` (clip pixels) after dragging ``grab`` (a handle 0-7:
    corners TL, TR, BR, BL, then the middles of the top, right, bottom and left edges; or
    ``"move"``) from ``press`` to ``cur``, starting from ``start`` in a picture of ``size``.
    ``lock`` keeps the rectangle's shape, ``centered`` resizes it about its centre."""
    x0, y0, x1, y1 = start
    width, height = size
    dx, dy = cur[0] - press[0], cur[1] - press[1]
    w, h = x1 - x0, y1 - y0
    if grab == "move":
        nx0 = max(0.0, min(x0 + dx, width - w))
        ny0 = max(0.0, min(y0 + dy, height - h))
        return nx0, ny0, nx0 + w, ny0 + h
    move_l, move_r = grab in (0, 3, 7), grab in (1, 2, 5)
    move_t, move_b = grab in (0, 1, 4), grab in (2, 3, 6)
    min_w, min_h = width * MIN_CROP / 100, height * MIN_CROP / 100
    ux0, ux1 = _crop_axis(x0, x1, width, move_l, move_r, dx, centered, min_w)
    uy0, uy1 = _crop_axis(y0, y1, height, move_t, move_b, dy, centered, min_h)
    if not lock or w <= 0 or h <= 0:
        return ux0, uy0, ux1, uy1
    cx, cy = (x0 + x1) / 2, (y0 + y1) / 2
    move_x, move_y = move_l or move_r, move_t or move_b
    f = max((ux1 - ux0) / w if move_x else 0.0, (uy1 - uy0) / h if move_y else 0.0)
    # the largest rectangle of this shape that still fits from the fixed edge (or the centre)
    if centered or not move_x:
        max_w = 2 * min(cx, width - cx)
    else:
        max_w = x1 if move_l else width - x0
    if centered or not move_y:
        max_h = 2 * min(cy, height - cy)
    else:
        max_h = y1 if move_t else height - y0
    f = min(min(max_w / w, max_h / h), max(max(min_w / w, min_h / h), f))
    w2, h2 = w * f, h * f
    if centered or not move_x:
        nx0, nx1 = cx - w2 / 2, cx + w2 / 2
    elif move_l:
        nx0, nx1 = x1 - w2, x1
    else:
        nx0, nx1 = x0, x0 + w2
    if centered or not move_y:
        ny0, ny1 = cy - h2 / 2, cy + h2 / 2
    elif move_t:
        ny0, ny1 = y1 - h2, y1
    else:
        ny0, ny1 = y0, y0 + h2
    return nx0, ny0, nx1, ny1


def crop_percents(rect: tuple[float, float, float, float], size: tuple[float, float]) -> dict[str, float]:
    """Crop's Left, Top, Right and Bottom (percent of the picture) for the rectangle ``rect``."""
    x0, y0, x1, y1 = rect
    width, height = size
    values = {"left": x0 / width * 100, "top": y0 / height * 100,
              "right": (width - x1) / width * 100, "bottom": (height - y1) / height * 100}
    return {k: round(max(0.0, min(100.0, v)), 4) for k, v in values.items()}


def handle_cursor(quad: list[QPointF], n: int) -> Qt.CursorShape:
    """The resize cursor for handle ``n`` of the box ``quad``."""
    mid = (quad[0] + quad[2]) / 2
    v = handle_points(quad)[n] - mid
    deg = math.degrees(math.atan2(v.y(), v.x())) % 180
    if not 22.5 <= deg < 157.5:
        return Qt.CursorShape.SizeHorCursor
    if deg < 67.5:
        return Qt.CursorShape.SizeFDiagCursor
    if deg < 112.5:
        return Qt.CursorShape.SizeVerCursor
    return Qt.CursorShape.SizeBDiagCursor


def cubic(p0: QPointF, c1: QPointF, c2: QPointF, p3: QPointF, t: float) -> QPointF:
    u = 1 - t
    return p0 * (u * u * u) + c1 * (3 * u * u * t) + c2 * (3 * u * t * t) + p3 * (t * t * t)


class ProgramOverlay(QObject):
    """The overlay of one Program FrameView. ``send(command, params)`` runs an engine command
    (and refreshes the window), ``engine`` answers ``program.overlay``."""

    pen_finished = Signal()
    eyedropper_done = Signal()  # the armed eyedropper picked (or was let go with Esc)
    text_selection_changed = Signal()  # the Type tool's caret or selected characters moved
    spot_picked = Signal(dict)  # a review note's place: {"point" | "rect", "start"}
    spot_cancelled = Signal()  # picking was let go with Esc
    spot_refused = Signal(str)  # why a press did not give a spot
    paint_finished = Signal()  # the paint mode was let go
    paint_source_changed = Signal()  # a clone source was picked
    paint_message = Signal(str)  # something to tell about painting
    zone_drawn = Signal(dict)  # a zone of the spatial analysis: {"area": …} or {"line": …}
    zone_cancelled = Signal()  # drawing it was let go with Esc

    def __init__(self, view: QWidget, engine: Any, send: Callable[[str, dict[str, Any]], None]) -> None:
        super().__init__(view)
        self.view = view
        self.engine = engine
        self.send = send
        self.data: dict[str, Any] | None = None
        self.enabled = True  # the Selection tool (egui draws the overlay only with it)
        self.pen: dict[str, Any] | None = None
        self.drag: dict[str, Any] | None = None
        # Snap in Program Monitor: the lines a moved object snapped to (vertical?, screen coordinate)
        self.snap_lines: list[tuple[bool, float]] = []
        self.gesture = 0
        # the selected mask vertices (a marquee or Shift-click selects several, which move together;
        # upstream #3209), with the vertex count they were picked at: once a vertex is added or
        # deleted the indices name other vertices, and the selection goes
        self.selected_vertices: list[int] = []
        self._selected_count = -1
        self.round_radius: float | None = None
        # an armed eyedropper (Effect Controls): the colour parameter the next click on the picture fills
        self.eyedropper: dict[str, Any] | None = None
        self.monitor: Any = None  # the Program monitor (its playback)
        self._busy = False
        self._again = False
        self.graphics = GraphicsTools(self)  # the Selection / shape / pen tools on graphic layers
        self.brush = PaintTool(self)  # painting with the Paint effect
        self.ink = InkTool(self)  # drawing ink strokes (CFA4-DIGITAL-DRAWING-001)
        # review notes (OF-4): picking a spot, the drag doing it, and the spots to draw
        self.spot_armed = False
        self.spot_drag: list[QPointF] | None = None
        self.note_spots: list[dict[str, Any]] = []
        self.pending_spot: dict[str, Any] | None = None
        self.spot_message = ""  # shown on the picture while picking
        # drawing a zone (SMI-5): "area", "line" or "", its points in frame pixels, the pointer
        self.zone_tool = ""
        self.zone_points: list[QPointF] = []
        self.zone_hover: QPointF | None = None

    # ----- engine -----
    def refresh(self) -> None:
        if self.engine is None or not getattr(self.engine, "running", False):
            return
        if self._busy:
            self._again = True
            return
        self._busy = True
        params: dict[str, Any] = {}
        if self.pen is not None:
            params["clip"] = self.pen["clip"]
        elif self.brush.target is not None:
            params["clip"] = self.brush.target[0]
        if self.round_radius:
            params["roundRadius"] = self.round_radius
        self.engine.execute("program.overlay", params, on_reply=self._on_reply, on_error=lambda _m: self._on_reply(None, None))

    def _on_reply(self, result: Any, _b: Any) -> None:
        self._busy = False
        self.data = result if isinstance(result, dict) else None
        if self.pen is not None and self.data is not None:
            m = transform(self.data.get("clipToFrame"))
            if m is not None:
                self.pen["toFrame"] = m
        self.view.update()
        if self._again:
            self._again = False
            self.refresh()

    # ----- geometry -----
    def _picture_rect(self) -> QRectF:
        """The picture's rectangle on the view (every view the overlay is given has one)."""
        return cast(_PictureView, self.view).picture_rect()

    def frame_to_view(self) -> QTransform | None:
        data = self.data or {}
        size = data.get("frame")
        if not (isinstance(size, list) and len(size) == 2):
            return None
        fw, fh = finite(size[0]), finite(size[1])
        if fw <= 0 or fh <= 0:
            return None
        pic = self._picture_rect()
        if pic.width() <= 0 or pic.height() <= 0:
            return None
        t = QTransform()
        t.translate(pic.x(), pic.y())
        t.scale(pic.width() / fw, pic.height() / fh)
        return t

    def to_view(self, m: Any) -> QTransform | None:
        """Clip (or Position) space → this view, for an engine matrix into frame pixels."""
        inner = m if isinstance(m, QTransform) else transform(m)
        view = self.frame_to_view()
        if inner is None or view is None:
            return None
        return inner * view

    def placement(self) -> dict[str, Any] | None:
        """The transform box on screen: quad, handles (kept inside the monitor), anchor point."""
        t = (self.data or {}).get("transform")
        if not isinstance(t, dict) or not self.enabled or self.pen is not None:
            return None
        to_screen, outer = self.to_view(t.get("toFrame")), self.to_view(t.get("outer"))
        frame = self.frame_to_view()
        if to_screen is None or outer is None or frame is None:
            return None
        quad = [frame.map(q) for q in points(t.get("quad"))]
        anchor = point(t.get("anchorAt"))
        if len(quad) != 4 or anchor is None:
            return None
        reach = QRectF(self.view.rect()).adjusted(REACH_INSET, REACH_INSET, -REACH_INSET, -REACH_INSET)
        handles = handle_points(quad)
        if reach.width() > 0 and reach.height() > 0:
            handles = [QPointF(min(max(h.x(), reach.left()), reach.right()), min(max(h.y(), reach.top()), reach.bottom()))
                       for h in handles]
        return {"t": t, "toScreen": to_screen, "outer": outer, "quad": quad, "handles": handles,
                "anchorAt": frame.map(anchor), "position": point(t.get("position")) or QPointF(),
                "anchor": point(t.get("anchor")) or QPointF(), "height": finite(t.get("height"), 100.0),
                "width": finite(t.get("width"), 100.0), "rotation": finite(t.get("rotation")),
                "uniform": t.get("uniform") is not False}

    def crop_geometry(self) -> dict[str, Any] | None:
        """The crop rectangle on screen: the kept part, the whole picture and the eight handles."""
        c = (self.data or {}).get("crop")
        if not isinstance(c, dict) or not self.enabled or self.pen is not None:
            return None
        to_screen = self.to_view(c.get("toFrame"))
        size, rect = c.get("size"), c.get("rect")
        if to_screen is None or not (isinstance(size, list) and len(size) == 2 and isinstance(rect, list) and len(rect) == 4):
            return None
        width, height = finite(size[0]), finite(size[1])
        x0, y0, x1, y1 = (finite(v) for v in rect)
        if width <= 0 or height <= 0 or x1 <= x0 or y1 <= y0:
            return None
        corners = [(x0, y0), (x1, y0), (x1, y1), (x0, y1)]
        quad = [to_screen.map(QPointF(x, y)) for x, y in corners]
        full = [to_screen.map(QPointF(x, y)) for x, y in ((0, 0), (width, 0), (width, height), (0, height))]
        reach = QRectF(self.view.rect()).adjusted(REACH_INSET, REACH_INSET, -REACH_INSET, -REACH_INSET)
        handles = handle_points(quad)
        if reach.width() > 0 and reach.height() > 0:
            handles = [QPointF(min(max(h.x(), reach.left()), reach.right()), min(max(h.y(), reach.top()), reach.bottom()))
                       for h in handles]
        return {"c": c, "toScreen": to_screen, "rect": (x0, y0, x1, y1), "size": (width, height), "quad": quad,
                "full": full, "handles": handles}

    @staticmethod
    def _crop_grab(g: dict[str, Any], p: QPointF) -> Any:
        for n, h in enumerate(g["handles"]):
            if length(h - p) <= GRAB:
                return n
        return "move" if inside(g["quad"], p) else None

    def mask_geometry(self) -> dict[str, Any] | None:
        m = (self.data or {}).get("mask")
        if not isinstance(m, dict) or self.pen is not None:
            return None
        to_screen = self.to_view(m.get("toFrame"))
        if to_screen is None:
            return None
        contour = [to_screen.map(p) for p in points(m.get("contour"))]
        verts = []
        for v in m.get("vertices") or []:
            p = point(v.get("p")) if isinstance(v, dict) else None
            if isinstance(v, dict) and p is not None:
                verts.append({"p": to_screen.map(p), "in": to_screen.map(point(v.get("in")) or p),
                              "out": to_screen.map(point(v.get("out")) or p), "corner": bool(v.get("corner")),
                              "clip": p, "clipIn": point(v.get("in")), "clipOut": point(v.get("out"))})
        handles = {}
        for which in ("feather", "expansion"):
            h = m.get(f"{which}Handle")
            at, n = (point(h.get("at")), point(h.get("normal"))) if isinstance(h, dict) else (None, None)
            if at is None or n is None or not isinstance(h, dict):
                continue
            dist = finite(h.get("dist"))
            base = to_screen.map(at + n * dist)
            stem = normalized(to_screen.map(at + n) - to_screen.map(at))
            if length(stem) == 0:
                stem = QPointF(0, -1)
            handles[which] = {"base": base, "pos": base + stem * 14.0, "normal": n}
        rnd = m.get("roundness")
        roundness = None
        corner, bis = (point(rnd.get("corner")), point(rnd.get("bisector"))) if isinstance(rnd, dict) else (None, None)
        if isinstance(rnd, dict) and corner is not None and bis is not None:
            sin_half = max(1e-9, finite(rnd.get("sinHalf"), 1.0))
            radius = self.round_radius or 0.0
            anchor = to_screen.map(corner)
            d = normalized(to_screen.map(corner + bis) - anchor)
            if length(d) == 0:
                d = normalized(QPointF(1, 1))
            pos = to_screen.map(corner + bis * (radius / sin_half)) + d * 18.0
            roundness = {"anchor": anchor, "pos": pos, "bisector": bis, "sinHalf": sin_half,
                         "maxRadius": max(0.0, finite(rnd.get("maxRadius")))}
        return {"m": m, "toScreen": to_screen, "contour": contour, "vertices": verts, "handles": handles,
                "roundness": roundness,
                "expansion": [to_screen.map(p) for p in points(m.get("expansionContour"))],
                "feather": [to_screen.map(p) for p in points(m.get("featherContour"))],
                "rounded": [to_screen.map(p) for p in points(m.get("roundedContour"))]}

    def hit(self, name: str) -> QPointF | None:
        """Where a named handle is on the view (for tests and agents)."""
        kind, _, rest = name.partition(".")
        if kind == "transform":
            pl = self.placement()
            if pl is None:
                return None
            if rest == "box":  # inside the box, a quarter of the way in from its top-left corner (clear of the anchor point)
                return _as_point(pl["quad"][0] * 0.75 + pl["quad"][2] * 0.25)
            if rest == "anchor":
                return _as_point(pl["anchorAt"])
            what, _, n = rest.partition(".")
            if what == "handle" and n.isdigit() and int(n) < 8:
                return _as_point(pl["handles"][int(n)])
            if what == "rotate" and n.isdigit() and int(n) < 4:
                q = pl["quad"][int(n)]
                mid = (pl["quad"][0] + pl["quad"][2]) / 2
                return _as_point(q + normalized(q - mid) * 14.0)
            return None
        if kind == "crop":
            cg = self.crop_geometry()
            if cg is None:
                return None
            if rest == "box":  # the middle of the kept part
                return _as_point((cg["quad"][0] + cg["quad"][2]) / 2)
            what, _, n = rest.partition(".")
            if what == "handle" and n.isdigit() and int(n) < 8:
                return _as_point(cg["handles"][int(n)])
            return None
        if kind == "mask":
            g = self.mask_geometry()
            if g is None:
                return None
            what, _, n = rest.partition(".")
            if what == "body":
                c = g["contour"]
                return _as_point(QPolygonF(c).boundingRect().center() if c else None)
            if what in ("vertex", "in", "out") and n.isdigit() and int(n) < len(g["vertices"]):
                return _as_point(g["vertices"][int(n)]["p" if what == "vertex" else what])
            if what in ("feather", "expansion") and what in g["handles"]:
                return _as_point(g["handles"][what]["pos"])
            if what == "roundness" and g["roundness"] is not None:
                return _as_point(g["roundness"]["pos"])
        return None

    # ----- painting -----
    def set_tool(self, tool: str) -> None:
        """The Tools panel picked ``tool``: the shape and pen tools draw graphic layers instead of
        editing the transform box and masks."""
        if tool != "selection":
            self.brush.stop()
        if tool == "ink":
            self.brush.stop()
            self.ink.start()
        else:
            self.ink.stop()
        self.enabled = tool not in DRAW_TOOLS
        self.graphics.set_tool(tool)
        if not self.enabled:
            self.drag = None
        self.view.update()

    def paint(self, p: QPainter) -> None:
        p.save()
        p.setRenderHint(QPainter.RenderHint.Antialiasing)
        if self.pen is None and not self.brush.active and not self.ink.active:
            self.graphics.paint(p)
        self._paint_spatial(p)
        self._paint_spots(p)
        if self.pen is not None:
            self._paint_pen(p)
        elif self.brush.active:
            self.brush.paint(p)
        elif self.ink.active:
            self.ink.paint(p)
        else:
            pl = self.placement()
            if pl is not None:
                self._paint_transform(p, pl)
            cg = self.crop_geometry()
            if cg is not None:
                self._paint_crop(p, cg)
            if self.drag is not None and self.snap_lines and hasattr(self.view, "picture_rect"):
                pic = self.view.picture_rect()
                p.setPen(QPen(SNAP_COLOR, 1.0))
                for vertical, at in self.snap_lines:
                    if vertical:
                        p.drawLine(QPointF(at, pic.top()), QPointF(at, pic.bottom()))
                    else:
                        p.drawLine(QPointF(pic.left(), at), QPointF(pic.right(), at))
            g = self.mask_geometry()
            if g is not None:
                self._paint_mask(p, g)
        p.restore()

    def _paint_transform(self, p: QPainter, pl: dict[str, Any]) -> None:
        accent = theme.current().c("accent")
        p.setPen(QPen(accent, 1))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawPolygon(QPolygonF(pl["quad"]))
        for n, h in enumerate(pl["handles"]):
            s = CORNER if n < 4 else EDGE
            p.setPen(QPen(accent, 1) if n < 4 else Qt.PenStyle.NoPen)
            p.setBrush(QColor(CP.WHITE))
            p.drawRect(QRectF(h.x() - s / 2, h.y() - s / 2, s, s))
        a = pl["anchorAt"]
        p.setPen(QPen(accent, 1))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawEllipse(a, ANCHOR_RADIUS, ANCHOR_RADIUS)
        p.drawLine(a - QPointF(ANCHOR_RADIUS, 0), a + QPointF(ANCHOR_RADIUS, 0))
        p.drawLine(a - QPointF(0, ANCHOR_RADIUS), a + QPointF(0, ANCHOR_RADIUS))

    def _paint_crop(self, p: QPainter, g: dict[str, Any]) -> None:
        accent = theme.current().c("accent")
        shade = QPainterPath()
        shade.setFillRule(Qt.FillRule.OddEvenFill)
        shade.addPolygon(QPolygonF([*g["full"], g["full"][0]]))
        shade.addPolygon(QPolygonF([*g["quad"], g["quad"][0]]))
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QColor(*CP.PICTURE_SHADE))
        p.drawPath(shade)
        p.setPen(QPen(accent, 1))
        p.setBrush(Qt.BrushStyle.NoBrush)
        p.drawPolygon(QPolygonF(g["quad"]))
        for n, h in enumerate(g["handles"]):
            s = CORNER if n < 4 else EDGE
            p.setPen(QPen(accent, 1) if n < 4 else Qt.PenStyle.NoPen)
            p.setBrush(QColor(CP.WHITE))
            p.drawRect(QRectF(h.x() - s / 2, h.y() - s / 2, s, s))

    def _paint_mask(self, p: QPainter, g: dict[str, Any]) -> None:
        col = MASK_COLOR
        p.setBrush(Qt.BrushStyle.NoBrush)
        if len(g["contour"]) >= 2:
            p.setPen(QPen(col, 1.5))
            p.drawPolygon(QPolygonF(g["contour"]))
        for key, alpha in (("expansion", 0.8), ("feather", 0.6)):
            if len(g[key]) >= 2:
                c = QColor(col)
                c.setAlphaF(alpha)
                pen = QPen(c, 1, Qt.PenStyle.DashLine)
                p.setPen(pen)
                p.drawPolygon(QPolygonF(g[key]))
        if self.drag is not None and self.drag.get("kind") == "roundness" and len(g["rounded"]) >= 2:
            p.setPen(QPen(QColor(CP.WHITE), 1.5))
            p.drawPolygon(QPolygonF(g["rounded"]))
        for which, h in g["handles"].items():
            p.setPen(QPen(col, 1))
            p.drawLine(h["base"], h["pos"])
            p.setPen(Qt.PenStyle.NoPen)
            p.setBrush(col)
            c = h["pos"]
            if which == "feather":
                p.drawEllipse(c, 4.0, 4.0)
            else:
                p.drawPolygon(QPolygonF([c + QPointF(0, -4.5), c + QPointF(4.5, 0), c + QPointF(0, 4.5), c + QPointF(-4.5, 0)]))
            p.setBrush(Qt.BrushStyle.NoBrush)
        r = g["roundness"]
        if r is not None:
            dim = QColor(col)
            dim.setAlphaF(0.6)
            p.setPen(QPen(dim, 1))
            p.drawLine(r["anchor"], r["pos"])
            p.setPen(QPen(col, 1.5))
            p.setBrush(QColor(CP.WHITE))
            p.drawEllipse(r["pos"], 4.0, 4.0)
        for v in g["vertices"]:
            if v["corner"]:
                continue
            for which in ("in", "out"):
                p.setPen(QPen(col, 1))
                p.drawLine(v["p"], v[which])
                p.setBrush(QColor(CP.WHITE))
                p.drawEllipse(v[which], 3.5, 3.5)
        chosen = self.vertex_selection(len(g["vertices"]))
        for i, v in enumerate(g["vertices"]):
            p.setPen(QPen(col, 1))
            p.setBrush(col if i in chosen else QColor(CP.WHITE))
            p.drawRect(QRectF(v["p"].x() - 3.5, v["p"].y() - 3.5, 7, 7))
        d = self.drag
        if d is not None and d.get("kind") == "marquee" and d.get("cur") is not None:
            p.setPen(QPen(col, 1, Qt.PenStyle.DashLine))
            fill = QColor(col)
            fill.setAlphaF(0.12)
            p.setBrush(fill)
            p.drawRect(QRectF(d["press"], d["cur"]).normalized())
        if self.drag is not None and self.drag.get("label"):
            p.setPen(theme.current().c("hot_text"))
            p.drawText(self.drag.get("label_at", QPointF()) + QPointF(10, -10), self.drag["label"])

    def _paint_pen(self, p: QPainter) -> None:
        pen = self.pen or {}
        m = pen.get("toFrame")
        to_screen = self.to_view(m) if m is not None else None
        if to_screen is None:
            return
        col = MASK_COLOR
        pts = pen.get("points") or []
        screen = [to_screen.map(QPointF(q[0], q[1])) for q in pts]
        if len(pts) >= 2:
            path = QPainterPath(screen[0])
            for b, qa, qb in zip(screen[1:], pts, pts[1:], strict=False):
                c1 = to_screen.map(QPointF(qa[0] + qa[2], qa[1] + qa[3]))
                c2 = to_screen.map(QPointF(qb[0] - qb[2], qb[1] - qb[3]))
                path.cubicTo(c1, c2, b)
            p.setPen(QPen(col, 1.5))
            p.setBrush(Qt.BrushStyle.NoBrush)
            p.drawPath(path)
        hover = pen.get("hover")
        if hover is not None and screen:
            dim = QColor(col)
            dim.setAlphaF(0.5)
            p.setPen(QPen(dim, 1))
            p.drawLine(screen[-1], hover)
        for i, (q, s) in enumerate(zip(pts, screen, strict=False)):
            if q[2] or q[3]:
                for sign in (1, -1):
                    h = to_screen.map(QPointF(q[0] + q[2] * sign, q[1] + q[3] * sign))
                    p.setPen(QPen(col, 1))
                    p.drawLine(s, h)
                    p.setBrush(QColor(CP.WHITE))
                    p.drawEllipse(h, 3.0, 3.0)
            p.setPen(QPen(col, 1))
            p.setBrush(col if i == 0 else QColor(CP.WHITE))
            p.drawRect(QRectF(s.x() - 3.5, s.y() - 3.5, 7, 7))

    # ----- pen -----
    def start_paint(self, clip: int, effect: int) -> None:
        """Paint with the Paint effect ``effect`` of ``clip`` on the picture."""
        self.stop_pen()
        self._drop_zone()
        self.drag = None
        self.brush.start(clip, effect)
        self.refresh()

    def start_pen(self, clip: int, effect: int) -> None:
        self.brush.stop()
        self._drop_zone()
        self.pen = {"clip": clip, "effect": effect, "points": [], "toFrame": None}
        self.view.setCursor(Qt.CursorShape.CrossCursor)
        self.refresh()

    def stop_pen(self) -> None:
        if self.pen is None:
            return
        self.pen = None
        self.drag = None
        self.view.unsetCursor()
        self.view.update()
        self.pen_finished.emit()

    def _pen_clip_point(self, at: QPointF) -> QPointF | None:
        m = (self.pen or {}).get("toFrame")
        to_screen = self.to_view(m) if m is not None else None
        if to_screen is None:
            return None
        inv, ok = to_screen.inverted()
        return inv.map(at) if ok else None

    def _pen_screen(self, q: list[float]) -> QPointF | None:
        m = (self.pen or {}).get("toFrame")
        to_screen = self.to_view(m) if m is not None else None
        return to_screen.map(QPointF(q[0], q[1])) if to_screen is not None else None

    def _pen_snap(self, at: QPointF, shift: bool) -> QPointF:
        pts = (self.pen or {}).get("points") or []
        if shift and pts:
            last = self._pen_screen(pts[-1])
            if last is not None:
                return constrain_45(last, at)
        return at

    def commit_pen(self) -> None:
        pen = self.pen
        if pen is None or len(pen["points"]) < 3:
            return
        vertices = [{"p": [q[0], q[1]], "in": [-q[2], -q[3]], "out": [q[2], q[3]]} for q in pen["points"]]
        self.send("masks.add", {"clip": pen["clip"], "effect": pen["effect"], "shape": "bezier",
                                "path": {"closed": True, "vertices": vertices}})
        self.stop_pen()

    def _pen_press(self, e: QMouseEvent) -> bool:
        pen = self.pen or {}
        if e.button() != Qt.MouseButton.LeftButton or pen.get("toFrame") is None:
            return True
        at = e.position()
        pts = pen["points"]
        first = self._pen_screen(pts[0]) if pts else None
        if len(pts) >= 3 and first is not None and length(first - at) < 8:
            self.commit_pen()
            return True
        c = self._pen_clip_point(self._pen_snap(at, bool(e.modifiers() & Qt.KeyboardModifier.ShiftModifier)))
        if c is not None:
            pts.append([c.x(), c.y(), 0.0, 0.0])
            self.drag = {"kind": "pen"}
        self.view.update()
        return True

    def _pen_move(self, e: QMouseEvent) -> None:
        pen = self.pen or {}
        at = e.position()
        shift = bool(e.modifiers() & Qt.KeyboardModifier.ShiftModifier)
        pen["hover"] = at
        if self.drag is not None and self.drag.get("kind") == "pen" and pen.get("points"):
            last = pen["points"][-1]
            start = self._pen_screen(last)
            target = constrain_45(start, at) if shift and start is not None else at
            c = self._pen_clip_point(target)
            if c is not None:
                tx, ty = c.x() - last[0], c.y() - last[1]
                if math.hypot(tx, ty) > 2.0:
                    last[2], last[3] = tx, ty
        self.view.update()

    # ----- review note spots -----
    def arm_spot(self, on: bool) -> None:
        """The next click or drag on the picture is a review note's spot."""
        if on:
            self._drop_zone()
        self.spot_armed = on
        self.spot_drag = None
        self.spot_message = tr(SPOT_ARMED_HINT) if on else ""
        if on:
            self.stop_pen()
            self.brush.stop()
            self.drag = None
            self.view.setCursor(Qt.CursorShape.CrossCursor)
            self.view.setFocus(Qt.FocusReason.OtherFocusReason)  # Esc
        else:
            self.view.unsetCursor()
        self.view.update()

    def set_spots(self, spots: list[dict[str, Any]], pending: Any = None) -> None:
        self.note_spots = [t for t in spots if isinstance(t, dict)]
        self.pending_spot = pending if isinstance(pending, dict) else None
        self.view.update()

    def _spot_at(self, at: QPointF) -> QPointF | None:
        """``at`` in frame pixels, kept inside the frame."""
        view = self.frame_to_view()
        if view is None:
            return None
        inv, ok = view.inverted()
        if not ok:
            return None
        fw, fh = (finite(v) for v in (self.data or {})["frame"])
        q = inv.map(at)
        return QPointF(min(max(q.x(), 0.0), fw), min(max(q.y(), 0.0), fh))

    def _spot_release(self, e: QMouseEvent) -> bool:
        ends, self.spot_drag = self.spot_drag, None
        if ends is None:
            return False
        a, b = self._spot_at(ends[0]), self._spot_at(e.position())
        if a is None or b is None:
            self._refuse_spot(SPOT_NOT_READY)
            return True
        box = QRectF(a, b).normalized()
        spot: dict[str, Any]
        if length(e.position() - ends[0]) >= 4 and box.width() >= 1 and box.height() >= 1:
            spot = {"rect": [box.x(), box.y(), box.width(), box.height()]}
        else:
            spot = {"point": [b.x(), b.y()]}
        spot["start"] = int(getattr(self.monitor, "playhead", 0) or 0)
        self.arm_spot(False)
        self.spot_picked.emit(spot)
        return True

    def spot_shape(self, spot: dict[str, Any]) -> QRectF | None:
        """A spot on the view; a point is an empty rectangle there."""
        view = self.frame_to_view()
        if view is None:
            return None
        rect, at = spot.get("rect"), point(spot.get("point"))
        if isinstance(rect, list) and len(rect) == 4:
            x, y, w, h = (finite(v) for v in rect)
            return view.mapRect(QRectF(x, y, w, h))
        return QRectF(view.map(at), view.map(at)) if at is not None else None

    def _refuse_spot(self, why: str) -> None:
        """Picking goes on; say why this press gave no spot."""
        self.spot_message = tr(why)
        self.spot_refused.emit(self.spot_message)
        self.view.update()

    def shown_spots(self) -> list[tuple[QRectF, bool, str]]:
        """The spots to draw now (on the view, whether highlighted, and the note's text): the listed
        notes whose range holds the playhead, and the spot being written (no text yet)."""
        now = int(getattr(self.monitor, "playhead", 0) or 0)
        out: list[tuple[QRectF, bool, str]] = []
        for t in self.note_spots:
            if finite(t.get("start")) <= now < finite(t.get("end")) and isinstance(t.get("spot"), dict):
                r = self.spot_shape(t["spot"])
                if r is not None:
                    out.append((r, t.get("selected") is True, " ".join(str(t.get("text") or "").split())))
        r = self.spot_shape(self.pending_spot) if self.pending_spot else None
        if r is not None:
            out.append((r, True, ""))
        return out

    def _paint_spots(self, p: QPainter) -> None:
        shapes = self.shown_spots()
        if self.spot_drag is not None:
            shapes.append((QRectF(*self.spot_drag).normalized(), True, ""))
        accent = theme.current().c("accent")
        dark = QColor(*CP.PICTURE_SHADE)
        fill = QColor(accent)
        fill.setAlpha(60)
        for r, selected, text in shapes:
            line = 3.0 if selected else 2.0
            box = r.width() > 0 and r.height() > 0
            # a dark rim under the accent line keeps the mark visible on any picture
            for pen, brush in ((QPen(dark, line + 2.0), Qt.BrushStyle.NoBrush), (QPen(accent, line), fill if box else accent)):
                p.setPen(pen)
                p.setBrush(brush)
                if box:
                    p.drawRect(r)
                else:
                    p.drawEllipse(r.topLeft(), ANCHOR_RADIUS, ANCHOR_RADIUS)
            if text:
                self._paint_spot_label(p, self.spot_label_rect(p, r, text), text)
        if self.spot_armed and self.spot_message:
            pic = self._picture_rect()
            width = p.fontMetrics().horizontalAdvance(self.spot_message) + 16.0
            at = QRectF(pic.center().x() - width / 2, pic.top() + 8.0, width, p.fontMetrics().height() + 8.0)
            self._paint_spot_label(p, at, self.spot_message)
        p.setBrush(Qt.BrushStyle.NoBrush)

    def spot_label_rect(self, p: QPainter, r: QRectF, text: str) -> QRectF:
        """Beside the spot: to its right, or to its left where the view ends."""
        metrics = p.fontMetrics()
        width = min(metrics.horizontalAdvance(text) + 16.0, SPOT_LABEL_WIDTH)
        height = metrics.height() + 8.0
        gap = ANCHOR_RADIUS + 4.0
        edge = float(self.view.width())
        x = r.right() + gap
        if x + width > edge:
            x = max(0.0, r.left() - gap - width)
        y = min(max(r.top() - height / 2, 0.0), max(0.0, self.view.height() - height))
        return QRectF(x, y, width, height)

    def _paint_spot_label(self, p: QPainter, at: QRectF, text: str) -> None:
        p.setPen(Qt.PenStyle.NoPen)
        p.setBrush(QColor(*CP.PICTURE_SHADE))
        p.drawRoundedRect(at, 4.0, 4.0)
        p.setPen(QColor(CP.WHITE))
        shown = p.fontMetrics().elidedText(text, Qt.TextElideMode.ElideRight, int(at.width() - 14))
        p.drawText(at, Qt.AlignmentFlag.AlignCenter, shown)

    # ----- zones and object boxes of the spatial analysis -----
    def arm_zone(self, shape: str) -> None:
        """The next clicks on the picture draw an "area" or a "line"; "" lets go of it."""
        self.zone_tool = shape if shape in ("area", "line") else ""
        self.zone_points, self.zone_hover = [], None
        if self.zone_tool:
            if self.spot_armed:
                self.arm_spot(False)
                self.spot_cancelled.emit()
            self.stop_pen()
            self.brush.stop()
            self.drag = None
            self.view.setCursor(Qt.CursorShape.CrossCursor)
            self.view.setFocus(Qt.FocusReason.OtherFocusReason)  # Enter and Esc
        else:
            self.view.unsetCursor()
        self.view.update()

    def _drop_zone(self) -> None:
        """Another tool takes the picture."""
        if self.zone_tool:
            self.arm_zone("")
            self.zone_cancelled.emit()

    def finish_zone(self) -> bool:
        """Hands over the drawn shape; an area needs three corners, a line two ends."""
        shape, pts = self.zone_tool, [[q.x(), q.y()] for q in self.zone_points]
        if len(pts) < (3 if shape == "area" else 2):
            return False
        self.arm_zone("")
        self.zone_drawn.emit({shape: pts})
        return True

    def _zone_press(self, e: QMouseEvent) -> bool:
        if e.button() != Qt.MouseButton.LeftButton:
            return False
        if getattr(self.monitor, "playing", False):
            self.monitor.stop()
            return True
        view, at = self.frame_to_view(), self._spot_at(e.position())
        if view is None or at is None or not self._picture_rect().contains(e.position()):
            return True
        pts = self.zone_points
        if self.zone_tool == "area" and len(pts) >= 3 and length(view.map(pts[0]) - e.position()) < GRAB:
            self.finish_zone()
            return True
        if not pts or pts[-1] != at:  # a double click is one corner
            pts.append(at)
        if self.zone_tool == "line":
            self.finish_zone()
        self.view.update()
        return True

    def _zone_key(self, k: int) -> bool:
        if k == Qt.Key.Key_Escape:
            self._drop_zone()
        elif k in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
            self.finish_zone()
        elif k in (Qt.Key.Key_Backspace, Qt.Key.Key_Delete):
            del self.zone_points[-1:]
        else:
            return False
        self.view.update()
        return True

    def spatial_shapes(self) -> list[tuple[str, list[QPointF], str]]:
        """What is drawn, on the view: ("area" | "line" | "path" | "box", points, label)."""
        view, data = self.frame_to_view(), (self.data or {}).get("spatial")
        if view is None or not isinstance(data, dict):
            return []
        out: list[tuple[str, list[QPointF], str]] = []
        shapes = data.get("zoneShapes")
        for z in shapes if isinstance(shapes, list) else []:
            kind = "line" if "line" in z else "area"
            out.append((kind, points(z.get(kind)), str(z.get("name") or "")))
        # the boxes are those of the engine's playhead, which stands while the sequence plays
        boxes = [] if getattr(self.monitor, "playing", False) else data.get("boxes")
        for b in boxes if isinstance(boxes, list) else []:
            out.append(("box", points(b.get("quad")), str(b.get("label") or "")))
        paths = [] if getattr(self.monitor, "playing", False) else data.get("paths")
        for way in (w for w in paths if isinstance(w, dict)) if isinstance(paths, list) else []:
            out.append(("path", points(way.get("points")), ""))
        labels = data.get("labels") is True
        return [(kind, [view.map(q) for q in pts], text if labels else "") for kind, pts, text in out if len(pts) >= 2]

    def _paint_spatial(self, p: QPainter) -> None:
        accent = theme.current().c("accent")
        p.setBrush(Qt.BrushStyle.NoBrush)
        for kind, pts, text in self.spatial_shapes():
            p.setPen(QPen(MASK_COLOR if kind in ("box", "path") else accent, 1.5))
            if kind == "path":
                p.drawPolyline(QPolygonF(pts))
            elif kind == "line":
                p.drawLine(pts[0], pts[1])
                # the way along the line: left and right of a crossing are seen from it
                back = normalized(pts[0] - pts[1]) * GRAB
                for turn in (30.0, -30.0):
                    p.drawLine(pts[1], pts[1] + QTransform().rotate(turn).map(back))
            else:
                p.drawPolygon(QPolygonF(pts))
            if text:
                p.drawText(pts[0] + QPointF(EDGE, -EDGE), text)
        view = self.frame_to_view()
        if self.zone_tool and view is not None and self.zone_points:
            drawn = [view.map(q) for q in self.zone_points]
            p.setPen(QPen(accent, 1.5))
            p.drawPolyline(QPolygonF([*drawn, *([self.zone_hover] if self.zone_hover is not None else [])]))
            for q in drawn:
                p.drawEllipse(q, EDGE, EDGE)

    # ----- input -----
    def arm_eyedropper(self, target: dict[str, Any] | None) -> None:
        self.eyedropper = target
        self.view.update()

    def _eyedropper_press(self, e: QMouseEvent) -> bool:
        """An armed eyedropper owns clicks on the picture: the colour under the pointer (the frame
        rendered without the armed effect) fills its parameter."""
        target = self.eyedropper
        pic = self._picture_rect()
        if target is None or e.button() != Qt.MouseButton.LeftButton or pic.width() <= 0 or pic.height() <= 0:
            return False
        if not pic.contains(e.position()):
            return True
        u = (e.position().x() - pic.x()) / pic.width()
        v = (e.position().y() - pic.y()) / pic.height()
        self.eyedropper = None
        self.send("effects.eyedropper", {**target, "u": min(1.0, max(0.0, u)), "v": min(1.0, max(0.0, v))})
        self.eyedropper_done.emit()
        return True

    def press(self, e: QMouseEvent) -> bool:
        """A press on the view: True when the overlay took it."""
        if self.spot_armed:
            if e.button() != Qt.MouseButton.LeftButton:
                return False
            if getattr(self.monitor, "playing", False):
                self.monitor.stop()
                self._refuse_spot(SPOT_STOPPED)
            elif self.frame_to_view() is None:
                self.refresh()
                self._refuse_spot(SPOT_NOT_READY)
            elif self._picture_rect().contains(e.position()):
                self.spot_drag = [e.position(), e.position()]
            else:
                self._refuse_spot(SPOT_OUTSIDE)
            return True
        if self.zone_tool:
            return self._zone_press(e)
        if self.eyedropper is not None:
            return self._eyedropper_press(e)
        if self.ink.active:
            return self.ink.press(e)
        if self.brush.active:
            return self.brush.press(e)
        if self.pen is not None:
            return self._pen_press(e)
        if e.button() != Qt.MouseButton.LeftButton:
            return False
        draw = self.graphics.tool in DRAW_TOOLS
        if getattr(self.monitor, "playing", False) and (
            draw or self.placement() is not None or self.mask_geometry() is not None or self.crop_geometry() is not None
            or bool(self.graphics.layers())
        ):
            # the boxes and the engine's playhead are where playback started: stop on the shown frame
            # (the overlay follows it) so the next press edits, or draws, what is on screen
            self.monitor.stop()
            return True
        if draw:
            return self.graphics.press(e)
        at = e.position()
        self.gesture += 1
        mods = e.modifiers()
        alt = bool(mods & Qt.KeyboardModifier.AltModifier)
        ctrl = bool(mods & Qt.KeyboardModifier.ControlModifier)
        shift = bool(mods & Qt.KeyboardModifier.ShiftModifier)
        g = self.mask_geometry()
        if g is not None:
            m = g["m"]
            # a transition's mask (Mask Reveal, F10-C20a) is addressed by the transition
            target = ({"transition": m.get("transition"), "mask": m.get("mask")} if m.get("transition") is not None
                      else {"clip": m.get("clip"), "effect": m.get("effect"), "mask": m.get("mask")})
            for i, v in enumerate(g["vertices"]):
                if v["corner"]:
                    continue
                for which in ("in", "out"):
                    if length(v[which] - at) <= 6:
                        self.drag = {"kind": "tangent", "vertex": i, "handle": which, "last": at, "target": target,
                                     "alt": alt, "toScreen": g["toScreen"]}
                        return True
            for i, v in enumerate(g["vertices"]):
                if abs(v["p"].x() - at.x()) <= 6.5 and abs(v["p"].y() - at.y()) <= 6.5:
                    if alt:
                        self.send("masks.toggleVertexSmooth", {**target, "vertex": i})
                    elif ctrl:
                        self.send("masks.removeVertex", {**target, "vertex": i})
                    else:
                        # a press on a selected vertex drags the whole selection; another vertex is
                        # selected first (added to the selection with Shift)
                        chosen = self.vertex_selection(len(g["vertices"]))
                        was = i in chosen
                        if not was:
                            chosen = [*chosen, i] if shift else [i]
                            self.select_vertices(chosen, len(g["vertices"]))
                        self.drag = {"kind": "vertex", "vertex": i, "press": at, "applied": QPointF(), "target": target,
                                     "toScreen": g["toScreen"], "toggle_off": was and shift, "count": len(g["vertices"])}
                    self.view.update()
                    return True
            for which, h in g["handles"].items():
                if length(h["pos"] - at) <= 7.5:
                    start = finite(m.get(which))
                    self.drag = {"kind": which, "press": at, "start": start, "normal": h["normal"], "target": target,
                                 "toScreen": g["toScreen"]}
                    return True
            r = g["roundness"]
            if r is not None and length(r["pos"] - at) <= 7.5:
                self.drag = {"kind": "roundness", "press": at, "r": r, "target": target, "toScreen": g["toScreen"]}
                return True
            if ctrl and self._add_vertex(g, at, target):
                return True
            if inside(g["contour"], at):
                self.drag = {"kind": "body", "press": at, "applied": QPointF(), "target": target, "toScreen": g["toScreen"]}
                return True
            # outside the shape: a marquee selects the vertices it encloses (Shift adds); a click
            # lets go of the mask
            self.drag = {"kind": "marquee", "press": at, "cur": None, "shift": shift, "target": target,
                         "vertices": [QPointF(v["p"]) for v in g["vertices"]]}
            return True
        cg = self.crop_geometry()
        if cg is not None:
            grab = self._crop_grab(cg, at)
            inv, ok = cg["toScreen"].inverted()
            if grab is not None and ok:
                start = inv.map(at)
                c = cg["c"]
                self.drag = {"kind": "crop", "grab": grab, "press": at, "press_clip": (start.x(), start.y()),
                             "start": cg["rect"], "size": cg["size"], "toScreen": cg["toScreen"], "target": c,
                             "sent": {k: finite(c.get(k)) for k in ("left", "top", "right", "bottom")}, "begin": True}
                return True
            if QPolygonF(cg["full"] + cg["handles"]).boundingRect().adjusted(
                    -2 * ROTATE_REACH, -2 * ROTATE_REACH, 2 * ROTATE_REACH, 2 * ROTATE_REACH).contains(at):
                self.drag = {"kind": "deselectEffect", "press": at}
                return True
        pl = self.placement()
        if pl is not None:
            grab = self._grab_at(pl, at)
            if grab is not None:
                angle = math.degrees(math.atan2((at - pl["anchorAt"]).y(), (at - pl["anchorAt"]).x()))
                self.drag = {"kind": "transform", "grab": grab, "start": at, "pl": pl, "angle": angle, "turned": 0.0,
                             "begin": True}
                return True
            area = QPolygonF(pl["quad"] + pl["handles"]).boundingRect().adjusted(
                -2 * ROTATE_REACH, -2 * ROTATE_REACH, 2 * ROTATE_REACH, 2 * ROTATE_REACH)
            if area.contains(at):
                self.drag = {"kind": "deselectEffect", "press": at}
                return True
        return self.graphics.press(e)

    def move(self, e: QMouseEvent) -> bool:
        if self.spot_armed:
            if self.spot_drag is not None:
                self.spot_drag[1] = e.position()
                self.view.update()
            return True
        if self.zone_tool:
            self.zone_hover = e.position()
            self.view.update()
            return True
        if self.eyedropper is not None:
            self.view.setCursor(Qt.CursorShape.CrossCursor)
            return True
        if self.ink.active:
            return self.ink.move(e)
        if self.brush.active:
            return self.brush.move(e)
        if self.pen is not None:
            self._pen_move(e)
            return True
        if self.graphics.drag is not None:
            return self.graphics.move(e)
        d = self.drag
        if d is None:
            self._hover_cursor(e.position())
            return self.graphics.move(e)
        at = e.position()
        shift = bool(e.modifiers() & Qt.KeyboardModifier.ShiftModifier)
        kind = d["kind"]
        if kind == "transform":
            self._transform_move(d, at, free=bool(e.modifiers() & Qt.KeyboardModifier.ControlModifier))
        elif kind == "crop":
            self._crop_move(d, at, lock=shift, centered=bool(e.modifiers() & Qt.KeyboardModifier.AltModifier))
        elif kind in ("vertex", "body"):
            raw = at - d["press"]
            want = constrain_45(QPointF(), raw) if shift else raw
            step = want - d["applied"]
            if length(step) > 0:
                d["applied"] = want
                delta = unscale(d["toScreen"], step)
                params = {**d["target"], "delta": [delta.x(), delta.y()], "merge": f"{kind}-{self.gesture}"}
                if kind == "vertex":
                    chosen = self.vertex_selection(d["count"])
                    which = {"vertices": chosen} if len(chosen) > 1 and d["vertex"] in chosen else {"vertex": d["vertex"]}
                    self.send("masks.moveVertex", {**params, **which})
                else:
                    self.send("masks.translate", params)
        elif kind == "marquee":
            d["cur"] = at
        elif kind == "tangent":
            step = at - d["last"]
            d["last"] = at
            delta = unscale(d["toScreen"], step)
            self.send("masks.moveVertex", {**d["target"], "vertex": d["vertex"], "handle": d["handle"],
                                           "delta": [delta.x(), delta.y()], "breakHandles": d["alt"],
                                           "merge": f"tan-{self.gesture}"})
        elif kind in ("feather", "expansion"):
            delta = unscale(d["toScreen"], at - d["press"])
            along = dot(delta, d["normal"])
            v = max(0.0, d["start"] + 2 * along) if kind == "feather" else d["start"] + along
            d["label"], d["label_at"] = f"{v:.1f}", at
            self.send("masks.set", {**d["target"], kind: v, "merge": f"{kind}-{self.gesture}"})
        elif kind == "roundness":
            r = d["r"]
            delta = unscale(d["toScreen"], at - d["press"])
            dist = dot(delta, r["bisector"])
            radius = max(0.0, min(r["maxRadius"], dist * r["sinHalf"])) if math.isfinite(dist) else 0.0
            d["radius"] = radius
            d["label"], d["label_at"] = f"{radius:.1f}", at
            self.round_radius = radius
            self.refresh()
        self.view.update()
        return True

    def vertex_selection(self, count: int) -> list[int]:
        """The selected vertices of a path of ``count`` vertices (none once the count changed)."""
        if count != self._selected_count:
            return []
        return [i for i in self.selected_vertices if 0 <= i < count]

    def select_vertices(self, vertices: list[int], count: int) -> None:
        self.selected_vertices, self._selected_count = list(vertices), count
        self.view.update()

    def release(self, e: QMouseEvent) -> bool:
        if self.spot_armed:
            return self._spot_release(e)
        if self.ink.active:
            return self.ink.release(e)
        if self.brush.active:
            return self.brush.release(e)
        if self.pen is not None:
            self.drag = None
            return True
        if self.graphics.drag is not None:
            return self.graphics.release(e)
        d, self.drag = self.drag, None
        self.snap_lines = []
        if d is None:
            return False
        moved = length(e.position() - d.get("press", d.get("start", e.position()))) >= 3
        if d["kind"] == "roundness":
            self.round_radius = None
            radius = round(d.get("radius", 0.0) * 10) / 10
            if radius > 0:
                self.send("masks.roundCorners", {**d["target"], "radius": radius})
        elif d["kind"] == "marquee":
            if moved:
                box = QRectF(d["press"], e.position()).normalized()
                inside_box = [i for i, v in enumerate(d["vertices"]) if box.contains(v)]
                chosen = self.vertex_selection(len(d["vertices"])) if d["shift"] else []
                self.select_vertices([*chosen, *(i for i in inside_box if i not in chosen)], len(d["vertices"]))
            else:
                self.select_vertices([], -1)
                self.send("masks.select", {"none": True})
        elif d["kind"] == "vertex" and d.get("toggle_off") and not moved:
            # a Shift-click on a selected vertex takes it out of the selection
            self.select_vertices([i for i in self.vertex_selection(d["count"]) if i != d["vertex"]], d["count"])
        elif d["kind"] == "deselectEffect" and not moved:
            self.send("effects.select", {"none": True})
        self.view.update()
        return True

    def double_click(self, e: QMouseEvent) -> bool:
        """Double-clicking a clip's picture selects it and its Motion (its box comes up)."""
        if self.spot_armed or self.brush.active:
            return True
        if self.pen is not None or not self.enabled or e.button() != Qt.MouseButton.LeftButton:
            return self.pen is not None
        if self.graphics.double_click(e):
            return True
        frame = self.frame_to_view()
        if frame is None or not self._picture_rect().contains(e.position()):
            return False
        for c in (self.data or {}).get("clips") or []:
            if not isinstance(c, dict):
                continue
            quad = [frame.map(q) for q in points(c.get("quad"))]
            if len(quad) == 4 and inside(quad, e.position()):
                clip = c.get("clip")
                self.send("timeline.select", {"clips": [clip]})
                self.send("effects.select", {"clip": clip, "effect": "motion"})
                return True
        return False

    def claims_key(self, e: QKeyEvent) -> bool:
        """Keys the overlay takes ahead of the app's shortcuts (Enter closes the pen's mask, not
        Render Effects In to Out; Ctrl+Z takes back a pen point, not an edit)."""
        k, mods = e.key(), e.modifiers()
        if self.spot_armed:
            return k == Qt.Key.Key_Escape
        if self.zone_tool:
            return k in (Qt.Key.Key_Escape, Qt.Key.Key_Return, Qt.Key.Key_Enter, Qt.Key.Key_Backspace, Qt.Key.Key_Delete)
        if self.eyedropper is not None:
            return k == Qt.Key.Key_Escape
        if self.brush.claims_key(e):
            return True
        if self.graphics.claims_key(e):
            return True
        if self.pen is not None:
            ctrl_z = k == Qt.Key.Key_Z and mods & Qt.KeyboardModifier.ControlModifier and not mods & Qt.KeyboardModifier.ShiftModifier
            return bool(ctrl_z) or k in (Qt.Key.Key_Escape, Qt.Key.Key_Return, Qt.Key.Key_Enter, Qt.Key.Key_Backspace,
                                          Qt.Key.Key_Delete)
        return k == Qt.Key.Key_Escape and (self.drag is not None or self.mask_geometry() is not None)

    def modifiers_changed(self, mods: Any) -> None:
        """Ctrl pressed or released with the pointer still during a Motion Move drag: the box
        snaps again or moves freely at once (upstream #3584)."""
        d = self.drag
        if d is None or d.get("kind") != "transform" or d.get("grab") != "move" or d.get("cur") is None:
            return
        free = bool(mods & Qt.KeyboardModifier.ControlModifier)
        if free != d.get("free", False):
            self._transform_move(d, d["cur"], free=free)
            self.view.update()

    def key(self, e: QKeyEvent) -> bool:
        if self.brush.key(e):
            return True
        if e.key() == Qt.Key.Key_Control:
            self.modifiers_changed(e.modifiers())
        if self.spot_armed and e.key() == Qt.Key.Key_Escape:
            self.arm_spot(False)
            self.spot_cancelled.emit()
            return True
        if self.zone_tool and self._zone_key(e.key()):
            return True
        if self.pen is None and self.graphics.key(e):
            return True
        if self.eyedropper is not None and e.key() == Qt.Key.Key_Escape:
            self.eyedropper = None
            self.view.unsetCursor()
            self.eyedropper_done.emit()
            return True
        if self.pen is not None:
            pts = self.pen["points"]
            if e.key() == Qt.Key.Key_Escape:
                self.stop_pen()
            elif e.key() in (Qt.Key.Key_Return, Qt.Key.Key_Enter):
                self.commit_pen()
            elif e.key() in (Qt.Key.Key_Backspace, Qt.Key.Key_Delete) or (
                    e.key() == Qt.Key.Key_Z and e.modifiers() & Qt.KeyboardModifier.ControlModifier
                    and not e.modifiers() & Qt.KeyboardModifier.ShiftModifier):
                if pts:
                    pts.pop()
                if not pts:
                    self.stop_pen()
            else:
                return False
            self.view.update()
            return True
        if e.key() == Qt.Key.Key_Escape:
            if self.drag is not None:
                self.drag = None
                self.round_radius = None
                self.view.update()
                return True
            if self.mask_geometry() is not None:
                self.send("masks.select", {"none": True})
                return True
        return False

    # ----- transform -----
    @staticmethod
    def _grab_at(pl: dict[str, Any], p: QPointF) -> Any:
        if length(pl["anchorAt"] - p) <= ANCHOR_GRAB:
            return "anchor"
        for n, h in enumerate(pl["handles"]):
            if length(h - p) <= GRAB:
                return n
        if inside(pl["quad"], p):
            return "move"
        q = pl["quad"]
        if any(seg_dist(p, q[i], q[(i + 1) % 4]) <= ROTATE_REACH for i in range(4)):
            return "rotate"
        return None

    @staticmethod
    def _scale_factors(pl: dict[str, Any], n: int, start: QPointF, cur: QPointF) -> tuple[float, float]:
        tl, tr, _br, bl = pl["quad"]
        ux, uy = normalized(tr - tl), normalized(bl - tl)
        frm, to = start - pl["anchorAt"], cur - pl["anchorAt"]

        def along(direction: QPointF) -> float:
            a = dot(frm, direction)
            return 1.0 if abs(a) < 1.0 else max(0.0, dot(to, direction) / a)

        uniform = pl["uniform"]
        if n <= 3:
            if uniform:
                f = along(normalized(frm))
                return f, f
            return along(ux), along(uy)
        if n in (4, 6):
            return (along(uy), along(uy)) if uniform else (1.0, along(uy))
        return (along(ux), along(ux)) if uniform else (along(ux), 1.0)

    def _transform_move(self, d: dict[str, Any], cur: QPointF, free: bool = False) -> None:
        """The values a Motion drag sets with the pointer at ``cur``. ``free`` (Ctrl held): a
        Move drag ignores Snap in Program Monitor (upstream #3584)."""
        d["cur"], d["free"] = cur, free
        pl = d["pl"]
        t = pl["t"]
        off = cur - pl["anchorAt"]
        if d["grab"] == "rotate" and length(off) >= 1:
            a = math.degrees(math.atan2(off.y(), off.x()))
            d["turned"] += (a - d["angle"] + 180) % 360 - 180
            d["angle"] = a
        moved = cur - d["start"]

        def pt(v: QPointF) -> list[float] | None:
            if not (math.isfinite(v.x()) and math.isfinite(v.y())):
                return None
            return [max(-100_000.0, min(100_000.0, v.x())), max(-100_000.0, min(100_000.0, v.y()))]

        def scale(v: float) -> float | None:
            return max(0.0, min(10_000.0, v)) if math.isfinite(v) else None

        height = "scale_height" if t.get("effectId") == "transform" else "scale"
        grab = d["grab"]
        if grab == "move":
            if free:
                self.snap_lines = []
            else:
                moved, self.snap_lines = self._snap(pl, moved)
            changes: list[tuple[str, list[float] | float | None]] = [("position", pt(pl["position"] + unscale(pl["outer"], moved)))]
        elif grab == "anchor":
            changes = [("anchor", pt(pl["anchor"] + unscale(pl["toScreen"], moved))),
                       ("position", pt(pl["position"] + unscale(pl["outer"], moved)))]
        elif grab == "rotate":
            r = pl["rotation"] + d["turned"]
            changes = [("rotation", max(-36_000.0, min(36_000.0, r)) if math.isfinite(r) else None)]
        else:
            fx, fy = self._scale_factors(pl, grab, d["start"], cur)
            if pl["uniform"] or grab in (4, 6):
                changes = [(height, scale(pl["height"] * fy))]
            elif grab in (5, 7):
                changes = [("scale_width", scale(pl["width"] * fx))]
            else:
                changes = [(height, scale(pl["height"] * fy)), ("scale_width", scale(pl["width"] * fx))]
        for param, value in changes:
            if value is None:
                continue
            self.send("effects.setParam", {"clip": t.get("clip"), "effect": t.get("effect"), "param": param, "value": value,
                                           "merge": TRANSFORM_MERGE, "begin": d["begin"]})
            d["begin"] = False

    def _crop_move(self, d: dict[str, Any], cur: QPointF, lock: bool = False, centered: bool = False) -> None:
        """The Crop values a drag sets with the pointer at ``cur`` (``lock``: Shift, keeps the shape
        of the rectangle; ``centered``: Alt, resizes it about its centre)."""
        inv, ok = d["toScreen"].inverted()
        if not ok:
            return
        at = inv.map(cur)
        rect = crop_edges(d["grab"], d["start"], d["size"], (at.x(), at.y()), d["press_clip"], lock=lock, centered=centered)
        t = d["target"]
        for param, value in crop_percents(rect, d["size"]).items():
            if abs(value - d["sent"][param]) < 1e-6:
                continue
            d["sent"][param] = value
            self.send("effects.setParam", {"clip": t.get("clip"), "effect": t.get("effect"), "param": param, "value": value,
                                           "merge": CROP_MERGE, "begin": d["begin"]})
            d["begin"] = False

    def _snap(self, pl: dict[str, Any], moved: QPointF) -> tuple[QPointF, list[tuple[bool, float]]]:
        """Snap in Program Monitor: the move adjusted so the object's edges or centre meet the
        frame's edges / centre or a guide (egui's)."""
        mv = getattr(self.view, "mv", None)
        quad = pl.get("quad") or []
        full = getattr(self.view, "full", (0, 0))
        if mv is None or len(quad) < 3 or not hasattr(self.view, "picture_rect") or full[0] <= 0 or full[1] <= 0:
            return moved, []
        box = QPolygonF(quad).boundingRect()
        return snap_move(mv, self._picture_rect(), full, box, moved)

    def _hover_cursor(self, at: QPointF) -> None:
        cg = self.crop_geometry()
        crop_grab = self._crop_grab(cg, at) if cg is not None else None
        if crop_grab is not None:
            assert cg is not None
            if crop_grab == "move":
                self.view.setCursor(Qt.CursorShape.SizeAllCursor)
            else:
                self.view.setCursor(handle_cursor(cg["quad"], crop_grab))
            return
        pl = self.placement()
        grab = self._grab_at(pl, at) if pl is not None else None
        if grab is None:
            if self.pen is None and not getattr(self.view, "hand", False):
                self.view.unsetCursor()
            return
        if grab == "move":
            self.view.setCursor(Qt.CursorShape.SizeAllCursor)
        elif grab in ("anchor", "rotate"):
            self.view.setCursor(Qt.CursorShape.CrossCursor if grab == "rotate" else Qt.CursorShape.ArrowCursor)
        elif pl is not None:
            self.view.setCursor(handle_cursor(pl["quad"], grab))

    def _add_vertex(self, g: dict[str, Any], at: QPointF, target: dict[str, Any]) -> bool:
        """Ctrl-click on an edge adds a vertex there."""
        verts = g["vertices"]
        n = len(verts)
        best: tuple[int, float] | None = None
        for i in range(n):
            a, b = verts[i], verts[(i + 1) % n]
            prev = a["p"]
            dist = math.inf
            for k in range(1, 17):
                q = cubic(a["p"], a["out"], b["in"], b["p"], k / 16)
                dist = min(dist, seg_dist(at, prev, q))
                prev = q
            if best is None or dist < best[1]:
                best = (i, dist)
        if best is None or best[1] >= 8:
            return False
        inv, ok = g["toScreen"].inverted()
        if not ok:
            return False
        c = inv.map(at)
        self.send("masks.addVertex", {**target, "after": best[0], "at": [c.x(), c.y()]})
        return True
